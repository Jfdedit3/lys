//! The window: tabs on the left, the address on top, and the page. Everything here runs on one thread, and only after
//! an `Event`, so nothing is ever called in the middle of something else.
use crate::{
    backup, colors,
    colors::{Color, Theme},
    desktop, engine,
    engine::{Event, Page},
    i18n::t,
    store::{self, Favorite, SavedTab, Session, Visit},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use cef::{rc::*, *};
use std::{
    cell::{Cell, RefCell},
    fs,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    NewTab,
    CloseTab,
    ReopenTab,
    /// By its identifier.
    Show(u64),
    Close(u64),
    Next(bool),
    /// By its place in the list. The last one is always `8`.
    Nth(usize),
    Back,
    Forward,
    Reload,
    Address,
    FullScreen,
    Tools,
    Zoom(i32),
    Downloads,
}

const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const ALT: u8 = 4;
/// Keys by their Windows codes, which the engine uses everywhere. The same shortcuts as on Windows.
const SHORTCUTS: [(u8, i32, Command); 34] = [
    (CTRL, b'T' as i32, Command::NewTab),
    (CTRL, b'W' as i32, Command::CloseTab),
    (CTRL, 0x73, Command::CloseTab),
    (CTRL | SHIFT, b'T' as i32, Command::ReopenTab),
    (CTRL, 0x09, Command::Next(true)),
    (CTRL | SHIFT, 0x09, Command::Next(false)),
    (CTRL, 0x22, Command::Next(true)),
    (CTRL, 0x21, Command::Next(false)),
    (CTRL, b'1' as i32, Command::Nth(0)),
    (CTRL, b'2' as i32, Command::Nth(1)),
    (CTRL, b'3' as i32, Command::Nth(2)),
    (CTRL, b'4' as i32, Command::Nth(3)),
    (CTRL, b'5' as i32, Command::Nth(4)),
    (CTRL, b'6' as i32, Command::Nth(5)),
    (CTRL, b'7' as i32, Command::Nth(6)),
    (CTRL, b'8' as i32, Command::Nth(7)),
    (CTRL, b'9' as i32, Command::Nth(8)),
    (ALT, 0x25, Command::Back),
    (ALT, 0x27, Command::Forward),
    (CTRL, b'R' as i32, Command::Reload),
    (0, 0x74, Command::Reload),
    (CTRL, b'L' as i32, Command::Address),
    (ALT, b'D' as i32, Command::Address),
    (0, 0x75, Command::Address),
    (0, 0x7a, Command::FullScreen),
    (0, 0x7b, Command::Tools),
    (CTRL | SHIFT, b'I' as i32, Command::Tools),
    (CTRL, 0xbb, Command::Zoom(1)),
    (CTRL | SHIFT, 0xbb, Command::Zoom(1)),
    (CTRL, 0x6b, Command::Zoom(1)),
    (CTRL, 0xbd, Command::Zoom(-1)),
    (CTRL, 0x6d, Command::Zoom(-1)),
    (CTRL, b'0' as i32, Command::Zoom(0)),
    (CTRL, b'J' as i32, Command::Downloads),
];

/// How long changes wait before they are written.
const SAVE_DELAY: Duration = Duration::from_secs(5);
const ROW: i32 = 36;
const BAR: i32 = 48;
/// Closed tabs that can come back.
const MAX_CLOSED: usize = 25;

struct Tab {
    saved: SavedTab,
    /// A tab has no page until it is shown for the first time.
    view: Option<BrowserView>,
    browser: Option<Browser>,
    page: Page,
    row: Option<Row>,
    icon: Option<Image>,
    loading: bool,
    back: bool,
    forward: bool,
    blocked: u32,
}
impl Tab {
    fn new(saved: SavedTab) -> Self {
        let icon = read_icon(&saved.url);
        Tab {
            saved,
            view: None,
            browser: None,
            page: 0,
            row: None,
            icon,
            loading: false,
            back: false,
            forward: false,
            blocked: 0,
        }
    }
    fn label(&self) -> String {
        [&self.saved.name, &self.saved.title].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| {
            if self.saved.url.is_empty() { t("new_tab") } else { store::display_url(&self.saved.url).into() }
        })
    }
}
/// A line of the list.
#[derive(Clone)]
struct Row {
    panel: Panel,
    name: LabelButton,
    close: LabelButton,
}

