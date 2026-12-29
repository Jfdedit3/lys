//! Between `App` and the web views of the app. `kit` has the few parts of the engine that the shared code holds, with
//! the names that they have on Linux: here, each call becomes an order that the app follows once Lys has decided.
use crate::{
    app::{self, Command},
    blocker::{Blocker, Verdict},
    bridge, links,
    store::{self, DownloadState, SearchEngine},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{
        LazyLock, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// Pages are told apart by the number of their web view. Those of the tabs have the number of the tab, and the app
/// chooses the ones of the pages that sites open.
pub type Page = i32;
/// Number of the sidebar.
const SIDE: Page = -1;
pub const NAME: &str = "Android WebView";

pub mod kit {
    use super::{load, order, post, url_of};
    use serde_json::json;

    pub struct CefString(pub String);
    impl From<&str> for CefString {
        fn from(s: &str) -> Self {
            CefString(s.into())
        }
    }
    #[derive(Clone)]
    pub struct Image(pub Vec<u8>);

    #[derive(Clone)]
    pub struct Browser(pub i32);
    #[derive(Clone)]
    pub struct BrowserHost(i32);
    #[derive(Clone)]
    pub struct Frame(i32);
    #[derive(Clone)]
    pub struct BrowserView(pub i32);
    #[derive(Clone, Copy)]
    #[allow(clippy::upper_case_acronyms)]
    pub enum ZoomCommand {
        IN,
        RESET,
        OUT,
    }
    fn act(page: i32, what: &str) {
        order(json!({ "do": what, "page": page }));
    }
    impl Browser {
        pub fn identifier(&self) -> i32 {
            self.0
        }
        pub fn host(&self) -> Option<BrowserHost> {
            Some(BrowserHost(self.0))
        }
        pub fn main_frame(&self) -> Option<Frame> {
            Some(Frame(self.0))
        }
        pub fn go_back(&self) {
            act(self.0, "back");
        }
        pub fn go_forward(&self) {
            act(self.0, "forward");
        }
        pub fn reload(&self) {
            act(self.0, "reload");
        }
        pub fn reload_ignore_cache(&self) {
            act(self.0, "reload_fresh");
        }
        pub fn stop_load(&self) {
            act(self.0, "stop");
        }
    }
    impl Frame {
        pub fn url(&self) -> String {
            url_of(self.0)
        }
        pub fn load_url(&self, url: Option<&CefString>) {
            if let Some(u) = url {
                load(self.0, &u.0);
            }
        }
    }
    impl BrowserHost {
        /// Nothing asks the user first here.
        pub fn close_browser(&self, _force: i32) {
            post(super::Event::Closed(self.0));
        }
        pub fn start_download(&self, url: Option<&CefString>) {
            if let Some(u) = url {
                order(json!({ "do": "download", "page": self.0, "url": u.0 }));
            }
        }
        pub fn print(&self) {
            act(self.0, "print");
        }
        pub fn zoom(&self, by: ZoomCommand) {
            let by = match by {
                ZoomCommand::IN => 1,
                ZoomCommand::RESET => 0,
                ZoomCommand::OUT => -1,
            };
            order(json!({ "do": "zoom", "page": self.0, "by": by }));
        }
        // Another computer opens the developer tools.
        pub fn has_dev_tools(&self) -> i32 {
            0
        }
        pub fn close_dev_tools(&self) {}
        pub fn show_dev_tools(&self, _: Option<()>, _: Option<()>, _: Option<()>, _: Option<()>) {}
    }
    impl BrowserView {
        /// `App` hides the others when it shows one.
        pub fn set_visible(&self, on: i32) {
            if on != 0 {
                act(self.0, "show");
            }
        }
    }

    /// What stops a download, by its number.
    #[derive(Clone)]
    pub struct DownloadItemCallback(pub u32);
    impl DownloadItemCallback {
        pub fn cancel(&self) {
            order(json!({ "do": "cancel_download", "number": self.0 }));
        }
        // The downloads of Android only stop on their own, without a network.
        pub fn pause(&self) {}
        pub fn resume(&self) {}
    }
}
use kit::*;

#[derive(Clone)]
#[allow(dead_code)]
pub enum Event {
    Ready,
    Created(u64, Browser),
    Popup(BrowserView, Browser, bool),
    Closed(Page),
    Gone(Page),
    Address(Page, String),
    Title(Page, String),
    Icon(Page, String),
    IconReceived(Page, Image),
    Loading(Page, bool, bool, bool),
    FullScreen(Page, bool),
    Blocked(Page),
    Open(String, bool),
    Download(Progress, Option<DownloadItemCallback>),
    Command(app::Command),
    Wanted(String, bridge::Asked),
    Said(Page, String, String),
    Side,
    Lists,
    AddressTyped,
    AddressLeft,
    FindTyped,
    FindLeft,
    Found(i32, i32),
    Asks(Page, String, Vec<&'static str>, Answer),
    Menu(app::Command, String),
    Folder(String),
    Crashed(Page),
    CloseAsked,
    Colors,
    WindowGone,
    Save,
}
/// What answers a page: the number that the app gave to its question.
#[derive(Clone)]
pub struct Answer(u64);
impl Answer {
    pub fn give(self, yes: bool) {
        order(json!({ "do": "answer", "number": self.0, "yes": yes }));
    }
}
#[derive(Clone)]
pub struct Progress {
    pub number: u32,
    pub url: String,
    pub path: String,
    pub state: DownloadState,
    pub received: i64,
    pub total: i64,
}

enum Item {
    Shared(Event),
    /// What only Android has.
    Own(Value),
}
thread_local! {
    static EVENTS: RefCell<VecDeque<Item>> = RefCell::default();
    static ORDERS: RefCell<Vec<Value>> = RefCell::default();
    static URLS: RefCell<HashMap<Page, String>> = RefCell::default();
    /// Addresses that another app asked for before the window was open.
    static ASKED: RefCell<Vec<String>> = RefCell::default();
}
pub fn order(o: Value) {
    ORDERS.with_borrow_mut(|v| v.push(o));
}
pub fn post(event: Event) {
    EVENTS.with_borrow_mut(|v| v.push_back(Item::Shared(event)));
}
pub fn post_own(v: Value) {
    EVENTS.with_borrow_mut(|q| q.push_back(Item::Own(v)));
}
/// The app sends these names back once the time has passed.
pub fn post_later(event: Event, delay: Duration) {
    let name = match event {
        Event::Side => "side",
        Event::Lists => "lists",
        Event::Save => "save",
        e => return post(e),
    };
    order(json!({ "do": "later", "event": name, "wait": delay.as_millis() as u64 }));
}
/// Handles all that waits, and gives the orders that come out of it.
pub fn run() -> String {
    while let Some(e) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
        match e {
            Item::Shared(e) => app::handle(e),
            Item::Own(v) => app::window::receive(&v),
        }
    }
    if let Some(state) = app::window::changed() {
        order(json!({ "do": "state", "state": state }));
    }
    Value::from(ORDERS.take()).to_string()
}
fn kind_of_ask(name: &str) -> Option<&'static str> {
    ["camera", "microphone", "location", "midi"].into_iter().find(|n| *n == name)
}
fn command(name: &str) -> Option<Command> {
    Some(match name {
        "new" => Command::NewTab,
        "close" => Command::CloseTab,
        "back" => Command::Back,
        "forward" => Command::Forward,
        "reload" => Command::Reload,
        "home" => Command::Home,
        "favorite" => Command::Favorite,
        "allow" => Command::Allow,
        "print" => Command::Print,
        "find" => Command::Find,
        "find_next" => Command::FindStep(true),
        "find_back" => Command::FindStep(false),
        "find_close" => Command::CloseFind,
        "next_space" => Command::NextSpace(true),
        "settings" => Command::Page("settings"),
        "favorites" => Command::Page("favorites"),
        "reading" => Command::Page("reading"),
        "history" => Command::Page("history"),
        "downloads" => Command::Page("downloads"),
        _ => return None,
    })
}
/// Reads what the app says.
pub fn receive(v: &Value) {
    let page = v["page"].as_i64().unwrap_or(0) as Page;
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let on = |k: &str| v[k].as_bool().unwrap_or(false);
    let number = |k: &str| v[k].as_i64().unwrap_or(0);
    post(match v["is"].as_str().unwrap_or_default() {
        "address" => {
            let url = text("url");
            URLS.with_borrow_mut(|u| u.insert(page, url.clone()));
            post(Event::Address(page, url));
            return post_own(json!({ "is": "moved", "page": page }));
        }
        "title" => Event::Title(page, text("title")),
        "loading" => {
            post(Event::Loading(page, on("loading"), on("back"), on("forward")));
            if !on("loading") {
                post_own(json!({ "is": "loaded", "page": page }));
            }
            return;
        }
        "blocked" => {
            (1..number("count").clamp(1, 1000)).for_each(|_| post(Event::Blocked(page)));
            Event::Blocked(page)
        }
        "popup" => Event::Popup(BrowserView(page), Browser(page), on("behind")),
        "closed" => Event::Closed(page),
        "crashed" => Event::Crashed(page),
        "open" => Event::Open(text("url"), on("behind")),
        "said" if page == app::site::TRANSLATOR => {
            return post_own(json!({ "is": "translator", "text": text("text") }));
        }
        "said" => return bridge::receive(page, &text("name"), &text("text")),
        "command" => match command(&text("name")) {
            Some(c) => Event::Command(c),
            None => return,
        },
        "find" => {
            app::window::set_words(text("text"));
            Event::FindTyped
        }
        "found" => Event::Found(number("at") as i32, number("count") as i32),
        "asks" => {
            let names: Vec<_> = v["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
            let known: Vec<_> = names.iter().filter_map(|n| kind_of_ask(n)).collect();
            let answer = Answer(v["number"].as_u64().unwrap_or(0));
            if known.is_empty() || known.len() < names.len() {
                return answer.give(false);
            }
            match app::site::answer_now(&text("origin"), &known, answer) {
                Some(answer) => Event::Asks(page, text("origin"), known, answer),
                None => return,
            }
        }
        "menu" => match text("name").as_str() {
            "open" => Event::Menu(Command::OpenLink, text("about")),
            "save" => Event::Menu(Command::SavePicture, text("about")),
            "search" => Event::Menu(Command::Search, text("about")),
            _ => return,
        },
        "download" => {
            let state = serde_json::from_value(v["state"].clone()).unwrap_or(DownloadState::Stopped);
            let id = number("number") as u32;
            let url = Some(text("url")).filter(|u| store::is_web(u)).unwrap_or_default();
            let (path, received, total) = (text("path"), number("received"), number("total"));
            Event::Download(Progress { number: id, url, path, state, received, total }, Some(DownloadItemCallback(id)))
        }
        "side" => Event::Side,
        "lists" => Event::Lists,
        "save" => Event::Save,
        _ => return post_own(v.clone()),
    });
}

/// Filters requests on the threads of the network, and prepares pages on the one of the interface.
static BLOCKER: LazyLock<Mutex<Blocker>> = LazyLock::new(Mutex::default);
static CLEAN_LINKS: AtomicBool = AtomicBool::new(false);
static HTTPS_ONLY: AtomicBool = AtomicBool::new(false);
/// Sites that the user opens without encryption, until Lys closes.
static INSECURE: Mutex<Vec<String>> = Mutex::new(vec![]);
static ENGINE: Mutex<Option<SearchEngine>> = Mutex::new(None);
static VERSION: OnceLock<String> = OnceLock::new();
pub fn blocker() -> MutexGuard<'static, Blocker> {
    BLOCKER.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn start(about: &Value) {
    crate::desktop::set_about(about);
    let _ = VERSION.set(about["engine"].as_str().unwrap_or("?").into());
    ASKED.set(about["url"].as_str().filter(|u| store::is_web(u)).map(String::from).into_iter().collect());
    EVENTS.take();
    ORDERS.take();
    URLS.take();
}
pub fn asked_addresses() -> Vec<String> {
    ASKED.take()
}
pub fn version() -> &'static str {
    VERSION.get().map_or("?", |v| v)
}
pub fn follow(s: &store::Settings) {
    CLEAN_LINKS.store(s.clean_links, Ordering::Relaxed);
    HTTPS_ONLY.store(s.https_only, Ordering::Relaxed);
    // The blocker refuses the trackers themselves.
    let cookies = s.other_cookies == "allow" || s.other_cookies == "trackers" && s.blocker;
    order(json!({
        "do": "follow", "gpc": s.gpc, "float": s.auto_float, "cookies": cookies, "script": app::site::scripts(s),
    }));
    blocker().follow(s);
}
/// The search engine that gives suggestions, or none when the user does not want any.
pub fn set_engine(e: Option<SearchEngine>) {
    *ENGINE.lock().unwrap_or_else(|x| x.into_inner()) = e;
}
pub fn suggest(typed: &str) -> Vec<String> {
    let e = ENGINE.lock().unwrap_or_else(|x| x.into_inner()).clone();
    e.map(|e| links::suggestions(&e, typed)).unwrap_or_default()
}
/// Reads the lists of the blocker again, on another thread.
pub fn prepare_lists(s: &store::Settings) {
    if s.blocker {
        crate::blocker::prepare(s, |rules| {
            blocker().load(&rules);
        });
    }
}
/// The address that takes the place of this one: without what follows people, and with encryption.
pub fn clean(url: &str) -> Option<String> {
    let clean = CLEAN_LINKS.load(Ordering::Relaxed).then(|| links::without_trackers(url)).flatten();
    let now = clean.as_deref().unwrap_or(url);
    let is_known = || INSECURE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h == store::host(url));
    let rest = now.strip_prefix("http://").filter(|_| HTTPS_ONLY.load(Ordering::Relaxed) && !store::is_local(url));
    match rest.filter(|_| !is_known()) {
        Some(rest) => Some(format!("https://{rest}")),
        None => clean,
    }
}
pub fn allow_insecure(url: &str) {
    INSECURE.lock().unwrap_or_else(|e| e.into_inner()).push(store::host(url).into());
}
/// Name of the port of the scripts of the blocker, which changes each time Lys starts.
pub fn port() -> &'static str {
    static PORT: OnceLock<String> = OnceLock::new();
    PORT.get_or_init(|| format!("p{:016x}", store::new_uid()))
}

