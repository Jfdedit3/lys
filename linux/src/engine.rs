//! Everything that talks to Chromium about the pages. What happens in it becomes an `Event`, which `App` gets later:
//! CEF calls back in the middle of its own functions, sometimes while `App` is running them.
use crate::{
    app,
    blocker::{Blocker, Verdict},
    links, store,
};
use cef::{rc::*, wrapper::stream_resource_handler::StreamResourceHandler, *};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    ffi::{CString, c_char},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Pages are told apart by the number that the engine gives to their browser.
pub type Page = i32;

#[derive(Clone)]
pub enum Event {
    /// The engine is ready to open windows.
    Ready,
    /// The browser of a tab exists.
    Created(u64, Browser),
    /// A page opened another one, which already has its browser and its place in the window.
    Popup(BrowserView, Browser, bool),
    /// The page can be taken out of the window.
    Closed(Page),
    /// Its browser does not exist anymore.
    Gone(Page),
    Address(Page, String),
    Title(Page, String),
    Icon(Page, String),
    IconReceived(Page, Image),
    Loading(Page, bool, bool, bool),
    FullScreen(Page, bool),
    Blocked(Page),
    Open(String, bool),
    /// Name, percentage when it is known, and whether it is over.
    Download(String, Option<i32>, bool),
    Command(app::Command),
    AddressTyped,
    AddressLeft,
    CloseAsked,
    /// The engine has put its own colors back.
    Colors,
    WindowGone,
    Save,
}

/// Filters requests on the thread of the network, and prepares pages on the one of the interface.
static BLOCKER: LazyLock<Mutex<Blocker>> = LazyLock::new(Mutex::default);
static ASK_NOT_TO_SELL: AtomicBool = AtomicBool::new(false);
static CLEAN_LINKS: AtomicBool = AtomicBool::new(false);
pub fn blocker() -> MutexGuard<'static, Blocker> {
    BLOCKER.lock().unwrap_or_else(|e| e.into_inner())
}

wrap_task! {
    struct EventTask { event: Event }
    impl Task {
        fn execute(&self) {
            app::handle(self.event.clone());
        }
    }
}
/// Can be called from any thread, even in the middle of something else.
pub fn post(event: Event) {
    post_task(ThreadId::UI, Some(&mut EventTask::new(event)));
}
pub fn post_later(event: Event, delay: Duration) {
    post_delayed_task(ThreadId::UI, Some(&mut EventTask::new(event)), delay.as_millis() as i64);
}
pub fn text(s: Option<&CefString>) -> String {
    s.map(ToString::to_string).unwrap_or_default()
}
fn owned(s: CefStringUserfree) -> String {
    CefString::from(&s).to_string()
}
fn page(b: Option<&mut Browser>) -> Page {
    b.map_or(0, |b| b.identifier())
}

pub fn follow(s: &store::Settings) {
    ASK_NOT_TO_SELL.store(s.gpc, Ordering::Relaxed);
    CLEAN_LINKS.store(s.clean_links, Ordering::Relaxed);
    blocker().follow(s);
    if s.blocker {
        crate::blocker::prepare(s, |rules| {
            blocker().load(&rules);
        });
    }
}

/// Name that the filter lists give to a kind of request.
fn resource_type(t: ResourceType) -> &'static str {
    match t {
        ResourceType::SUB_FRAME => "subdocument",
        ResourceType::STYLESHEET => "stylesheet",
        ResourceType::SCRIPT | ResourceType::WORKER | ResourceType::SHARED_WORKER | ResourceType::SERVICE_WORKER => {
            "script"
        }
        ResourceType::IMAGE | ResourceType::FAVICON => "image",
        ResourceType::FONT_RESOURCE => "font",
        ResourceType::OBJECT => "object",
        ResourceType::MEDIA => "media",
        ResourceType::XHR => "xmlhttprequest",
        ResourceType::PING | ResourceType::CSP_REPORT => "ping",
        _ => "other",
    }
}