/// What exists once the window is open.
struct Parts {
    window: Window,
    side: Panel,
    list: Panel,
    scroll: ScrollView,
    bar: Panel,
    pages: Panel,
    address: Textfield,
    back: LabelButton,
    forward: LabelButton,
    reload: LabelButton,
    blocked: LabelButton,
    download: LabelButton,
    new: LabelButton,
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
    next_id: u64,
    theme: Theme,
    parts: Option<Parts>,
    /// The page fills the screen.
    page_full: bool,
    closing: bool,
    /// A write is planned.
    dirty: bool,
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
    APP.set(Some(App::new(session)));
}
pub fn handle(e: Event) {
    APP.with_borrow_mut(|a| {
        if let Some(a) = a {
            a.handle(e);
        }
    });
}
/// Lets go of the views, which must not outlive the engine.
pub fn forget() {
    APP.take();
}

fn argb(c: Color) -> u32 {
    let part = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    part(c.a) << 24 | part(c.r) << 16 | part(c.g) << 8 | part(c.b)
}
/// The color seen when a translucent one is laid over another.
fn over(top: Color, under: Color) -> Color {
    let mix = |a: f32, b: f32| a * top.a + b * (1.0 - top.a);
    Color { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1.0 }
}
fn read_icon(url: &str) -> Option<Image> {
    // The engine is not started in the tests, nor when the session is read.
    let png = store::is_web(url).then(|| fs::read(store::icon_path(url)).ok()).flatten()?;
    sized_icon(&png)
}
/// Shows a picture at the size of the icons, whatever its own.
fn sized_icon(png: &[u8]) -> Option<Image> {
    let width = u32::from_be_bytes(png.get(16..20)?.try_into().ok()?);
    let image = image_create()?;
    (image.add_png(width as f32 / engine::ICON as f32, Some(png)) != 0).then_some(image)
}
/// Shortens a name to what a line can show. The buttons of the engine would cut it without a sign.
fn shorten(s: &str, longest: usize) -> String {
    if s.chars().count() <= longest {
        return s.into();
    }
    let start: String = s.chars().take(longest - 1).collect();
    format!("{}\u{2026}", start.trim_end())
}
/// What the user wants to open, or to search with one of their engines.
fn destination(typed: &str, s: &store::Settings) -> Option<String> {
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
    s.engines.iter().find(|e| e.name == s.search_engine).or(s.engines.first()).map(|e| e.search(typed))
}

