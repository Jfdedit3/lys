//! The window: tabs on the left, the address on top, and the page. Everything here runs on one thread, and only after
//! an `Event`, so nothing is ever called in the middle of something else.
mod pages;
mod tabs;
mod window;

use crate::{
    backup, bridge, colors,
    colors::{Color, Theme},
    desktop, engine,
    engine::{Answer, Event, Page},
    i18n::t,
    shortcuts,
    store::{
        self, DownloadState, Favorite, Folder, Reading, SavedDownload, SavedTab, SearchEngine, Session, Settings,
        Space, Visit,
    },
};
use cef::{rc::*, *};
use pages::{Download, own_page, public_url, real_url};
use std::{
    cell::{Cell, RefCell},
    fs,
    time::Duration,
};
use window::Parts;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    NewTab,
    CloseTab,
    ReopenTab,
    Next(bool),
    /// Moves the active tab in the list.
    Move(bool),
    /// By its place in the list. The last one is always `8`.
    Nth(usize),
    NextSpace(bool),
    NewSpace,
    Back,
    Forward,
    Reload,
    /// Without what is in the cache.
    ReloadFresh,
    Address,
    Home,
    FullScreen,
    Sidebar,
    Tools,
    Print,
    Zoom(i32),
    Find,
    FindStep(bool),
    CloseFind,
    /// Adds the page to the favorites, or takes it out.
    Favorite,
    /// Turns the blocker off for the site, or on again.
    Allow,
    /// Opens a page of Lys.
    Page(&'static str),
    /// To what is asked in the strip over the page.
    Answer(bool),
    // From the menu of a page, with what is under the mouse.
    OpenLink,
    CopyText,
    OpenPicture,
    SavePicture,
    Search,
    /// For what is only read.
    Nothing,
}
/// Name of the commands in the module that both versions share.
pub type Action = Command;

/// Shortcuts that cannot change, by the codes of Windows, which the engine uses everywhere.
const FIXED: [(&str, Command); 13] = [
    ("Alt+Left", Command::Back),
    ("Alt+Right", Command::Forward),
    ("Ctrl+R", Command::Reload),
    ("F5", Command::Reload),
    ("Ctrl+Shift+R", Command::ReloadFresh),
    ("Ctrl+F5", Command::ReloadFresh),
    ("F12", Command::Tools),
    ("Ctrl+P", Command::Print),
    ("Ctrl++", Command::Zoom(1)),
    ("Ctrl+Shift++", Command::Zoom(1)),
    ("Ctrl+-", Command::Zoom(-1)),
    ("Ctrl+0", Command::Zoom(0)),
    ("Ctrl+Shift+Delete", Command::Page("history")),
];

/// How long changes wait before they are written.
const SAVE_DELAY: Duration = Duration::from_secs(5);

struct Tab {
    saved: SavedTab,
    /// A tab has no page until it is shown for the first time.
    view: Option<BrowserView>,
    browser: Option<Browser>,
    page: Page,
    /// Name of the file of its icon.
    icon: Option<String>,
    loading: bool,
    back: bool,
    forward: bool,
    crashed: bool,
    blocked: u32,
}
impl Tab {
    fn new(mut saved: SavedTab) -> Self {
        // Some pages only exist on Windows.
        if own_page(&saved.url).is_some() {
            saved.url = public_url(&real_url(&saved.url));
        }
        let icon = icon_name(&saved.url);
        Tab {
            saved,
            view: None,
            browser: None,
            page: 0,
            icon,
            loading: false,
            back: false,
            forward: false,
            crashed: false,
            blocked: 0,
        }
    }
    fn label(&self) -> String {
        [&self.saved.name, &self.saved.title].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| {
            match own_page(&self.saved.url) {
                Some(name) => t(name),
                None if self.saved.url.is_empty() => t("new_tab"),
                None => store::display_url(&self.saved.url).into(),
            }
        })
    }
    /// Pins it in its space, or lets it go. A pinned tab knows its first address.
    fn keep(&mut self, on: bool) {
        self.saved.kept = on;
        if !on && !self.saved.pinned {
            self.saved.original.clear();
        } else if self.saved.original.is_empty() {
            self.saved.original.clone_from(&self.saved.url);
        }
    }
}
/// Something that a page asks for.
struct Ask {
    page: Page,
    origin: String,
    names: Vec<&'static str>,
    answer: Answer,
}
/// The page at the side, with the tabs.
#[derive(Default)]
struct Side {
    view: Option<BrowserView>,
    browser: Option<Browser>,
    page: Page,
}