/// Type and content of an empty file that takes the place of what was blocked.
type Replacement = Arc<Mutex<Option<(String, Vec<u8>)>>>;
wrap_resource_request_handler! {
    // One for each request, on the thread of the network.
    struct Requests { replacement: Replacement }
    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(r) = request else { return ReturnValue::CONTINUE };
            let url = owned(r.url());
            if url.starts_with("http") && ASK_NOT_TO_SELL.load(Ordering::Relaxed) {
                r.set_header_by_name(Some(&"Sec-GPC".into()), Some(&"1".into()), 1);
            }
            let Some(b) = browser else { return ReturnValue::CONTINUE };
            let kind = r.resource_type();
            if kind == ResourceType::MAIN_FRAME {
                return ReturnValue::CONTINUE;
            }
            let site = b.main_frame().map(|f| owned(f.url())).unwrap_or_default();
            let verdict = blocker().check(&url, &site, resource_type(kind));
            let answer = match verdict {
                Verdict::Allowed => return ReturnValue::CONTINUE,
                Verdict::Blocked => ReturnValue::CANCEL,
                Verdict::Replaced(kind, content) => {
                    *self.replacement.lock().unwrap_or_else(|e| e.into_inner()) = Some((kind, content));
                    ReturnValue::CONTINUE
                }
            };
            post(Event::Blocked(b.identifier()));
            answer
        }
        fn resource_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let (kind, mut content) = self.replacement.lock().unwrap_or_else(|e| e.into_inner()).take()?;
            // The engine copies the bytes. It refuses a stream without any.
            let stream = (!content.is_empty())
                .then(|| stream_reader_create_for_data(content.as_mut_ptr(), content.len()))
                .flatten();
            let mut headers = CefStringMultimap::new();
            headers.append("Access-Control-Allow-Origin", "*");
            Some(StreamResourceHandler::new(200, "OK".into(), kind, Some(headers), stream))
        }
    }
}

thread_local! {
    /// Scripts of the blocker that each page already has.
    static SCRIPTS: RefCell<HashMap<Page, HashSet<u32>>> = RefCell::default();
    /// The last address that was cleaned in each page. A site that adds its trackers again gets its way.
    static CLEANED: RefCell<HashMap<Page, (String, Instant)>> = RefCell::default();
    /// Browsers that exist, those of the developer tools included.
    static LIVE: Cell<u32> = const { Cell::new(0) };
    /// Holds the pages of the window.
    static PAGES: RefCell<Option<Panel>> = const { RefCell::new(None) };
    /// The next page that opens stays behind.
    static BEHIND: Cell<bool> = const { Cell::new(false) };
}
/// Adds what the lists have for a site, before the page starts. The script checks the site by itself.
fn prepare_page(b: &Browser, url: &str) {
    let Some(look) = blocker().look(url) else { return };
    if !SCRIPTS.with_borrow_mut(|s| s.entry(b.identifier()).or_default().insert(look.number)) {
        return;
    }
    let Some(host) = b.host() else { return };
    let ask = |method: &str, source: Option<&str>| {
        let mut values = dictionary_value_create();
        if let (Some(v), Some(s)) = (&values, source) {
            v.set_string(Some(&"source".into()), Some(&s.into()));
        }
        host.execute_dev_tools_method(0, Some(&method.into()), values.as_mut());
    };
    // Without it, the script is forgotten when the page changes process.
    ask("Page.enable", None);
    ask("Page.addScriptToEvaluateOnNewDocument", Some(&look.script));
}

wrap_request_handler! {
    struct Navigation {}
    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: i32,
            _is_redirect: i32,
        ) -> i32 {
            let (Some(b), Some(f), Some(r)) = (browser, frame, request) else { return 0 };
            let url = owned(r.url());
            if f.is_main() != 0
                && CLEAN_LINKS.load(Ordering::Relaxed)
                && owned(r.method()) == "GET"
                && let Some(clean) = links::without_trackers(&url)
            {
                let again = CLEANED.with_borrow_mut(|c| {
                    let last = c.insert(b.identifier(), (clean.clone(), Instant::now()));
                    last.is_some_and(|l| l.0 == clean && l.1.elapsed() < Duration::from_secs(20))
                });
                if !again {
                    f.load_url(Some(&clean.as_str().into()));
                    return 1;
                }
            }
            prepare_page(b, &url);
            0
        }
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            // Middle click, and Ctrl with a click.
            post(Event::Open(text(target_url), target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB));
            1
        }
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: i32,
            _is_download: i32,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut i32>,
        ) -> Option<ResourceRequestHandler> {
            Some(Requests::new(Replacement::default()))
        }
    }
}

