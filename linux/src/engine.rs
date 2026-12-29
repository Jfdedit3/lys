//! Everything that talks to Chromium about the pages. What happens in it becomes an `Event`, which `App` gets later:
//! CEF calls back in the middle of its own functions, sometimes while `App` is running them.
use crate::i18n::t;
use crate::{
    app::{self, Command},
    blocker::{Blocker, Verdict},
    bridge, links,
    store::{self, DownloadState},
};
use cef::{rc::*, wrapper::stream_resource_handler::StreamResourceHandler, *};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap, HashSet},
    ffi::{CString, c_char},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// The parts of the engine that `App` holds.
pub mod kit {
    pub use cef::{rc::*, *};
}
pub const NAME: &str = "Chromium";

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
    /// Its state, with what stops it and puts it on hold.
    Download(Progress, Option<DownloadItemCallback>),
    Command(app::Command),
    /// A page of Lys has to be written.
    Wanted(String, bridge::Asked),
    /// A page of Lys, by its name, sent this.
    Said(Page, String, String),
    /// The sidebar shows what has changed.
    Side,
    /// The same for the lists of downloads.
    Lists,
    AddressTyped,
    AddressLeft,
    FindTyped,
    FindLeft,
    Found(i32, i32),
    /// A page asks for something, by the names of their texts.
    Asks(Page, String, Vec<&'static str>, Answer),
    /// The user chose what a menu of a page offers.
    Menu(app::Command, String),
    /// The user chose a folder for the downloads.
    Folder(String),
    Crashed(Page),
    CloseAsked,
    /// The engine has put its own colors back.
    Colors,
    WindowGone,
    Save,
}

/// What answers a page.
#[derive(Clone)]
pub enum Answer {
    Prompt(PermissionPromptCallback),
    Media(MediaAccessCallback, u32),
}
impl Answer {
    pub fn give(self, yes: bool) {
        match self {
            Answer::Prompt(c) => {
                c.cont(if yes { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY })
            }
            Answer::Media(c, asked) if yes => c.cont(asked),
            Answer::Media(c, _) => c.cancel(),
        }
    }
}
/// A download, as the engine sees it. Its number is only good until Lys closes.
#[derive(Clone)]
pub struct Progress {
    pub number: u32,
    pub url: String,
    pub path: String,
    pub state: DownloadState,
    pub received: i64,
    pub total: i64,
}

/// Filters requests on the thread of the network, and prepares pages on the one of the interface.
static BLOCKER: LazyLock<Mutex<Blocker>> = LazyLock::new(Mutex::default);
static ASK_NOT_TO_SELL: AtomicBool = AtomicBool::new(false);
static CLEAN_LINKS: AtomicBool = AtomicBool::new(false);
static ASK_DOWNLOAD: AtomicBool = AtomicBool::new(false);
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
pub fn owned(s: CefStringUserfree) -> String {
    CefString::from(&s).to_string()
}
fn page(b: Option<&mut Browser>) -> Page {
    b.map_or(0, |b| b.identifier())
}