/// Start of the address of the new tab page. No site can open one, as the engine refuses it.
const NEW_TAB: &str = "data:text/html;charset=utf-8;base64,";
/// The address that is shown and saved.
fn public_url(url: &str) -> &str {
    if url.starts_with(NEW_TAB) || url == "about:blank" { "" } else { url }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn new_tab_page(theme: &Theme, sites: &[Favorite]) -> String {
    let css = |c: Color| format!("#{:06x}", argb(c) & 0xff_ffff);
    let links: String = sites
        .iter()
        .filter(|s| store::is_web(&s.url))
        .map(|s| {
            let name = if s.title.is_empty() { store::host(&s.url) } else { &s.title };
            format!("<a href=\"{}\">{}</a>", escape(&s.url), escape(name))
        })
        .collect();
    let html = format!(
        "<!DOCTYPE html><meta charset=utf-8><title>{title}</title><style>\
         body{{margin:0;height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;\
         gap:40px;background:{base};color:{ink};font:15px system-ui,sans-serif}}svg{{width:88px;opacity:.9}}\
         div{{display:flex;flex-wrap:wrap;gap:10px;justify-content:center;max-width:680px;padding:0 24px}}\
         a{{color:inherit;text-decoration:none;background:{surface};padding:10px 16px;border-radius:10px;\
         max-width:200px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}\
         a:hover,a:focus-visible{{background:{raised}}}</style>{logo}<div>{links}</div>",
        title = escape(&t("new_tab")),
        base = css(theme.base),
        ink = css(theme.ink),
        surface = css(theme.surface),
        raised = css(theme.raised),
        logo = include_str!("../../assets/lys.svg").replace("#fff", &css(theme.ink)),
    );
    format!("{NEW_TAB}{}", BASE64_STANDARD.encode(html))
}

impl App {
    fn new(mut session: Session) -> Self {
        session.settings.check();
        let s = &session.settings;
        let space = session.spaces.get(session.main.space);
        let (hue, intensity) = space.map_or((colors::DEFAULT_HUE, colors::DEFAULT_INTENSITY), |s| (s.hue, s.intensity));
        let theme = Theme::new(hue, intensity, s.theme != "light");
        let last = session.main.tabs.iter().map(|x| x.id).max().unwrap_or(0);
        let last = session
            .main
            .folders
            .iter()
            .map(|f| f.id)
            .chain(session.main.splits.iter().map(|s| s.id))
            .fold(last, u64::max);
        App {
            active: session.main.active,
            session,
            tabs: vec![],
            closed: vec![],
            history: store::load("history.json").unwrap_or_default(),
            favorites: store::load("favorites.json").unwrap_or_default(),
            next_id: last + 1,
            theme,
            parts: None,
            page_full: false,
            closing: false,
            dirty: false,
        }
    }
    fn handle(&mut self, e: Event) {
        match e {
            Event::Ready => self.open_window(),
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
                    if public_url(&title).is_empty() || title.starts_with("data:") { String::new() } else { title };
                let (id, url, title) = (x.saved.id, x.saved.url.clone(), x.saved.title.clone());
                if let Some(v) = self.history.iter_mut().find(|v| v.url == url) {
                    v.title = title;
                }
                self.refresh_row(id);
                self.refresh_bar();
                self.save_soon();
            }
            Event::Icon(page, url) => {
                if let Some(b) = self.page(page).and_then(|x| x.browser.as_ref()) {
                    engine::ask_icon(b, &url);
                }
            }
            Event::IconReceived(page, image) => {
                let Some(x) = self.page(page) else { return };
                let id = x.saved.id;
                let mut size = (0, 0);
                let png = image.as_png(1.0, 1, Some(&mut size.0), Some(&mut size.1));
                let mut bytes = vec![0; png.as_ref().map_or(0, |p| p.size())];
                if png.is_none_or(|p| p.data(Some(&mut bytes), 0) == 0) {
                    return;
                }
                if store::is_web(&x.saved.url) {
                    store::write_file(&store::icon_path(&x.saved.url), &bytes);
                }
                x.icon = sized_icon(&bytes);
                self.refresh_row(id);
            }
            Event::Loading(page, loading, back, forward) => {
                if let Some(x) = self.page(page) {
                    (x.loading, x.back, x.forward) = (loading, back, forward);
                    self.refresh_bar();
                }
            }
            Event::FullScreen(page, on) => {
                let mine = self.tabs.iter().any(|x| x.page == page && x.saved.id == self.active);
                if let Some(p) = self.parts.as_ref().filter(|_| mine) {
                    self.page_full = on;
                    p.side.set_visible(!on as i32);
                    p.bar.set_visible(!on as i32);
                    p.window.set_fullscreen(on as i32);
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
                let id = self.add_tab(&url, true);
                if behind {
                    self.load_behind(id)
                } else {
                    self.show(id)
                }
                if let Some(p) = self.parts.as_ref().filter(|_| !behind) {
                    p.window.activate();
                }
            }
            Event::Download(name, percent, over) => {
                let Some(p) = &self.parts else { return };
                let part = percent.filter(|_| !over).map_or(String::new(), |n| format!("{n} % \u{b7} "));
                p.download.set_text(Some(&format!("{part}{}", shorten(&name, 26)).as_str().into()));
                p.download.set_visible(1);
                p.side.layout();
            }
            Event::Command(c) => self.run(c),
            Event::AddressTyped => {
                let Some(p) = &self.parts else { return };
                let typed = CefString::from(&p.address.text()).to_string();
                if let Some(url) = destination(&typed, &self.session.settings) {
                    self.go(&url);
                }
            }
            Event::AddressLeft => {
                self.refresh_address();
                self.focus_page();
            }
            Event::Colors => self.paint(),
            Event::CloseAsked => self.close_window(),
            Event::WindowGone => {
                engine::put_pages_in(None);
                self.parts = None;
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
            Command::Close(id) => self.close(id),
            Command::ReopenTab => {
                if let Some(mut s) = self.closed.pop() {
                    s.id = self.new_id();
                    let id = s.id;
                    self.tabs.push(Tab::new(s));
                    self.rebuild();
                    self.show(id);
                }
            }
            Command::Show(id) => self.show(id),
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
            Command::Address => self.focus_address(),
            Command::FullScreen => {
                if let Some(p) = &self.parts {
                    p.window.set_fullscreen((p.window.is_fullscreen() == 0) as i32);
                }
            }
            Command::Downloads => desktop::open_folder(&desktop::downloads_folder()),
            Command::Back | Command::Forward | Command::Reload | Command::Tools | Command::Zoom(_) => {
                let active = self.active;
                let Some(x) = self.tab(active) else { return };
                let (Some(b), loading) = (x.browser.clone(), x.loading) else { return };
                match c {
                    Command::Back => b.go_back(),
                    Command::Forward => b.go_forward(),
                    Command::Reload if loading => b.stop_load(),
                    Command::Reload => b.reload(),
                    _ => {}
                }
                let Some(h) = b.host() else { return };
                match c {
                    Command::Tools if h.has_dev_tools() != 0 => h.close_dev_tools(),
                    Command::Tools => h.show_dev_tools(None, None, None, None),
                    Command::Zoom(1) => h.zoom(ZoomCommand::IN),
                    Command::Zoom(0) => h.zoom(ZoomCommand::RESET),
                    Command::Zoom(_) => h.zoom(ZoomCommand::OUT),
                    _ => {}
                }
            }
        }
    }

    fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|x| x.saved.id == id)
    }
    fn page(&mut self, page: Page) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|x| x.page == page && page != 0)
    }
    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }
    /// Tabs of the current space, in the order of the list. The essentials show in every space.
    fn visible(&self) -> Vec<u64> {
        let here = |x: &&Tab| x.saved.pinned || x.saved.space == self.session.main.space;
        let rank = |x: &Tab| if x.saved.pinned { 0 } else { 2 - x.saved.kept as u8 };
        let mut v: Vec<&Tab> = self.tabs.iter().filter(here).collect();
        v.sort_by_key(|x| rank(x));
        v.into_iter().map(|x| x.saved.id).collect()
    }
    /// `beside` puts it after the active tab instead of the end.
    fn add_tab(&mut self, url: &str, beside: bool) -> u64 {
        let id = self.new_id();
        let space = self.session.main.space;
        let saved =
            SavedTab { id, uid: store::new_uid(), url: url.into(), space, used: store::now(), ..Default::default() };
        let at = self.tabs.iter().position(|x| x.saved.id == self.active && beside).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, Tab::new(saved));
        self.rebuild();
        id
    }

    fn new_tab_url(&self) -> String {
        let mut sites: Vec<Favorite> = match &self.session.settings.home_sites {
            Some(v) => v.clone(),
            None => self.favorites.iter().filter(|f| f.folder.is_empty()).take(8).cloned().collect(),
        };
        if self.session.settings.show_frequent {
            sites.extend(store::frequent_sites(&self.history, &sites, 6));
        }
        new_tab_page(&self.theme, &sites)
    }
    /// Gives a page to a tab that has none.
    fn wake(&mut self, id: u64) {
        let home = self.new_tab_url();
        let Some(x) = self.tabs.iter_mut().find(|x| x.saved.id == id && x.view.is_none()) else { return };
        let Some(p) = &self.parts else { return };
        let url = if x.saved.url.is_empty() { &home } else { &x.saved.url };
        let Some(v) = engine::create_page(id, url) else { return };
        v.set_visible(0);
        v.set_prefer_accelerators(1);
        p.pages.add_child_view(Some(&mut View::from(&v)));
        x.view = Some(v);
    }
    fn load_behind(&mut self, id: u64) {
        self.wake(id);
        self.refresh_row(id);
    }
    fn show(&mut self, id: u64) {
        if self.tab(id).is_none() {
            return;
        }
        self.closing = false;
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
        if let Some(v) = self.tab(id).and_then(|x| x.view.as_ref()) {
            v.set_background_color(engine::PAPER);
        }
        if let Some(p) = &self.parts {
            p.pages.layout();
        }
        for id in self.visible() {
            self.refresh_row(id);
        }
        self.refresh_address();
        self.refresh_bar();
        self.focus_active();
        self.save_soon();
    }
    fn go(&mut self, url: &str) {
        let id = self.active;
        let Some(x) = self.tab(id) else { return };
        match x.browser.as_ref().and_then(|b| b.main_frame()) {
            Some(f) => f.load_url(Some(&url.into())),
            None => x.saved.url = url.into(),
        }
        self.focus_page();
    }
    fn close(&mut self, id: u64) {
        let Some(x) = self.tab(id) else { return };
        // The page can ask the user first. The tab goes with `Event::Closed`.
        match x.browser.as_ref().and_then(|b| b.host()) {
            Some(h) => h.close_browser(0),
            None => self.remove(id),
        }
    }
    fn page_closed(&mut self, page: Page) {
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
    fn remove(&mut self, id: u64) {
        let before = self.visible();
        let at = before.iter().position(|x| *x == id).unwrap_or(0);
        self.drop_view(id);
        let Some(i) = self.tabs.iter().position(|x| x.saved.id == id) else { return };
        let gone = self.tabs.remove(i);
        if store::is_web(&gone.saved.url) {
            self.closed.push(gone.saved);
            let extra = self.closed.len().saturating_sub(MAX_CLOSED);
            self.closed.drain(..extra);
        }
        self.rebuild();
        if self.active == id {
            let v = self.visible();
            let next = v.get(at).or(v.last()).copied();
            let next = next.unwrap_or_else(|| self.add_tab("", false));
            self.show(next);
        }
        self.save_soon();
    }

    fn address_changed(&mut self, page: Page, url: &str) {
        let active = self.active;
        let Some(x) = self.page(page) else { return };
        let url = public_url(url);
        if x.saved.url != url {
            if store::origin(&x.saved.url) != store::origin(url) {
                x.icon = read_icon(url);
            }
            x.saved.url = url.into();
            x.saved.title.clear();
        }
        x.blocked = 0;
        let id = x.saved.id;
        if store::is_web(url) {
            self.visit(url);
        }
        self.refresh_row(id);
        if id == active {
            self.refresh_blocked();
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
        if self.history.len() > store::MAX_HISTORY {
            self.history.sort_by_key(|v| std::cmp::Reverse(v.time));
            self.history.truncate(store::MAX_HISTORY);
        }
    }

    fn save_soon(&mut self) {
        if !std::mem::replace(&mut self.dirty, true) {
            engine::post_later(Event::Save, SAVE_DELAY);
        }
    }
    fn save(&mut self) {
        self.dirty = false;
        // Until the tabs are read, there is nothing to write.
        if self.tabs.is_empty() {
            return;
        }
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
        if let Ok(o) = serde_json::to_vec(&self.session) {
            store::write("session.json", &o);
        }
        if let Ok(o) = serde_json::to_vec(&self.history) {
            store::write("history.json", &o);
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
    fn close_when_ready(&self) {
        if self.tabs.iter().all(|x| x.browser.is_none()) {
            CAN_CLOSE.set(true);
            if let Some(p) = &self.parts {
                p.window.close();
            }
        }
    }
}

wrap_button_delegate! {
    struct Press { command: Command, width: i32, height: i32 }
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.width, height: self.height }
        }
    }
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) {
            engine::post(Event::Command(self.command));
        }
    }
}
wrap_panel_delegate! {
    struct Sized { width: i32, height: i32 }
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.width, height: self.height }
        }
    }
    impl PanelDelegate {}
}
wrap_textfield_delegate! {
    struct AddressKeys {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            match e.windows_key_code {
                0x0d => engine::post(Event::AddressTyped),
                0x1b => engine::post(Event::AddressLeft),
                _ => return 0,
            }
            1
        }
    }
}
wrap_window_delegate! {
    struct Frame { place: Option<[i32; 4]>, maximized: bool, theme: Theme }
    impl ViewDelegate {
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 560, height: 360 }
        }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            engine::post(Event::WindowGone);
        }
        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            let [x, y, width, height] = self.place.unwrap_or([0, 0, 1280, 800]);
            Rect { x, y, width, height }
        }
        fn initial_show_state(&self, _window: Option<&mut Window>) -> ShowState {
            if self.maximized { ShowState::MAXIMIZED } else { ShowState::NORMAL }
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            if CAN_CLOSE.get() {
                return 1;
            }
            engine::post(Event::CloseAsked);
            0
        }
        fn on_accelerator(&self, _window: Option<&mut Window>, command: i32) -> i32 {
            let Some(s) = SHORTCUTS.get(command as usize) else { return 0 };
            engine::post(Event::Command(s.2));
            1
        }
        fn on_theme_colors_changed(&self, window: Option<&mut Window>, _chrome_theme: i32) {
            let Some(w) = window else { return };
            let t = self.theme;
            let colors = [
                (ColorId::COLOR_PRIMARY_BACKGROUND, t.base),
                (ColorId::COLOR_DIALOG_BACKGROUND, t.base),
                (ColorId::COLOR_TEXTFIELD_BACKGROUND, over(t.field, t.base)),
                (ColorId::COLOR_TEXTFIELD_FOREGROUND, t.ink),
                (ColorId::COLOR_TEXTFIELD_FOREGROUND_PLACEHOLDER, t.muted),
            ];
            for (id, c) in colors {
                w.set_theme_color(sys::cef_color_id_t::from(id) as i32, argb(c));
            }
            engine::post(Event::Colors);
        }
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
        /// Links the window to `lys.desktop`, for its icon in the dock.
        fn linux_window_properties(&self, _window: Option<&mut Window>, p: Option<&mut LinuxWindowProperties>) -> i32 {
            let Some(p) = p else { return 0 };
            for name in [&mut p.wayland_app_id, &mut p.wm_class_class, &mut p.wm_class_name] {
                *name = "lys".into();
            }
            1
        }
    }
}