wrap_life_span_handler! {
    struct Life {}
    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: i32,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            BEHIND.set(target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB);
            // Nothing opens without a click.
            (user_gesture == 0) as i32
        }
        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            LIVE.set(LIVE.get() + 1);
        }
        /// The page agrees to close. The engine would close the whole window, so the view is taken out instead.
        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            post(Event::Closed(page(browser)));
            1
        }
        fn on_before_close(&self, browser: Option<&mut Browser>) {
            LIVE.set(LIVE.get() - 1);
            let id = page(browser);
            SCRIPTS.with_borrow_mut(|s| s.remove(&id));
            CLEANED.with_borrow_mut(|c| c.remove(&id));
            post(Event::Gone(id));
        }
    }
}

/// Copies the first text of a list that belongs to the engine. Its iterator only works on lists of our own.
fn first(v: &mut CefStringList) -> Option<String> {
    let v: *mut sys::_cef_string_list_t = v.into();
    let mut found: sys::_cef_string_utf16_t = unsafe { std::mem::zeroed() };
    let is_there = !v.is_null() && unsafe { sys::cef_string_list_value(v, 0, &mut found) } != 0;
    let text = is_there.then(|| CefString::from(std::ptr::from_ref(&found)).to_string());
    unsafe { sys::cef_string_utf16_clear(&mut found) };
    text
}

wrap_download_image_callback! {
    struct IconReceived { page: Page }
    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _url: Option<&CefString>, _status: i32, image: Option<&mut Image>) {
            if let Some(i) = image.filter(|i| i.is_empty() == 0) {
                post(Event::IconReceived(self.page, i.clone()));
            }
        }
    }
}
/// Size of the icons of the sites, in the units of the interface.
pub const ICON: u32 = 16;
pub fn ask_icon(b: &Browser, url: &str) {
    if let Some(h) = b.host() {
        h.download_image(Some(&url.into()), 1, ICON, 0, Some(&mut IconReceived::new(b.identifier())));
    }
}

wrap_display_handler! {
    struct Display {}
    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                post(Event::Address(page(browser), text(url)));
            }
        }
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            post(Event::Title(page(browser), text(title)));
        }
        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            if let Some(url) = icon_urls.and_then(first) {
                post(Event::Icon(page(browser), url));
            }
        }
        fn on_fullscreen_mode_change(&self, browser: Option<&mut Browser>, fullscreen: i32) {
            post(Event::FullScreen(page(browser), fullscreen != 0));
        }
    }
}

wrap_load_handler! {
    struct Loads {}
    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: i32,
            can_go_back: i32,
            can_go_forward: i32,
        ) {
            post(Event::Loading(page(browser), is_loading != 0, can_go_back != 0, can_go_forward != 0));
        }
    }
}

wrap_download_handler! {
    struct Downloads {}
    impl DownloadHandler {
        fn can_download(&self, _b: Option<&mut Browser>, _url: Option<&CefString>, _method: Option<&CefString>) -> i32 {
            1
        }
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let folder = crate::desktop::downloads_folder();
            let _ = std::fs::create_dir_all(&folder);
            if let Some(c) = callback {
                let path = file_for(&folder, &text(suggested_name));
                c.cont(Some(&path.to_string_lossy().as_ref().into()), 0);
            }
            1
        }
        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(d) = item else { return };
            let path = owned(d.full_path());
            let Some(name) = path.rsplit('/').next().filter(|n| !n.is_empty()) else { return };
            let percent = Some(d.percent_complete()).filter(|p| *p >= 0);
            post(Event::Download(name.into(), percent, d.is_in_progress() == 0));
        }
    }
}
/// The name comes from a site, which must not choose the folder or hide the file.
fn file_for(folder: &std::path::Path, suggested: &str) -> std::path::PathBuf {
    let name = store::file_name(suggested, 150);
    let name = if name.is_empty() { "download".into() } else { name };
    let free = folder.join(&name);
    if !free.exists() {
        return free;
    }
    match name.rsplit_once('.').filter(|(start, _)| !start.is_empty()) {
        Some((start, kind)) => store::free_file(folder, start, kind),
        None => (2..).map(|n| folder.join(format!("{name} ({n})"))).find(|p| !p.exists()).unwrap_or(free),
    }
}