pub fn follow(s: &store::Settings) {
    ASK_NOT_TO_SELL.store(s.gpc, Ordering::Relaxed);
    CLEAN_LINKS.store(s.clean_links, Ordering::Relaxed);
    ASK_DOWNLOAD.store(s.ask_download, Ordering::Relaxed);
    DOWNLOADS.set(s.download_folder.clone());
    blocker().follow(s);
}
/// Reads the lists of the blocker again, on another thread.
pub fn prepare_lists(s: &store::Settings) {
    if s.blocker {
        crate::blocker::prepare(s, |rules| {
            blocker().load(&rules);
        });
    }
}
/// Such as `158.0.8127.108`.
pub fn version() -> &'static str {
    let all = std::str::from_utf8(sys::CEF_VERSION).unwrap_or_default().trim_end_matches('\0');
    all.rsplit_once("chromium-").map_or(all, |x| x.1)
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
    /// Folder that the user chose, or nothing.
    static DOWNLOADS: RefCell<String> = const { RefCell::new(String::new()) };
    /// Page of Lys that a browser is about to open.
    static ALLOWED: RefCell<HashMap<Page, String>> = RefCell::default();
    /// The same for the browsers that do not exist yet.
    static EXPECTED: RefCell<Vec<String>> = RefCell::default();
    /// The next page that opens stays behind.
    static BEHIND: Cell<bool> = const { Cell::new(false) };
}
/// Lets a browser open a page of Lys, once.
pub fn allow_page(page: Page, url: &str) {
    ALLOWED.with_borrow_mut(|a| a.insert(page, url.into()));
}
/// Whether a site is behind this, which has nothing to do with the pages of Lys.
fn is_forbidden(b: &Browser, f: &Frame, r: &Request, url: &str, is_redirect: bool) -> bool {
    let allowed = ALLOWED.with_borrow_mut(|a| a.remove(&b.identifier())).is_some_and(|u| u == url);
    if !url.starts_with(bridge::ORIGIN) {
        return false;
    }
    let now = owned(f.url());
    let again =
        r.transition_type().get_raw() & sys::cef_transition_type_t::TT_FORWARD_BACK_FLAG as u32 != 0 || now == url;
    // A page that another one opened also starts empty.
    let first = || {
        EXPECTED.with_borrow_mut(|e| {
            let at = e.iter().position(|u| u == url)?;
            Some(e.remove(at))
        })
    };
    let known = allowed || again || now.starts_with(bridge::ORIGIN) || now.is_empty() && first().is_some();
    f.is_main() == 0 || is_redirect || !known
}
/// Takes back the scripts of the blocker, which follow settings that have changed.
pub fn forget_scripts(b: &Browser) {
    if SCRIPTS.with_borrow_mut(|s| s.remove(&b.identifier())).is_some()
        && let Some(h) = b.host()
    {
        h.execute_dev_tools_method(0, Some(&"Page.disable".into()), None);
    }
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
            is_redirect: i32,
        ) -> i32 {
            let (Some(b), Some(f), Some(r)) = (browser, frame, request) else { return 0 };
            let url = owned(r.url());
            if is_forbidden(b, f, r, &url, is_redirect != 0) {
                return 1;
            }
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
            if store::is_web(&url) {
                prepare_page(b, &url);
            }
            0
        }
        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
        ) -> i32 {
            // Middle click, and Ctrl with a click.
            let url = text(target_url);
            let by_lys = frame.is_some_and(|f| owned(f.url()).starts_with(bridge::ORIGIN));
            if by_lys || !url.starts_with(bridge::ORIGIN) {
                post(Event::Open(url, target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB));
            }
            1
        }
        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: i32,
            _error_string: Option<&CefString>,
        ) {
            post(Event::Crashed(page(browser)));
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
            target_url: Option<&CefString>,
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
            (user_gesture == 0 || text(target_url).starts_with(bridge::ORIGIN)) as i32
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
            ALLOWED.with_borrow_mut(|a| a.remove(&id));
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
pub fn png(image: &Image) -> Option<Vec<u8>> {
    let mut size = (0, 0);
    let png = image.as_png(1.0, 1, Some(&mut size.0), Some(&mut size.1))?;
    let mut bytes = vec![0; png.size()];
    (png.data(Some(&mut bytes), 0) != 0).then_some(bytes)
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
            let folder = downloads_folder();
            let _ = std::fs::create_dir_all(&folder);
            if let Some(c) = callback {
                let path = file_for(&folder, &text(suggested_name));
                c.cont(Some(&path.to_string_lossy().as_ref().into()), ASK_DOWNLOAD.load(Ordering::Relaxed) as i32);
            }
            1
        }
        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(d) = item else { return };
            let path = owned(d.full_path());
            // The user has not chosen a place yet.
            if path.is_empty() {
                return;
            }
            let state = if d.is_complete() != 0 {
                DownloadState::Done
            } else if d.is_canceled() != 0 || d.is_interrupted() != 0 {
                DownloadState::Stopped
            } else if d.is_paused() != 0 {
                DownloadState::Paused
            } else {
                DownloadState::Running
            };
            let url = owned(d.original_url());
            let (received, total) = (d.received_bytes(), d.total_bytes());
            let url = if store::is_web(&url) { url } else { String::new() };
            post(Event::Download(Progress { number: d.id(), url, path, state, received, total }, callback.cloned()));
        }
    }
}
/// Where the files go.
pub fn downloads_folder() -> std::path::PathBuf {
    let chosen = DOWNLOADS.with_borrow(|d| std::path::PathBuf::from(d));
    if chosen.is_dir() { chosen } else { crate::desktop::downloads_folder() }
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

wrap_find_handler! {
    struct Finds {}
    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: i32,
            count: i32,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: i32,
            _final_update: i32,
        ) {
            post(Event::Found(active_match_ordinal, count));
        }
    }
}