/// The window and its parts.
impl App {
    fn button(&self, text: &str, hint: &str, command: Command, width: i32, height: i32) -> Option<LabelButton> {
        let b = label_button_create(Some(&mut Press::new(command, width, height)), Some(&text.into()))?;
        b.set_enabled_text_colors(argb(self.theme.ink));
        b.set_text_color(ButtonState::DISABLED, argb(Color { a: 0.4, ..self.theme.muted }));
        b.set_background_color(argb(self.theme.base));
        b.set_tooltip_text(Some(&hint.into()));
        b.set_accessible_name(Some(&hint.into()));
        b.set_maximum_size(Some(&Size { width, height }));
        b.set_minimum_size(Some(&Size { width, height }));
        Some(b)
    }
    fn panel(
        &self,
        width: i32,
        height: i32,
        horizontal: bool,
        space: i32,
        inside: [i32; 4],
    ) -> Option<(Panel, BoxLayout)> {
        let p = panel_create(Some(&mut Sized::new(width, height)))?;
        p.set_background_color(argb(self.theme.base));
        let [top, left, bottom, right] = inside;
        let layout = p.set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: horizontal as i32,
            between_child_spacing: space,
            inside_border_insets: Insets { top, left, bottom, right },
            cross_axis_alignment: if horizontal { AxisAlignment::CENTER } else { AxisAlignment::STRETCH },
            ..Default::default()
        }))?;
        Some((p, layout))
    }
    fn side_width(&self) -> i32 {
        self.session.settings.sidebar_width.clamp(180.0, 400.0) as i32
    }

    fn open_window(&mut self) {
        let w = &self.session.main;
        let mut frame = Frame::new(w.window.filter(|b| b[2] > 200 && b[3] > 200), w.maximized, self.theme);
        let Some(window) = window_create_top_level(Some(&mut frame)) else { return quit_message_loop() };
        self.parts = self.build(window);
        if self.parts.is_none() {
            return quit_message_loop();
        }
        engine::put_pages_in(self.parts.as_ref().map(|p| p.pages.clone()));
        engine::follow(&self.session.settings);
        let restore = self.session.settings.startup != "new";
        let keep = |x: &SavedTab| restore || x.pinned || x.kept;
        self.tabs = std::mem::take(&mut self.session.main.tabs).into_iter().filter(keep).map(Tab::new).collect();
        self.rebuild();
        let asked = engine::asked_addresses();
        for url in &asked {
            self.active = self.add_tab(url, false);
        }
        let v = self.visible();
        let id = if v.contains(&self.active) && (restore || !asked.is_empty()) {
            self.active
        } else {
            self.add_tab("", false)
        };
        self.show(id);
        if let Some(p) = &self.parts {
            p.window.show();
        }
        self.focus_active();
    }
    fn build(&self, window: Window) -> Option<Parts> {
        let row = window.set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 1,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        window.set_background_color(argb(self.theme.base));
        window.set_title(Some(&"Lys".into()));
        if let Some(mut icon) = image_create() {
            icon.add_png(1.0, Some(include_bytes!("../../assets/lys.png")));
            window.set_window_icon(Some(&mut icon));
            window.set_window_app_icon(Some(&mut icon));
        }

        let width = self.side_width();
        let (side, column) = self.panel(width, 0, false, 6, [8, 8, 8, 0])?;
        let inner = width - 8;
        let new = self.button(&format!("+   {}", t("new_tab")), &t("new_tab"), Command::NewTab, inner, ROW)?;
        let list = panel_create(None)?;
        list.set_background_color(argb(self.theme.base));
        list.set_to_box_layout(Some(&BoxLayoutSettings {
            between_child_spacing: 2,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        let scroll = scroll_view_create(None)?;
        scroll.set_background_color(argb(self.theme.base));
        scroll.set_content_view(Some(&mut View::from(&list)));
        let download = self.button("", &t("open_folder"), Command::Downloads, inner, ROW)?;
        download.set_visible(0);
        side.add_child_view(Some(&mut View::from(&new)));
        side.add_child_view(Some(&mut View::from(&scroll)));
        side.add_child_view(Some(&mut View::from(&download)));
        column.set_flex_for_view(Some(&mut View::from(&scroll)), 1);

        let (main, column) = self.panel(0, 0, false, 0, [0; 4])?;
        let (bar, line) = self.panel(0, BAR, true, 6, [6, 8, 6, 8])?;
        let back = self.button("\u{2190}", &t("back"), Command::Back, 36, 34)?;
        let forward = self.button("\u{2192}", &t("forward"), Command::Forward, 36, 34)?;
        let reload = self.button("\u{21bb}", &t("reload"), Command::Reload, 36, 34)?;
        for b in [&back, &forward, &reload] {
            b.set_horizontal_alignment(HorizontalAlignment::CENTER);
            b.set_font_list(Some(&"sans-serif, 17px".into()));
        }
        let blocked = self.button("", &t("blocked_here"), Command::Address, 52, 34)?;
        blocked.set_horizontal_alignment(HorizontalAlignment::CENTER);
        blocked.set_enabled_text_colors(argb(self.theme.accent));
        let address = textfield_create(Some(&mut AddressKeys::new()))?;
        address.set_placeholder_text(Some(&t("search_placeholder").as_str().into()));
        address.set_accessible_name(Some(&t("address").as_str().into()));
        address.set_font_list(Some(&"sans-serif, 14px".into()));
        address.set_background_color(argb(over(self.theme.field, self.theme.base)));
        address.apply_text_color(argb(self.theme.ink), None);
        for v in
            [View::from(&back), View::from(&forward), View::from(&reload), View::from(&address), View::from(&blocked)]
        {
            bar.add_child_view(Some(&mut v.clone()));
        }
        line.set_flex_for_view(Some(&mut View::from(&address)), 1);
        let pages = panel_create(None)?;
        pages.set_background_color(argb(self.theme.base));
        pages.set_to_fill_layout();
        main.add_child_view(Some(&mut View::from(&bar)));
        main.add_child_view(Some(&mut View::from(&pages)));
        column.set_flex_for_view(Some(&mut View::from(&pages)), 1);

        window.add_child_view(Some(&mut View::from(&side)));
        window.add_child_view(Some(&mut View::from(&main)));
        row.set_flex_for_view(Some(&mut View::from(&main)), 1);
        for (i, (with, key, _)) in SHORTCUTS.iter().enumerate() {
            let held = |k: u8| (with & k != 0) as i32;
            window.set_accelerator(i as i32, *key, held(SHIFT), held(CTRL), held(ALT), 1);
        }
        window.layout();
        Some(Parts { window, side, list, scroll, bar, pages, address, back, forward, reload, blocked, download, new })
    }

    /// Makes the lines of the list again, after tabs came or went.
    fn rebuild(&mut self) {
        let ids = self.visible();
        for id in &ids {
            if self.tabs.iter().any(|x| x.saved.id == *id && x.row.is_none()) {
                let row = self.new_row(*id);
                if let Some(x) = self.tab(*id) {
                    x.row = row;
                }
            }
        }
        let Some(p) = &self.parts else { return };
        p.list.remove_all_child_views();
        for id in &ids {
            if let Some(r) = self.tabs.iter().find(|x| x.saved.id == *id).and_then(|x| x.row.as_ref()) {
                p.list.add_child_view(Some(&mut View::from(&r.panel)));
            }
        }
        // The scroll view takes the size of the list as it is.
        p.list.set_size(Some(&Size { width: self.side_width() - 8, height: ids.len() as i32 * (ROW + 2) }));
        p.list.layout();
        ids.into_iter().for_each(|id| self.refresh_row(id));
    }
    fn new_row(&self, id: u64) -> Option<Row> {
        let width = self.side_width() - 8;
        let (panel, line) = self.panel(width, ROW, true, 0, [0; 4])?;
        let name = self.button("", "", Command::Show(id), width - 32, ROW)?;
        name.set_horizontal_alignment(HorizontalAlignment::LEFT);
        let close = self.button("\u{d7}", &t("close_tab"), Command::Close(id), 32, ROW)?;
        close.set_horizontal_alignment(HorizontalAlignment::CENTER);
        close.set_enabled_text_colors(argb(self.theme.muted));
        panel.add_child_view(Some(&mut View::from(&name)));
        panel.add_child_view(Some(&mut View::from(&close)));
        line.set_flex_for_view(Some(&mut View::from(&name)), 1);
        Some(Row { panel, name, close })
    }
    fn refresh_row(&self, id: u64) {
        let Some(x) = self.tabs.iter().find(|x| x.saved.id == id) else { return };
        let Some(r) = &x.row else { return };
        let label = x.label();
        // About seven units for each letter, next to the icon and the cross.
        let longest = ((self.side_width() - 80) / 7).max(8) as usize;
        r.name.set_text(Some(&shorten(&label, longest).as_str().into()));
        r.name.set_tooltip_text(Some(&label.as_str().into()));
        r.name.set_accessible_name(Some(&label.as_str().into()));
        r.name.set_image(ButtonState::NORMAL, x.icon.clone().as_mut());
        let active = id == self.active;
        let ground = argb(if active { self.theme.raised } else { self.theme.base });
        r.panel.set_background_color(ground);
        r.name.set_background_color(ground);
        r.close.set_background_color(ground);
        r.name.set_enabled_text_colors(argb(if active { self.theme.ink } else { self.theme.muted }));
    }
    /// Puts back the colors of the parts that do not have those of the window.
    fn paint(&self) {
        let Some(p) = &self.parts else { return };
        let base = argb(self.theme.base);
        for b in [&p.back, &p.forward, &p.reload, &p.blocked, &p.download, &p.new] {
            b.set_background_color(base);
        }
        for x in [&p.side, &p.list, &p.bar, &p.pages] {
            x.set_background_color(base);
        }
        p.scroll.set_background_color(base);
        p.address.set_background_color(argb(over(self.theme.field, self.theme.base)));
        p.address.apply_text_color(argb(self.theme.ink), None);
        for v in self.tabs.iter().filter_map(|x| x.view.as_ref()) {
            v.set_background_color(engine::PAPER);
        }
        self.visible().into_iter().for_each(|id| self.refresh_row(id));
    }
    fn refresh_bar(&self) {
        let Some(p) = &self.parts else { return };
        let Some(x) = self.tabs.iter().find(|x| x.saved.id == self.active) else { return };
        p.back.set_enabled(x.back as i32);
        p.forward.set_enabled(x.forward as i32);
        let (sign, hint) = if x.loading { ("\u{d7}", t("stop")) } else { ("\u{21bb}", t("reload")) };
        p.reload.set_text(Some(&sign.into()));
        p.reload.set_tooltip_text(Some(&hint.as_str().into()));
        p.reload.set_accessible_name(Some(&hint.as_str().into()));
        p.window.set_title(Some(&format!("{} \u{2013} Lys", x.label()).as_str().into()));
        self.refresh_blocked();
    }
    fn refresh_blocked(&self) {
        let Some(p) = &self.parts else { return };
        let n = self.tabs.iter().find(|x| x.saved.id == self.active).map_or(0, |x| x.blocked);
        let text = if n == 0 { String::new() } else { format!("\u{2298} {n}") };
        p.blocked.set_text(Some(&text.as_str().into()));
    }
    fn refresh_address(&self) {
        let Some(p) = &self.parts else { return };
        let url = self.tabs.iter().find(|x| x.saved.id == self.active).map_or("", |x| x.saved.url.as_str());
        p.address.set_text(Some(&store::display_url(url).into()));
        p.address.apply_text_color(argb(self.theme.ink), None);
    }
    /// Shows the whole address, ready to be replaced or copied.
    fn focus_address(&self) {
        let Some(p) = self.parts.as_ref().filter(|_| !self.page_full) else { return };
        let url = self.tabs.iter().find(|x| x.saved.id == self.active).map_or("", |x| x.saved.url.as_str());
        p.address.set_text(Some(&url.into()));
        p.address.request_focus();
        p.address.select_all(0);
    }
    /// A new tab waits for an address, and any other one shows its page.
    fn focus_active(&self) {
        let is_new = self.tabs.iter().any(|x| x.saved.id == self.active && x.saved.url.is_empty());
        let typing = self.parts.as_ref().is_some_and(|p| p.address.has_focus() != 0);
        match (is_new, typing) {
            // What is already typed stays.
            (true, true) => {}
            (true, false) => self.focus_address(),
            _ => self.focus_page(),
        }
    }
    fn focus_page(&self) {
        if let Some(v) = self.tabs.iter().find(|x| x.saved.id == self.active).and_then(|x| x.view.as_ref()) {
            v.request_focus();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_destinations() {
        let s = store::Settings::default();
        let go = |typed| destination(typed, &s).unwrap_or_default();
        assert_eq!(go("example.com"), "https://example.com");
        assert_eq!(go("weather paris"), "https://www.google.com/search?q=weather%20paris");
        assert_eq!(go("@ddg a b"), "https://duckduckgo.com/?q=a%20b");
        assert_eq!(go("  "), "");
    }
    #[test]
    fn new_tab_page_escapes_names() {
        let site =
            |url: &str, title: &str| Favorite { url: url.into(), title: title.into(), folder: vec![], tags: vec![] };
        let sites = [site("https://a.fr/\"><script>", "<b>"), site("javascript:alert(1)", "x")];
        let url = new_tab_page(&Theme::new(2.0, 20.0, true), &sites);
        let html = String::from_utf8(BASE64_STANDARD.decode(&url[NEW_TAB.len()..]).unwrap()).unwrap();
        assert!(html.contains("https://a.fr/&quot;&gt;&lt;script&gt;") && html.contains("&lt;b&gt;"));
        assert!(!html.contains("javascript:") && !html.contains("<script"));
        assert_eq!(public_url(&url), "");
    }
    #[test]
    fn shortcuts_are_unique() {
        for (i, s) in SHORTCUTS.iter().enumerate() {
            assert!(!SHORTCUTS[..i].iter().any(|x| (x.0, x.1) == (s.0, s.1)), "{s:?}");
        }
    }
    #[test]
    fn shortens_names() {
        assert_eq!(shorten("abcdef", 6), "abcdef");
        assert_eq!(shorten("abc defg", 5), "abc\u{2026}");
    }
}
