//! The pages of Lys itself, such as the settings: where they come from, and how they talk with `App`.
//! No site can open, read or call them: their scheme is isolated, and only they have `lysPost`.
use crate::{
    engine::{self, Event, Page, owned, post},
    store,
};
use cef::{rc::*, *};
use std::sync::{Arc, Mutex};

const SCHEME: &str = "lys";
/// Start of their addresses.
pub const ORIGIN: &str = "lys://";
pub fn address(page: &str) -> String {
    format!("{ORIGIN}{page}/")
}
/// `settings` for the address of the settings page.
pub fn name_of(url: &str) -> Option<&str> {
    url.strip_prefix(ORIGIN)?.split(['/', '?', '#']).next().filter(|n| !n.is_empty())
}

const ICONS: &[u8] = include_bytes!("../assets/icons.woff2");
/// What the pages use of WebView2, over the function that the engine gives them.
const START: &str = "<script>{const heard=[],post=lysPost;window.chrome={webview:{postMessage:x=>post(x),\
    addEventListener:(_,f)=>heard.push(f),receive:data=>heard.forEach(f=>f({data}))}}}</script><style>\
    @font-face{font-family:\"Lys Icons\";src:url(/icons.woff2)}</style>";
/// Nothing in them can load or send anything outside.
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
    img-src 'self' data: blob:; font-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

/// Inserts the shared parts and the data into a page. `<` is escaped so a title cannot close the script element.
pub fn fill(html: &str, data: &serde_json::Value) -> String {
    let html = html
        .replace("/*CSS*/", include_str!("../../pages/pages.css"))
        .replace("/*SHARED*/", include_str!("../../pages/pages.js"))
        .replace("\"Segoe Fluent Icons\",\"Segoe MDL2 Assets\"", "\"Lys Icons\"")
        .replace("https://icons.lys/", "/icon/")
        .replacen("<style>", &format!("{START}<style>"), 1);
    html.replace("/*DATA*/null", &data.to_string().replace('<', "\\u003c"))
}

/// What a request gets, once it is known.
#[derive(Default)]
pub struct Content {
    kind: &'static str,
    bytes: Vec<u8>,
    sent: usize,
}
/// A page that waits for `App` to write it.
#[derive(Clone)]
pub struct Asked {
    content: Arc<Mutex<Content>>,
    callback: Callback,
}
impl Asked {
    pub fn answer(self, html: Option<String>) {
        if let Some(h) = html {
            *lock(&self.content) = Content { kind: "text/html", bytes: h.into_bytes(), sent: 0 };
        }
        self.callback.cont();
    }
}
fn lock(c: &Mutex<Content>) -> std::sync::MutexGuard<'_, Content> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}
/// The icon of a site, by the name of its file.
fn saved_icon(name: &str) -> Option<Vec<u8>> {
    let hash = name.strip_suffix(".png")?;
    let is_ours = !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit());
    is_ours.then(|| std::fs::read(store::profile_dir().join("icons").join(name)).ok())?
}

wrap_resource_handler! {
    struct Served { content: Arc<Mutex<Content>> }
    impl ResourceHandler {
        fn open(
            &self,
            request: Option<&mut Request>,
            handle_request: Option<&mut i32>,
            callback: Option<&mut Callback>,
        ) -> i32 {
            let (Some(r), Some(now), Some(callback)) = (request, handle_request, callback) else { return 0 };
            let url = owned(r.url());
            let Some(page) = name_of(&url) else { return 0 };
            let path = url[ORIGIN.len() + page.len()..].split(['?', '#']).next().unwrap_or("");
            *now = 1;
            let found = match path {
                "" | "/" => {
                    *now = 0;
                    let asked = Asked { content: self.content.clone(), callback: callback.clone() };
                    post(Event::Wanted(page.into(), asked));
                    return 1;
                }
                "/icons.woff2" => Some(("font/woff2", ICONS.to_vec())),
                _ => path.strip_prefix("/icon/").and_then(saved_icon).map(|b| ("image/png", b)),
            };
            if let Some((kind, bytes)) = found {
                *lock(&self.content) = Content { kind, bytes, sent: 0 };
            }
            1
        }
        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            let c = lock(&self.content);
            if let Some(r) = response {
                r.set_status(if c.kind.is_empty() { 404 } else { 200 });
                r.set_mime_type(Some(&if c.kind.is_empty() { "text/plain" } else { c.kind }.into()));
                r.set_header_by_name(Some(&"Content-Security-Policy".into()), Some(&POLICY.into()), 1);
                r.set_header_by_name(Some(&"Cache-Control".into()), Some(&"no-store".into()), 1);
            }
            if let Some(l) = response_length {
                *l = c.bytes.len() as i64;
            }
        }
        #[allow(clippy::not_unsafe_ptr_arg_deref)]
        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: i32,
            bytes_read: Option<&mut i32>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> i32 {
            let mut c = lock(&self.content);
            let left = &c.bytes[c.sent..];
            let n = left.len().min(bytes_to_read.max(0) as usize);
            // The engine gives room for `bytes_to_read` bytes.
            unsafe { std::ptr::copy_nonoverlapping(left.as_ptr(), data_out, n) };
            c.sent += n;
            if let Some(r) = bytes_read {
                *r = n as i32;
            }
            (n > 0) as i32
        }
    }
}
wrap_scheme_handler_factory! {
    struct Serve {}
    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            _request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            Some(Served::new(Arc::default()))
        }
    }
}