/// What a page can ask for, with the names of their texts. The engine refuses the others by itself.
const ASKED: [(PermissionRequestTypes, &str); 9] = [
    (PermissionRequestTypes::CAMERA_STREAM, "camera"),
    (PermissionRequestTypes::MIC_STREAM, "microphone"),
    (PermissionRequestTypes::GEOLOCATION, "location"),
    (PermissionRequestTypes::NOTIFICATIONS, "notifications"),
    (PermissionRequestTypes::CLIPBOARD, "clipboard"),
    (PermissionRequestTypes::MULTIPLE_DOWNLOADS, "many_downloads"),
    (PermissionRequestTypes::FILE_SYSTEM_ACCESS, "edit_files"),
    (PermissionRequestTypes::MIDI_SYSEX, "midi"),
    (PermissionRequestTypes::WINDOW_MANAGEMENT, "screens"),
];
/// Names of what is asked, or nothing when a part of it is unknown.
fn asked_names(bits: u32, known: &[(u32, &'static str)]) -> Option<Vec<&'static str>> {
    let all = known.iter().fold(0, |all, k| all | k.0);
    let names: Vec<_> = known.iter().filter(|k| bits & k.0 != 0).map(|k| k.1).collect();
    (bits & !all == 0 && !names.is_empty()).then_some(names)
}
wrap_permission_handler! {
    struct Permissions {}
    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> i32 {
            let known = [
                (MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE.get_raw(), "camera"),
                (MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE.get_raw(), "microphone"),
            ];
            let (Some(names), Some(c)) = (asked_names(requested_permissions, &known), callback) else { return 0 };
            let answer = Answer::Media(c.clone(), requested_permissions);
            post(Event::Asks(page(browser), text(requesting_origin), names, answer));
            1
        }
        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> i32 {
            let known = ASKED.map(|(kind, name)| (kind.get_raw(), name));
            let (Some(names), Some(c)) = (asked_names(requested_permissions, &known), callback) else { return 0 };
            post(Event::Asks(page(browser), text(requesting_origin), names, Answer::Prompt(c.clone())));
            1
        }
    }
}

/// Entries that the engine does not have, by their place after the first number left to the application.
const MENU: [Command; 6] =
    [Command::OpenLink, Command::CopyText, Command::OpenPicture, Command::SavePicture, Command::Search, Command::Tools];
wrap_context_menu_handler! {
    struct Menus {}
    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            use sys::cef_menu_id_t as id;
            let (Some(p), Some(m)) = (params, model) else { return };
            let editable = p.is_editable() != 0;
            if owned(p.page_url()).starts_with(bridge::ORIGIN) {
                if !editable {
                    m.clear();
                }
                return;
            }
            // That of the engine also has the words of the spell checker.
            if !editable {
                m.clear();
                let own = |c: Command, name: &str| {
                    if let Some(i) = MENU.iter().position(|x| *x == c) {
                        m.add_item(id::MENU_ID_USER_FIRST as i32 + i as i32, Some(&t(name).as_str().into()));
                    }
                };
                let usual = |i: id, name: &str| m.add_item(i as i32, Some(&t(name).as_str().into()));
                let selected = owned(p.selection_text());
                let (link, picture) = (owned(p.link_url()), p.media_type() == ContextMenuMediaType::IMAGE);
                if store::is_web(&link) {
                    own(Command::OpenLink, "open_in_new_tab");
                    own(Command::CopyText, "copy_link");
                    m.add_separator();
                }
                if picture && store::is_web(&owned(p.source_url())) {
                    own(Command::OpenPicture, "open_in_new_tab");
                    own(Command::SavePicture, "save_picture");
                    m.add_separator();
                }
                if !selected.trim().is_empty() {
                    usual(id::MENU_ID_COPY, "copy");
                    let words: String = selected.trim().chars().take(30).collect();
                    let label = t("search_for").replace("{0}", &words);
                    m.add_item(id::MENU_ID_USER_FIRST as i32 + 4, Some(&label.as_str().into()));
                    m.add_separator();
                }
                if link.is_empty() && !picture && selected.trim().is_empty() {
                    usual(id::MENU_ID_BACK, "back");
                    usual(id::MENU_ID_FORWARD, "go_forward");
                    usual(id::MENU_ID_RELOAD, "reload");
                    m.add_separator();
                    usual(id::MENU_ID_SELECT_ALL, "select_all");
                    usual(id::MENU_ID_PRINT, "print");
                    m.add_separator();
                }
                own(Command::Tools, "devtools");
                if let Some(b) = frame.and_then(|f| f.browser()) {
                    m.set_enabled(id::MENU_ID_BACK as i32, b.can_go_back());
                    m.set_enabled(id::MENU_ID_FORWARD as i32, b.can_go_forward());
                }
            }
        }
        fn on_context_menu_command(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: i32,
            _event_flags: EventFlags,
        ) -> i32 {
            let first = sys::cef_menu_id_t::MENU_ID_USER_FIRST as i32;
            let command = usize::try_from(command_id - first).ok().and_then(|i| MENU.get(i));
            let (Some(p), Some(c)) = (params, command) else { return 0 };
            let about = match c {
                Command::OpenLink | Command::CopyText => owned(p.link_url()),
                Command::OpenPicture | Command::SavePicture => owned(p.source_url()),
                _ => owned(p.selection_text()),
            };
            post(Event::Menu(*c, about));
            1
        }
    }
}