wrap_focus_handler! {
    struct Focus {}
    impl FocusHandler {
        fn on_set_focus(&self, _browser: Option<&mut Browser>, source: FocusSource) -> i32 {
            // A page that loads does not take the keyboard from the address. `App` gives it when it is time.
            (source == FocusSource::NAVIGATION) as i32
        }
    }
}

wrap_client! {
    struct Handlers {
        requests: RequestHandler,
        life: LifeSpanHandler,
        display: DisplayHandler,
        loads: LoadHandler,
        downloads: DownloadHandler,
        focus: FocusHandler,
    }
    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(self.requests.clone())
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(self.life.clone())
        }
        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(self.focus.clone())
        }
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(self.display.clone())
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(self.loads.clone())
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(self.downloads.clone())
        }
    }
}

wrap_browser_view_delegate! {
    // `tab` is zero for the pages that others open.
    struct PageView { tab: u64 }
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        fn on_browser_created(&self, _view: Option<&mut BrowserView>, browser: Option<&mut Browser>) {
            if let Some(b) = browser.filter(|_| self.tab != 0) {
                post(Event::Created(self.tab, b.clone()));
            }
        }
        fn delegate_for_popup_browser_view(
            &self,
            _view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            _is_devtools: i32,
        ) -> Option<BrowserViewDelegate> {
            Some(PageView::new(0))
        }
        fn on_popup_browser_view_created(
            &self,
            _view: Option<&mut BrowserView>,
            popup: Option<&mut BrowserView>,
            is_devtools: i32,
        ) -> i32 {
            let Some(p) = popup.filter(|_| is_devtools == 0) else { return 0 };
            let Some(b) = p.browser() else { return 0 };
            // The engine needs it in a window as soon as this ends, which is too early for an event.
            let Some(pages) = PAGES.with_borrow(Clone::clone) else { return 0 };
            p.set_visible(0);
            pages.add_child_view(Some(&mut View::from(&*p)));
            post(Event::Popup(p.clone(), b, BEHIND.take()));
            1
        }
        // A window can only hold one page of the Chrome style.
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

/// Whether the engine can stop.
pub fn is_idle() -> bool {
    LIVE.get() == 0
}
/// Where the pages opened by others go, until the window closes.
pub fn put_pages_in(panel: Option<Panel>) {
    PAGES.set(panel);
}
/// Behind the pages that do not choose a color.
pub const PAPER: u32 = 0xffff_ffff;
/// The page of a tab. Its browser comes later, with `Event::Created`.
pub fn create_page(tab: u64, url: &str) -> Option<BrowserView> {
    thread_local!(static CLIENT: Client = Handlers::new(
        Navigation::new(),
        Life::new(),
        Display::new(),
        Loads::new(),
        Downloads::new(),
        Focus::new(),
    ));
    let settings = BrowserSettings { background_color: PAPER, ..Default::default() };
    let mut client = CLIENT.with(Clone::clone);
    let mut delegate = PageView::new(tab);
    browser_view_create(Some(&mut client), Some(&url.into()), Some(&settings), None, None, Some(&mut delegate))
}

wrap_browser_process_handler! {
    struct Process {}
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            post(Event::Ready);
        }
        /// Lys was started again with this profile.
        fn on_already_running_app_relaunch(&self, line: Option<&mut CommandLine>, _folder: Option<&CefString>) -> i32 {
            let asked = line.map(|l| owned(l.switch_value(Some(&OPEN.into())))).unwrap_or_default();
            let urls: Vec<String> = asked.split_whitespace().map(String::from).collect();
            if urls.is_empty() {
                post(Event::Command(app::Command::NewTab));
            }
            urls.into_iter().for_each(|u| post(Event::Open(u, false)));
            1
        }
    }
}
wrap_app! {
    struct Engine {}
    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Process::new())
        }
    }
}