/// A web view does not say what a request is for. Its header and its name tell most of the time.
fn kinds(url: &str, accept: &str) -> &'static [&'static str] {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    let ending = name.rsplit_once('.').map_or("", |x| x.1);
    if accept.starts_with("text/css") {
        return &["stylesheet"];
    }
    if accept.starts_with("text/html") {
        return &["subdocument"];
    }
    if accept.starts_with("image/") {
        return &["image"];
    }
    match ending {
        "js" | "mjs" => &["script"],
        "css" => &["stylesheet"],
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "ico" => &["image"],
        "woff" | "woff2" | "ttf" | "otf" => &["font"],
        "mp4" | "webm" | "m3u8" | "mpd" | "ts" | "m4s" | "mp3" | "m4a" | "ogg" => &["media", "xmlhttprequest"],
        "json" | "xml" => &["xmlhttprequest"],
        _ if accept.contains("json") || accept.contains("event-stream") => &["xmlhttprequest"],
        _ => &["script", "xmlhttprequest"],
    }
}
/// Nothing for a request that can go on. A blocked one gets an empty answer.
pub fn check(url: &str, site: &str, accept: &str) -> Option<String> {
    let mut b = blocker();
    kinds(url, accept).iter().find_map(|kind| match b.check(url, site, kind) {
        Verdict::Allowed => None,
        Verdict::Blocked => Some(String::new()),
        Verdict::Replaced(kind, content) => Some(format!("{kind};{}", BASE64_STANDARD.encode(content))),
    })
}