struct App {
    /// As it was read, for all that this version does not change.
    session: Session,
    /// Tabs of the main window, those of the other spaces included.
    tabs: Vec<Tab>,
    active: u64,
    closed: Vec<SavedTab>,
    history: Vec<Visit>,
    favorites: Vec<Favorite>,
    reading: Vec<Reading>,
    downloads: Vec<Download>,
    /// The one that the sidebar shows once it is over.
    recent_download: u64,
    next_id: u64,
    theme: Theme,
    system_dark: bool,
    parts: Option<Parts>,
    side: Side,
    asks: Vec<Ask>,
    /// Section of the settings that shows first.
    section: String,
    /// The sidebar has a field for a name, which needs the keyboard.
    naming: bool,
    /// The page fills the screen.
    page_full: bool,
    closing: bool,
    restarting: bool,
    was_open: bool,
    /// A write is planned.
    dirty: bool,
    /// The same for the sidebar and the lists.
    side_due: bool,
    lists_due: bool,
}
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// All the pages have agreed to close.
    static CAN_CLOSE: Cell<bool> = const { Cell::new(false) };
}

/// Reads what was saved.
pub fn load() {
    let session: Session = store::load("session.json").unwrap_or_default();
    crate::i18n::set_language(&session.settings.language);
    let read = || store::load("downloads.json").unwrap_or_default();
    let app = App::new(
        session,
        store::load("history.json").unwrap_or_default(),
        store::load("favorites.json").unwrap_or_default(),
        store::load("reading.json").unwrap_or_default(),
        read(),
    );
    APP.set(Some(app));
}
pub fn handle(e: Event) {
    APP.with_borrow_mut(|a| {
        if let Some(a) = a {
            a.handle(e);
        }
    });
}
/// The language that the user chose, or nothing for that of the system.
pub fn language() -> String {
    APP.with_borrow(|a| a.as_ref().map(|a| a.session.settings.language.clone()).unwrap_or_default())
}
/// What is left to do once the engine has stopped.
#[derive(Default)]
pub struct End {
    pub clear: Vec<String>,
    pub restart: bool,
    /// This copy had the window. Another one was not already running.
    pub is_owner: bool,
}
/// Lets go of the views, which must not outlive the engine.
pub fn forget() -> End {
    let Some(a) = APP.take() else { return End::default() };
    if !a.was_open {
        return End::default();
    }
    let clear = a.session.settings.clear_on_close.clone();
    for (kind, file) in [("history", "history.json"), ("downloads", "downloads.json")] {
        if clear.iter().any(|k| k == kind) {
            store::write(file, b"[]");
        }
    }
    End { clear, restart: a.restarting, is_owner: true }
}

fn icon_name(url: &str) -> Option<String> {
    let path = store::is_web(url).then(|| store::icon_path(url)).filter(|p| p.exists())?;
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}
/// What the user wants to open, or to search with one of their engines.
fn destination(typed: &str, s: &Settings, usual: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    if let Some(url) = store::parse_address(typed) {
        return Some(url);
    }
    if let Some((keyword, words)) = typed.split_once(char::is_whitespace)
        && let Some(e) = s.engines.iter().find(|e| !e.keyword.is_empty() && e.keyword == keyword)
    {
        return Some(e.search(words));
    }
    let named = |name: &str| s.engines.iter().find(|e| e.name == name);
    named(usual).or(named(&s.search_engine)).or(s.engines.first()).map(|e| e.search(typed))
}