/// Every process of the engine has to know the scheme.
pub fn declare(registrar: &mut SchemeRegistrar) {
    use sys::cef_scheme_options_t as o;
    let options = [o::CEF_SCHEME_OPTION_STANDARD, o::CEF_SCHEME_OPTION_SECURE, o::CEF_SCHEME_OPTION_DISPLAY_ISOLATED];
    let options = options.into_iter().fold(0, |all, x| all | x as i32);
    registrar.add_custom_scheme(Some(&SCHEME.into()), options);
}
pub fn serve() {
    register_scheme_handler_factory(Some(&SCHEME.into()), None, Some(&mut Serve::new()));
}

/// Name of the messages from the pages.
const MESSAGE: &str = "lys";
wrap_v8_handler! {
    struct Say {}
    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> i32 {
            let text = arguments.and_then(|a| a.first()?.as_ref()).map(|v| v.string_value());
            let frame = v8_context_get_current_context().and_then(|c| c.frame());
            let message = process_message_create(Some(&MESSAGE.into()));
            if let (Some(t), Some(f), Some(mut m)) = (text, frame, message) {
                if let Some(a) = m.argument_list() {
                    a.set_string(0, Some(&CefString::from(&t)));
                }
                f.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            1
        }
    }
}
wrap_render_process_handler! {
    // In the processes of the pages.
    pub struct Renderer {}
    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let is_ours = frame.is_some_and(|f| f.is_main() != 0 && owned(f.url()).starts_with(ORIGIN));
            let Some(global) = context.filter(|_| is_ours).and_then(|c| c.global()) else { return };
            let name = CefString::from("lysPost");
            let mut say = v8_value_create_function(Some(&name), Some(&mut Say::new()));
            global.set_value_bykey(Some(&name), say.as_mut(), V8Propertyattribute::default());
        }
    }
}

/// A message that a page of the engine sent. Sites are not listened to.
pub fn receive(page: Page, frame: Option<&mut Frame>, message: Option<&mut ProcessMessage>) -> bool {
    let (Some(f), Some(m)) = (frame, message) else { return false };
    let from = owned(f.url());
    if f.is_main() == 0 || owned(m.name()) != MESSAGE {
        return false;
    }
    let text = m.argument_list().map(|a| owned(a.string(0)));
    if let (Some(name), Some(t)) = (name_of(&from), text) {
        post(Event::Said(page, name.into(), t));
    }
    true
}
/// Gives a page values, under the names that its script listens to.
pub fn send(browser: &Browser, values: &serde_json::Value) {
    let Some(f) = browser.main_frame().filter(|f| owned(f.url()).starts_with(ORIGIN)) else { return };
    // The page can have changed on the way.
    let code = format!("location.protocol==='{SCHEME}:'&&chrome.webview.receive({values})");
    f.execute_java_script(Some(&code.as_str().into()), None, 0);
}
/// Opens an address, which can be one of these pages.
pub fn open(browser: &Browser, url: &str) {
    if let Some(f) = browser.main_frame() {
        engine::allow_page(browser.identifier(), url);
        f.load_url(Some(&url.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knows_its_pages() {
        assert_eq!(name_of(&address("settings")), Some("settings"));
        assert_eq!(name_of("lys://history/icon/a.png?x"), Some("history"));
        assert_eq!((name_of("https://settings/"), name_of("lys:///")), (None, None));
    }
    #[test]
    fn data_stays_in_its_script() {
        let page = "<style>/*CSS*/</style><script>const D=/*DATA*/null;/*SHARED*/</script>";
        let html = fill(page, &serde_json::json!({ "title": "</script><script>alert(1)" }));
        assert!(html.contains("\\u003c/script>\\u003cscript>alert(1)") && !html.contains("Segoe Fluent"));
        assert!(html.find("lysPost") < html.find("const D="));
    }
    #[test]
    fn icons_come_from_their_folder() {
        assert!(["../session.json", "../../x.png", "a/b.png", ".png", "x.png"].iter().all(|n| saved_icon(n).is_none()));
    }
}