pub fn owned(s: String) -> String {
    s
}
pub fn png(image: &Image) -> Option<Vec<u8>> {
    Some(image.0.clone()).filter(|b| b.starts_with(b"\x89PNG"))
}
/// The app sends the icon by itself.
pub fn ask_icon(_b: &Browser, _url: &str) {}
fn url_of(page: Page) -> String {
    URLS.with_borrow(|u| u.get(&page).cloned().unwrap_or_default())
}
pub fn load(page: Page, url: &str) {
    URLS.with_borrow_mut(|u| u.insert(page, url.into()));
    order(json!({ "do": "load", "page": page, "url": url, "own": bridge::name_of(url) }));
    // The page of an address of Lys is never loaded from anywhere, so nothing else tells.
    if url.starts_with(bridge::ORIGIN) {
        post(Event::Address(page, url.into()));
    }
}
/// The page of a tab.
pub fn create_page(tab: u64, url: &str, private: bool, space: Option<&store::Space>) -> Option<BrowserView> {
    let page = i32::try_from(tab).unwrap_or(SIDE);
    URLS.with_borrow_mut(|u| u.insert(page, url.into()));
    order(json!({
        "do": "create", "page": page, "url": url, "own": bridge::name_of(url), "private": private,
        "profile": app::site::profile_of(space),
    }));
    post(Event::Created(tab, Browser(page)));
    Some(BrowserView(page))
}
/// The scripts of the blocker are made again for the next pages.
pub fn forget_scripts(b: &Browser) {
    order(json!({ "do": "forget_scripts", "page": b.0 }));
}
/// Android chooses where the files go.
pub fn downloads_folder() -> std::path::PathBuf {
    crate::desktop::downloads_folder()
}
pub fn pick_folder(_b: &Browser, _now: &str) {}
/// Web views do not keep a history of their own.
pub fn forget_history() {}
pub fn clear_sites(_b: &Browser, since: u64, origins: &BTreeSet<String>) {
    order(json!({ "do": "clear_sites", "all": since == 0, "origins": origins }));
}
pub fn clear_cache() {
    order(json!({ "do": "clear_cache" }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guesses_what_requests_are_for() {
        assert_eq!(kinds("https://a.fr/x.js?v=1.css", "*/*"), ["script"]);
        assert_eq!(kinds("https://a.fr/x", "image/avif,image/webp,*/*"), ["image"]);
        assert_eq!(kinds("https://a.fr/", "text/html,application/xhtml+xml"), ["subdocument"]);
        assert_eq!(kinds("https://a.fr/api", "application/json"), ["xmlhttprequest"]);
        assert_eq!(kinds("https://a.fr/collect", "*/*"), ["script", "xmlhttprequest"]);
    }
    #[test]
    fn blocks_requests() {
        let rules = "||ads.example^\n||p.example^$image,redirect=1x1.gif\n||s.example^$script".to_string();
        blocker().follow(&store::Settings { own_rules: rules, ..Default::default() });
        let ask = |url| check(url, "https://a.fr/", "*/*");
        assert_eq!(ask("https://ads.example/x").as_deref(), Some(""));
        assert_eq!(ask("https://s.example/track").as_deref(), Some(""));
        assert!(ask("https://p.example/a.gif").unwrap().starts_with("image/gif;R0lGOD"));
        assert_eq!(ask("https://a.fr/x"), None);
        blocker().follow(&Default::default());
    }
}