impl App {
    fn new(
        mut session: Session,
        history: Vec<Visit>,
        favorites: Vec<Favorite>,
        reading: Vec<Reading>,
        downloads: Vec<SavedDownload>,
    ) -> Self {
        session.settings.check();
        if session.spaces.is_empty() {
            session.spaces.push(tabs::default_space(0));
        }
        let (n, w) = (session.spaces.len(), &mut session.main);
        w.space = w.space.min(n - 1);
        w.folders.iter_mut().for_each(|f| f.space = f.space.min(n - 1));
        for x in &mut w.tabs {
            let folder = w.folders.iter().find(|f| f.id == x.folder);
            x.folder = folder.map_or(0, |f| f.id);
            x.space = folder.map_or(x.space.min(n - 1), |f| f.space);
        }
        let ids =
            w.tabs.iter().map(|x| x.id).chain(w.folders.iter().map(|f| f.id)).chain(w.splits.iter().map(|s| s.id));
        let last = ids.fold(0, u64::max);
        let system_dark = session.settings.theme != "auto" || desktop::prefers_dark();
        let mut app = App {
            active: session.main.active,
            session,
            tabs: vec![],
            closed: vec![],
            history,
            favorites,
            reading,
            downloads: downloads.into_iter().map(Download::new).collect(),
            recent_download: 0,
            next_id: last + 1,
            theme: Theme::new(0.0, 0.0, true),
            system_dark,
            parts: None,
            side: Side::default(),
            asks: vec![],
            section: String::new(),
            naming: false,
            page_full: false,
            closing: false,
            restarting: false,
            was_open: false,
            dirty: false,
            side_due: false,
            lists_due: false,
        };
        app.theme = app.new_theme();
        app
    }
    fn is_dark(&self) -> bool {
        match self.session.settings.theme.as_str() {
            "light" => false,
            "auto" => self.system_dark,
            _ => true,
        }
    }
    fn new_theme(&self) -> Theme {
        let s = self.space();
        Theme::new(s.hue, s.intensity, self.is_dark())
    }
    fn refresh_theme(&mut self) {
        self.refresh_theme_except(0);
    }
    /// A page where the colors are being chosen does not need them back.
    fn refresh_theme_except(&mut self, id: u64) {
        self.theme = self.new_theme();
        self.repaint();
        self.send_theme(id);
    }
    fn destination(&self, typed: &str) -> Option<String> {
        destination(typed, &self.session.settings, &self.space().search_engine)
    }

