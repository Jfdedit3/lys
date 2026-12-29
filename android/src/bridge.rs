//! The pages of Lys itself, such as the settings. Each has a web view that shows nothing else, and that is the only kind
//! to have `lysPost`: no site can open, read or call them.
use crate::engine::{self, Event, kit::Browser, order, post};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};

/// Start of their addresses.
pub const ORIGIN: &str = "lys://";
pub fn address(page: &str) -> String {
    format!("{ORIGIN}{page}/")
}
/// `settings` for the address of the settings page.
pub fn name_of(url: &str) -> Option<&str> {
    url.strip_prefix(ORIGIN)?.split(['/', '?', '#']).next().filter(|n| !n.is_empty())
}

/// What the pages use of WebView2, over the object that the app gives them. Nothing in them can load or send anything
/// outside.
const START: &str = "<meta name=viewport content=\"width=device-width,initial-scale=1\">\
    <meta http-equiv=Content-Security-Policy content=\"default-src 'none'; script-src 'unsafe-inline'; \
    style-src 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; form-action 'none'; base-uri 'none'\">\
    <script>{const heard=[],post=x=>lysPost.post(typeof x==='string'?x:JSON.stringify(x));window.chrome={webview:{postMessage:post,\
    addEventListener:(_,f)=>heard.push(f),receive:data=>heard.forEach(f=>f({data}))}}}</script><style>\
    @font-face{font-family:\"Lys Icons\";src:url(/icons.woff2)}</style>";
/// A finger has no pointer to rest over something, and needs more room.
const TOUCH: &str = "\nhtml{scrollbar-gutter:auto;-webkit-tap-highlight-color:transparent}\
    li .tools{opacity:1;translate:none}.grip{display:none}.t b,.t small{white-space:nowrap}\
    select,input[type=text],input[type=url]{min-width:0;max-width:100%}.group{overflow:hidden}\
    @media(max-width:860px){#app{padding:0 12px}aside{padding-top:12px}nav{margin:0 -12px;padding:4px 12px}\
    h1{padding-inline-start:8px;font-size:24px}.row{padding:14px 16px}.top .actions{margin-inline-start:auto}\
    main{padding-bottom:32px}}";
/// A web view does not save files by itself.
const SAVE: &str = "\nsaveFile=(name,type,text)=>send('save_file',{name,type,text});";

/// Inserts the shared parts and the data into a page. `<` is escaped so a title cannot close the script element.
pub fn fill(html: &str, data: &Value) -> String {
    let css = include_str!("../../pages/pages.css");
    let html = html
        .replace("/*CSS*/", &format!("{css}{TOUCH}"))
        .replace("/*SHARED*/", &format!("{}{SAVE}", include_str!("../../pages/pages.js")))
        .replace("\"Segoe Fluent Icons\",\"Segoe MDL2 Assets\"", "\"Lys Icons\"")
        .replace("https://icons.lys/", "/icon/")
        .replacen("<style>", &format!("{START}<style>"), 1);
    html.replace("/*DATA*/null", &data.to_string().replace('<', "\\u003c"))
}

/// A page that waits for `App` to write it.
#[derive(Clone, Default)]
pub struct Asked(Rc<RefCell<Option<String>>>);
impl Asked {
    pub fn answer(self, html: Option<String>) {
        self.0.replace(html);
    }
}
pub fn write(name: &str) -> Option<String> {
    if name == "translator" {
        return Some(translator());
    }
    let asked = Asked::default();
    crate::app::handle(Event::Wanted(name.into(), asked.clone()));
    asked.0.take()
}

/// The page that translates, with the engine of Firefox. It reads its files through the app.
fn translator() -> String {
    let more = "script-src 'unsafe-inline' 'wasm-unsafe-eval'; connect-src 'self'";
    let html = include_str!("../../pages/translator.html")
        .replace("/*ENGINE*/", crate::translate::ENGINE)
        .replace("https://translate.lys/", "/translate/")
        .replace("/*BERGAMOT*/", include_str!("../../pages/bergamot.js"));
    START.replace("script-src 'unsafe-inline'", more) + &html
}

/// A message of a page of Lys.
pub fn receive(page: engine::Page, name: &str, text: &str) {
    post(Event::Said(page, name.into(), text.into()));
}
/// Gives a page values, under the names that its script listens to.
pub fn send(browser: &Browser, values: &Value) {
    order(json!({ "do": "tell", "page": browser.0, "values": values }));
}
/// Opens an address, which can be one of these pages.
pub fn open(browser: &Browser, url: &str) {
    engine::load(browser.0, url);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data_stays_in_its_script() {
        let page = "<style>/*CSS*/</style><script>const D=/*DATA*/null;/*SHARED*/</script>";
        let html = fill(page, &json!({ "title": "</script><script>alert(1)" }));
        assert!(html.contains("\\u003c/script>\\u003cscript>alert(1)") && !html.contains("Segoe Fluent"));
        assert!(html.find("lysPost") < html.find("const D="));
        assert_eq!((name_of(&address("settings")), name_of("https://settings/")), (Some("settings"), None));
    }
}