/// Address of a link or of a file given to the program, whose folder is not a page.
pub fn address_of(argument: &str) -> Option<String> {
    let path = std::path::Path::new(argument);
    if path.is_file() {
        let path = path.canonicalize().ok()?;
        return Some(format!("file://{}", store::encode(path.to_str()?).replace("%2F", "/")));
    }
    store::parse_address(argument).filter(|_| !path.is_absolute())
}
/// Addresses on the command line.
pub fn asked_addresses() -> Vec<String> {
    let mut v = vec![];
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        if x == "--profile" {
            a.next();
        } else if !x.starts_with('-') {
            v.extend(address_of(&x));
        }
    }
    v
}

/// Carries the addresses to the copy of Lys that is already running.
const OPEN: &str = "lys-open";
/// What the engine gets of the command line. It would open the addresses in windows of its own, without the blocker.
fn engine_arguments() -> Vec<CString> {
    let mut v = vec![std::env::args().next().unwrap_or_default()];
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        if x == "--profile" {
            a.next();
        } else if x.starts_with("--") && x.len() > 2 {
            v.push(x);
        }
    }
    let asked = asked_addresses();
    if !asked.is_empty() {
        // An address holds no space.
        v.push(format!("--{OPEN}={}", asked.join(" ")));
    }
    v.into_iter().filter_map(|x| CString::new(x).ok()).collect()
}

/// Runs until the last window is closed. Gives the code that the program ends with.
pub fn run() -> i32 {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    // The processes of the engine need all that it gave them.
    let is_ours = !std::env::args().any(|a| a.starts_with("--type="));
    let lines =
        if is_ours { engine_arguments() } else { std::env::args().filter_map(|x| CString::new(x).ok()).collect() };
    let mut pointers: Vec<*mut c_char> = lines.iter().map(|x| x.as_ptr().cast_mut()).collect();
    pointers.push(std::ptr::null_mut());
    let args = MainArgs { argc: lines.len() as i32, argv: pointers.as_mut_ptr() };
    let mut engine = Engine::new();
    // The engine starts this program again for each of its processes.
    let code = execute_process(Some(&args), Some(&mut engine), std::ptr::null_mut());
    if code >= 0 {
        return code;
    }
    let folder = store::profile_dir();
    let absolute = std::path::absolute(folder).unwrap_or(folder.clone());
    let path = |p: &std::path::Path| CefString::from(p.to_string_lossy().as_ref());
    app::load();
    let settings = Settings {
        root_cache_path: path(&absolute.join("engine")),
        cache_path: path(&absolute.join("engine/Default")),
        persist_session_cookies: 1,
        accept_language_list: accepted_languages().as_str().into(),
        log_severity: LogSeverity::ERROR,
        ..Default::default()
    };
    if initialize(Some(&args), Some(&settings), Some(&mut engine), std::ptr::null_mut()) == 0 {
        // Another copy of Lys has this profile open, and got the addresses.
        let is_told = get_exit_code() == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32;
        return if is_told { 0 } else { get_exit_code().max(1) };
    }
    run_message_loop();
    app::forget();
    shutdown();
    0
}
/// `fr-FR` also accepts any French, then English.
fn accepted_languages() -> String {
    let l = crate::desktop::system_locale();
    let short = l.split('-').next().unwrap_or("en");
    let mut v = vec![l.as_str()];
    v.extend([short, "en-US", "en"].iter().filter(|x| **x != l));
    v.dedup();
    v.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sites_do_not_choose_the_folder() {
        let folder = std::env::temp_dir().join(format!("lys-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["../../.bashrc", "/etc/passwd", "..", ".hidden", ""] {
            let file = file_for(&folder, name);
            assert_eq!(file.parent(), Some(folder.as_path()), "{name}");
            assert!(!file.file_name().unwrap().to_string_lossy().starts_with('.'), "{name}");
        }
        std::fs::write(folder.join("a.pdf"), "").unwrap();
        std::fs::write(folder.join("a"), "").unwrap();
        assert_eq!(file_for(&folder, "a.pdf"), folder.join("a (2).pdf"));
        assert_eq!(file_for(&folder, "a"), folder.join("a (2)"));
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn reads_arguments() {
        assert_eq!(address_of("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(address_of("/tmp"), None);
        assert!(address_of("Cargo.toml").unwrap().ends_with("/linux/Cargo.toml"));
    }
}