    fn handle(&mut self, e: Event) {
        match e {
            Event::Ready => self.open_window(),
            Event::Created(tabs::SIDE, b) => {
                self.side.page = b.identifier();
                self.side.browser = Some(b);
            }
            Event::Created(tab, b) => {
                if let Some(x) = self.tab(tab) {
                    x.page = b.identifier();
                    x.browser = Some(b);
                }
                if tab == self.active {
                    self.focus_active();
                }
            }
            Event::Popup(view, b, behind) => {
                let id = self.add_tab("", true);
                if let Some(x) = self.tab(id) {
                    x.page = b.identifier();
                    x.browser = Some(b);
                    x.view = Some(view);
                }
                if !behind {
                    self.show(id);
                }
            }
            Event::Closed(page) => self.page_closed(page),
            Event::Gone(page) => {
                // Some pages end without being asked.
                self.page_closed(page);
                self.leave_when_idle();
            }
            Event::Address(page, url) => self.address_changed(page, &url),
            Event::Title(page, title) => {
                let Some(x) = self.page(page) else { return };
                // The engine first gives the address as the title.
                x.saved.title =
                    if title.starts_with(bridge::ORIGIN) || title == "about:blank" { String::new() } else { title };
                let (url, title) = (x.saved.url.clone(), x.saved.title.clone());
                if let Some(v) = self.history.iter_mut().find(|v| v.url == url) {
                    v.title = title;
                }
                self.side_changed();
                self.refresh_bar();
                self.save_soon();
            }
            Event::Icon(page, url) => {
                let site = self.page(page).filter(|x| store::is_web(&x.saved.url));
                if let Some(b) = site.and_then(|x| x.browser.as_ref()) {
                    engine::ask_icon(b, &url);
                }
            }
            Event::IconReceived(page, image) => {
                let Some(x) = self.page(page).filter(|x| store::is_web(&x.saved.url)) else { return };
                let mut size = (0, 0);
                let png = image.as_png(1.0, 1, Some(&mut size.0), Some(&mut size.1));
                let mut bytes = vec![0; png.as_ref().map_or(0, |p| p.size())];
                if png.is_none_or(|p| p.data(Some(&mut bytes), 0) == 0) {
                    return;
                }
                store::write_file(&store::icon_path(&x.saved.url), &bytes);
                x.icon = icon_name(&x.saved.url);
                self.side_changed();
            }
            Event::Loading(page, loading, back, forward) => {
                if let Some(x) = self.page(page) {
                    (x.loading, x.back, x.forward) = (loading, back, forward);
                    self.refresh_bar();
                    self.side_changed();
                }
            }
            Event::FullScreen(page, on) => {
                let mine = self.active_tab().is_some_and(|x| x.page == page);
                if mine {
                    self.page_full = on;
                    self.show_parts();
                    if let Some(p) = &self.parts {
                        p.window.set_fullscreen(on as i32);
                    }
                }
            }
            Event::Blocked(page) => {
                let active = self.active;
                let Some(x) = self.page(page) else { return };
                x.blocked += 1;
                if x.saved.id == active {
                    self.refresh_blocked();
                }
            }
            Event::Open(url, behind) => {
                self.open(&url, behind);
                if let Some(p) = self.parts.as_ref().filter(|_| !behind) {
                    p.window.activate();
                }
            }
            Event::Download(progress, control) => self.downloaded(progress, control),
            Event::Command(c) => self.run(c),
            Event::Wanted(name, asked) => asked.answer(self.page_html(&name)),
            Event::Said(page, name, text) => self.said(page, &name, &text),
            Event::Side => self.show_side(),
            Event::Lists => self.show_downloads(),
            Event::AddressTyped => {
                let Some(p) = &self.parts else { return };
                let typed = CefString::from(&p.address.text()).to_string();
                if let Some(url) = self.destination(&typed) {
                    self.go(&url);
                }
            }
            Event::AddressLeft => {
                self.refresh_address();
                self.focus_page();
            }
            Event::FindTyped => self.find(true, false),
            Event::FindLeft => self.close_find(),
            Event::Found(at, count) => self.found(at, count),
            Event::Asks(page, origin, names, answer) => {
                if self.page(page).is_none() {
                    return answer.give(false);
                }
                self.asks.push(Ask { page, origin, names, answer });
                self.refresh_strip();
            }
            Event::Menu(c, about) => match c {
                Command::OpenLink | Command::OpenPicture if store::is_web(&about) => self.open(&about, true),
                Command::SavePicture => self.download(&about),
                Command::CopyText => self.copy(&about),
                Command::Search => {
                    let s = &self.session.settings;
                    let named = |name: &str| s.engines.iter().find(|e| e.name == name);
                    let e = named(&self.space().search_engine).or(named(&s.search_engine));
                    if let Some(url) = e.map(|e| e.search(&about)) {
                        self.open(&url, false);
                    }
                }
                _ => self.run(c),
            },
            Event::Folder(path) => self.folder_picked(&path),
            Event::Crashed(page) => {
                if page != 0 && page == self.side.page {
                    if let Some(b) = &self.side.browser {
                        b.reload();
                    }
                } else if let Some(x) = self.page(page) {
                    (x.crashed, x.loading) = (true, false);
                    self.refresh_strip();
                    self.side_changed();
                }
            }
            Event::Colors => self.paint(),
            Event::CloseAsked => {
                self.restarting = false;
                self.close_window();
            }
            Event::WindowGone => {
                engine::put_pages_in(None);
                self.parts = None;
                self.side = Side::default();
                self.tabs.clear();
                self.leave_when_idle();
            }
            Event::Save => self.save(),
        }
    }
    fn run(&mut self, c: Command) {
        match c {
            Command::NewTab => {
                let id = self.add_tab("", false);
                self.show(id);
            }
            Command::CloseTab => self.close(self.active),
            Command::ReopenTab => self.reopen(),
            Command::Next(forward) => {
                let v = self.visible();
                let at = v.iter().position(|x| *x == self.active).unwrap_or(0);
                if !v.is_empty() {
                    self.show(v[(at + if forward { 1 } else { v.len() - 1 }) % v.len()]);
                }
            }
            Command::Nth(n) => {
                let v = self.visible();
                if let Some(id) = if n == 8 { v.last() } else { v.get(n) } {
                    self.show(*id);
                }
            }
            Command::Move(forward) => self.step_tab(forward),
            Command::NextSpace(forward) => self.next_space(forward),
            Command::NewSpace => self.new_space(),
            Command::Address => self.focus_address(),
            Command::Home => {
                let url = store::parse_address(&self.session.settings.home_page).unwrap_or_default();
                self.go(&url);
            }
            Command::FullScreen => {
                if let Some(p) = &self.parts {
                    p.window.set_fullscreen((p.window.is_fullscreen() == 0) as i32);
                }
            }
            Command::Sidebar => {
                self.session.settings.collapsed ^= true;
                self.show_parts();
                self.save_soon();
            }
            Command::Find => self.open_find(),
            Command::FindStep(forward) => self.find(forward, true),
            Command::CloseFind => self.close_find(),
            Command::Favorite => {
                let Some(s) = self.active_tab().map(|x| &x.saved).filter(|s| store::is_web(&s.url)) else { return };
                let (url, title) = (s.url.clone(), s.title.clone());
                match self.favorites.iter().position(|f| f.url == url) {
                    Some(i) => drop(self.favorites.remove(i)),
                    None => self.favorites.push(Favorite { url, title, folder: vec![], tags: vec![] }),
                }
                self.favorites_changed();
            }
            Command::Allow => {
                let Some(x) = self.active_tab().filter(|x| store::is_web(&x.saved.url)) else { return };
                let (site, b) = (store::host(&x.saved.url).to_string(), x.browser.clone());
                if !self.session.settings.blocker {
                    return self.open_settings("privacy");
                }
                let allowed = &mut self.session.settings.allowed_sites;
                match allowed.iter().position(|h| *h == site) {
                    Some(i) => drop(allowed.remove(i)),
                    None => allowed.push(site),
                }
                self.follow_privacy(false);
                self.save_soon();
                if let Some(b) = b {
                    b.reload();
                }
            }
            Command::Page(name) => self.open_named(name),
            Command::Answer(yes) => self.answer(yes),
            Command::Back
            | Command::Forward
            | Command::Reload
            | Command::ReloadFresh
            | Command::Tools
            | Command::Print
            | Command::Zoom(_) => {
                let Some((b, loading)) = self.active_tab().and_then(|x| Some((x.browser.clone()?, x.loading))) else {
                    return;
                };
                match c {
                    Command::Back => b.go_back(),
                    Command::Forward => b.go_forward(),
                    Command::Reload if loading => b.stop_load(),
                    Command::Reload => b.reload(),
                    Command::ReloadFresh => b.reload_ignore_cache(),
                    _ => {}
                }
                let Some(h) = b.host() else { return };
                match c {
                    Command::Tools if h.has_dev_tools() != 0 => h.close_dev_tools(),
                    Command::Tools => h.show_dev_tools(None, None, None, None),
                    Command::Print => h.print(),
                    Command::Zoom(1) => h.zoom(ZoomCommand::IN),
                    Command::Zoom(0) => h.zoom(ZoomCommand::RESET),
                    Command::Zoom(_) => h.zoom(ZoomCommand::OUT),
                    _ => {}
                }
            }
            Command::OpenLink
            | Command::CopyText
            | Command::OpenPicture
            | Command::SavePicture
            | Command::Search
            | Command::Nothing => {}
        }
    }
    /// The clipboard belongs to the engine, which only gives it to its own fields.
    fn copy(&self, text: &str) {
        let Some(p) = &self.parts else { return };
        p.address.set_text(Some(&text.into()));
        p.address.select_all(0);
        p.address.execute_command(TextFieldCommands::COPY);
        self.refresh_address();
    }