wrap_run_file_dialog_callback! {
    struct FolderChosen {}
    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            if let Some(path) = file_paths.and_then(first) {
                post(Event::Folder(path));
            }
        }
    }
}
pub fn pick_folder(b: &Browser, now: &str) {
    if let Some(h) = b.host() {
        let mode = FileDialogMode::OPEN_FOLDER;
        h.run_file_dialog(mode, None, Some(&now.into()), None, Some(&mut FolderChosen::new()));
    }
}

/// The engine counts microseconds from 1601.
const EPOCH: i64 = 11_644_473_600_000_000;
wrap_cookie_visitor! {
    struct Forget { since: i64 }
    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: i32, _total: i32, delete_cookie: Option<&mut i32>) -> i32 {
            if let (Some(c), Some(d)) = (cookie, delete_cookie) {
                *d = (c.creation.val >= self.since) as i32;
            }
            1
        }
    }
}
/// Deletes the cookies made after a time, in seconds, and all that some sites have stored.
pub fn clear_sites(b: &Browser, since: u64, origins: &BTreeSet<String>) {
    if let Some(m) = cookie_manager_get_global_manager(None) {
        let since = if since == 0 { 0 } else { since as i64 * 1_000_000 + EPOCH };
        m.visit_all_cookies(Some(&mut Forget::new(since)));
    }
    let Some(h) = b.host() else { return };
    for o in origins {
        let Some(mut v) = dictionary_value_create() else { return };
        v.set_string(Some(&"origin".into()), Some(&o.as_str().into()));
        let kinds = "local_storage,indexeddb,service_workers,cache_storage,file_systems";
        v.set_string(Some(&"storageTypes".into()), Some(&kinds.into()));
        h.execute_dev_tools_method(0, Some(&"Storage.clearDataForOrigin".into()), Some(&mut v));
    }
}
pub fn clear_cache() {
    if let Some(c) = request_context_get_global_context() {
        c.clear_http_cache(None);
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
        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> i32 {
            bridge::receive(page(browser), frame, message) as i32
        }
        fn find_handler(&self) -> Option<FindHandler> {
            Some(Finds::new())
        }
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(Permissions::new())
        }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(Menus::new())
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
pub fn create_page(tab: u64, url: &str, _private: bool, _space: Option<&store::Space>) -> Option<BrowserView> {
    thread_local!(static CLIENT: Client = Handlers::new(
        Navigation::new(),
        Life::new(),
        Display::new(),
        Loads::new(),
        Downloads::new(),
        Focus::new(),
    ));
    if url.starts_with(bridge::ORIGIN) {
        EXPECTED.with_borrow_mut(|e| e.push(url.into()));
    }
    let settings = BrowserSettings { background_color: PAPER, ..Default::default() };
    let mut client = CLIENT.with(Clone::clone);
    let mut delegate = PageView::new(tab);
    browser_view_create(Some(&mut client), Some(&url.into()), Some(&settings), None, None, Some(&mut delegate))
}

wrap_browser_process_handler! {
    struct Process {}
    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            bridge::serve();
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
        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(r) = registrar {
                bridge::declare(r);
            }
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(bridge::Renderer::new())
        }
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
    let engine_folder = absolute.join("engine");
    // Another copy can be using these files, and only gets the addresses of this one.
    if !is_running(&engine_folder) {
        store::erase_if_requested();
        // After a crash.
        clear_history(&engine_folder.join("Default"), false);
        crate::backup::restore_if_requested();
    }
    app::load();
    let settings = Settings {
        root_cache_path: path(&engine_folder),
        cache_path: path(&engine_folder.join("Default")),
        persist_session_cookies: 1,
        accept_language_list: accepted_languages().as_str().into(),
        // Of what the engine says by itself, such as the menu of a text field.
        locale: crate::i18n::engine_tag(&app::language()).as_str().into(),
        log_severity: LogSeverity::ERROR,
        ..Default::default()
    };
    if initialize(Some(&args), Some(&settings), Some(&mut engine), std::ptr::null_mut()) == 0 {
        // Another copy of Lys has this profile open, and got the addresses.
        let is_told = get_exit_code() == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32;
        return if is_told { 0 } else { get_exit_code().max(1) };
    }
    run_message_loop();
    let end = app::forget();
    shutdown();
    if end.is_owner {
        clear_files(&engine_folder.join("Default"), &end.clear);
        clear_history(&engine_folder.join("Default"), end.clear.iter().any(|k| k == "history"));
    }
    if end.restart {
        crate::desktop::start_again();
    }
    0
}
/// The engine leaves a link to its process there while it runs.
fn is_running(folder: &std::path::Path) -> bool {
    let Ok(lock) = std::fs::read_link(folder.join("SingletonLock")) else { return false };
    let process = lock.to_string_lossy().rsplit('-').next().unwrap_or_default().to_string();
    !process.is_empty() && std::path::Path::new("/proc").join(process).exists()
}
/// Left when the user takes something out of the history, as the engine has one of its own, which it does not let go of
/// before it stops.
const MARK: &str = "clear";
pub fn forget_history() {
    store::write(MARK, b"history");
}
/// Deletes the history of the engine when it was asked for, or `always`.
fn clear_history(folder: &std::path::Path, always: bool) {
    let mark = store::profile_dir().join(MARK);
    if !always && !mark.exists() {
        return;
    }
    for name in ["History", "Favicons", "Top Sites", "Network Action Predictor", "DIPS"] {
        for end in ["", "-journal", "-wal", "-shm"] {
            let _ = std::fs::remove_file(folder.join(format!("{name}{end}")));
        }
    }
    let _ = std::fs::remove_dir_all(folder.join("Sessions"));
    // How much each site was used.
    let file = folder.join("Preferences");
    let read = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    if let Some(mut p) = read
        && let Some(all) = p.pointer_mut("/profile/content_settings/exceptions").and_then(|e| e.as_object_mut())
    {
        all.remove("site_engagement");
        all.remove("media_engagement");
        store::write_file(&file, p.to_string().as_bytes());
    }
    let _ = std::fs::remove_file(mark);
}
/// Deletes what the user does not want to keep once Lys is closed.
fn clear_files(folder: &std::path::Path, kinds: &[String]) {
    const SITES: [&str; 10] = [
        "Cookies",
        "Cookies-journal",
        "Network",
        "Local Storage",
        "Session Storage",
        "IndexedDB",
        "Service Worker",
        "WebStorage",
        "File System",
        "Shared Dictionary",
    ];
    let cache = ["Cache", "Code Cache", "GPUCache"];
    let on = |k: &str| kinds.iter().any(|x| x == k);
    let sites = SITES.iter().filter(|_| on("cookies"));
    for name in sites.chain(cache.iter().filter(|_| on("cache"))) {
        let path = folder.join(name);
        let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    }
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