    /// Opens an address in a tab of its own.
    fn open(&mut self, url: &str, behind: bool) {
        let id = self.add_tab(url, true);
        if behind {
            self.wake(id);
            self.side_changed();
        } else {
            self.show(id);
        }
    }
    /// Gives a page to a tab that has none.
    fn wake(&mut self, id: u64) {
        let Some(x) = self.tabs.iter_mut().find(|x| x.saved.id == id && x.view.is_none()) else { return };
        let Some(p) = &self.parts else { return };
        let url = real_url(&x.saved.url);
        let Some(v) = engine::create_page(id, &url) else { return };
        v.set_visible(0);
        v.set_prefer_accelerators(1);
        p.pages.add_child_view(Some(&mut View::from(&v)));
        x.view = Some(v);
    }
    fn show(&mut self, id: u64) {
        if self.tab(id).is_none() {
            return;
        }
        (self.closing, self.naming) = (false, false);
        if id != self.active {
            self.close_find();
        }
        self.wake(id);
        self.active = id;
        for x in &mut self.tabs {
            let shown = x.saved.id == id;
            if shown {
                x.saved.used = store::now();
            }
            if let Some(v) = &x.view {
                v.set_visible(shown as i32);
            }
        }
        self.paint_pages();
        if let Some(p) = &self.parts {
            p.pages.layout();
        }
        self.refresh_address();
        self.refresh_bar();
        self.refresh_strip();
        self.side_changed();
        self.focus_active();
        self.save_soon();
    }
    fn go(&mut self, url: &str) {
        let id = self.active;
        let Some(x) = self.tab(id) else { return };
        match &x.browser {
            Some(b) => bridge::open(b, &real_url(url)),
            None => x.saved.url = url.into(),
        }
        self.focus_page();
    }
    fn page_closed(&mut self, page: Page) {
        if page != 0 && page == self.side.page {
            (self.side.browser, self.side.page) = (None, 0);
            if let (Some(v), Some(p)) = (self.side.view.take(), &self.parts) {
                p.side.remove_child_view(Some(&mut View::from(&v)));
            }
            return self.close_when_ready();
        }
        self.refuse_asks(page);
        let closing = self.closing;
        let Some(x) = self.page(page) else { return };
        let id = x.saved.id;
        (x.browser, x.page) = (None, 0);
        if !closing {
            return self.remove(id);
        }
        // The tabs stay in the session.
        self.drop_view(id);
        self.close_when_ready();
    }
    fn drop_view(&mut self, id: u64) {
        let view = self.tab(id).and_then(|x| x.view.take());
        if let (Some(v), Some(p)) = (view, &self.parts) {
            p.pages.remove_child_view(Some(&mut View::from(&v)));
        }
    }

    fn address_changed(&mut self, page: Page, url: &str) {
        let active = self.active;
        let Some(x) = self.page(page) else { return };
        let url = public_url(url);
        let is_other = store::origin(&x.saved.url) != store::origin(&url);
        if x.saved.url != url {
            if is_other {
                x.icon = icon_name(&url);
            }
            x.saved.url = url.clone();
            x.saved.title.clear();
        }
        (x.blocked, x.crashed) = (0, false);
        let id = x.saved.id;
        if is_other {
            self.refuse_asks(page);
        }
        if store::is_web(&url) {
            self.visit(&url);
        }
        self.side_changed();
        if id == active {
            self.paint_pages();
            self.refresh_blocked();
            self.refresh_star();
            self.refresh_strip();
            let typing = self.parts.as_ref().is_some_and(|p| p.address.has_focus() != 0);
            if !typing {
                self.refresh_address();
            }
        }
        self.save_soon();
    }
    fn visit(&mut self, url: &str) {
        let time = store::now();
        match self.history.iter_mut().find(|v| v.url == url) {
            Some(v) => (v.count, v.time) = (v.count + 1, time),
            None => self.history.push(Visit { url: url.into(), title: String::new(), count: 1, time }),
        }
        // Windows shows them in this order.
        self.history.sort_by_key(|v| v.time);
        let extra = self.history.len().saturating_sub(store::MAX_HISTORY);
        self.history.drain(..extra);
    }

    // What pages ask for
    fn answer(&mut self, yes: bool) {
        let Some(page) = self.active_tab().map(|x| x.page) else { return };
        if let Some(x) = self.page(page).filter(|x| x.crashed) {
            x.crashed = false;
            if let Some(b) = x.browser.as_ref().filter(|_| yes) {
                b.reload();
            }
        } else if let Some(i) = self.asks.iter().position(|a| a.page == page) {
            self.asks.remove(i).answer.give(yes);
        }
        self.refresh_strip();
        self.focus_page();
    }
    fn refuse_asks(&mut self, page: Page) {
        for a in self.asks.extract_if(.., |a| a.page == page) {
            a.answer.give(false);
        }
    }

    fn save_soon(&mut self) {
        if !std::mem::replace(&mut self.dirty, true) {
            engine::post_later(Event::Save, SAVE_DELAY);
        }
    }
    /// Puts the tabs and the place of the window in the session.
    fn keep_window(&mut self) {
        let w = &mut self.session.main;
        w.tabs = self.tabs.iter().map(|x| x.saved.clone()).collect();
        w.active = self.active;
        if let Some(p) = self.parts.as_ref().filter(|p| p.window.is_fullscreen() == 0) {
            w.maximized = p.window.is_maximized() != 0;
            if !w.maximized {
                let b = p.window.bounds();
                w.window = Some([b.x, b.y, b.width, b.height]);
            }
        }
    }
    fn save(&mut self) {
        self.dirty = false;
        // Until the tabs are read, there is nothing to write.
        if self.tabs.is_empty() {
            return;
        }
        self.keep_window();
        if let Ok(o) = serde_json::to_vec(&self.session) {
            store::write("session.json", &o);
        }
        if let Ok(o) = serde_json::to_vec(&self.history) {
            store::write("history.json", &o);
        }
        if let Ok(o) = serde_json::to_vec(&self.downloads.iter().map(|d| &d.saved).collect::<Vec<_>>()) {
            store::write("downloads.json", &o);
        }
        if self.session.settings.backups {
            backup::daily();
        }
    }

    fn leave_when_idle(&self) {
        if self.parts.is_none() && engine::is_idle() {
            quit_message_loop();
        }
    }
    /// Closes the window and opens it again.
    fn restart(&mut self) {
        self.restarting = true;
        self.close_window();
    }
    fn close_window(&mut self) {
        self.save();
        self.closing = true;
        for b in self.tabs.iter().filter_map(|x| x.browser.clone()) {
            if let Some(h) = b.host() {
                h.close_browser(0);
            }
        }
        self.close_when_ready();
    }
    /// The sidebar goes last, as a page can refuse to close.
    fn close_when_ready(&self) {
        if !self.closing || self.tabs.iter().any(|x| x.browser.is_some()) {
            return;
        }
        if let Some(h) = self.side.browser.as_ref().and_then(|b| b.host()) {
            h.close_browser(1);
        } else if let Some(p) = &self.parts {
            CAN_CLOSE.set(true);
            p.window.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_destinations() {
        let s = Settings::default();
        let go = |typed| destination(typed, &s, "").unwrap_or_default();
        assert_eq!(go("example.com"), "https://example.com");
        assert_eq!(go("weather paris"), "https://www.google.com/search?q=weather%20paris");
        assert_eq!(go("@ddg a b"), "https://duckduckgo.com/?q=a%20b");
        assert_eq!(go("  "), "");
        // A space can have its own.
        assert_eq!(destination("a", &s, "Bing").as_deref(), Some("https://www.bing.com/search?q=a"));
    }
}
