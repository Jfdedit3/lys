//! Lys for Android. The app is in Kotlin, and only shows what this library says: the tabs, the spaces, the settings and
//! the blocker are the same files as on Linux, and what they share with Windows.
//!
//! The app sends events, and gets back a list of orders. All of it runs on the thread of the interface, except the
//! functions about requests, which any thread can call.

macro_rules! shared { ($($name:ident $path:literal),* $(,)?) => { $(#[allow(dead_code)] #[path = $path] mod $name;)* }; }
shared!(
    app "../../linux/src/app.rs",
    backup "../../src/backup.rs",
    blocker "../../src/blocker.rs",
    calculator "../../src/calculator.rs",
    colors "../../src/colors.rs",
    i18n "../../src/i18n.rs",
    links "../../src/links.rs",
    passwords "../../src/passwords.rs",
    shortcuts "../../src/shortcuts.rs",
    store "../../src/store.rs",
    translate "../../src/translate.rs",
);
mod bridge;
mod crypto;
mod desktop;
mod engine;

/// What the shared modules take from those that only Windows has.
mod window {
    pub const APP_NAME: &str = "Lys";
}
mod account {
    pub const FILE: &str = "account.json";
}
mod sync {
    pub const FILE: &str = "sync.json";
}
mod webtools {
    /// Leaves out what comes before the first line that starts with a parenthesis.
    pub fn call(source: &str) -> String {
        source[source.find("\n(").map_or(0, |i| i + 1)..].trim_end().trim_end_matches(';').into()
    }
    /// Sites do not have the object of WebView2 here, but a port with a name that they cannot guess.
    pub fn with_port(code: &str) -> String {
        let port = format!("window[{:?}]", crate::engine::port());
        let names = ["window.chrome?.webview", "self.chrome?.webview", "window.chrome.webview", "chrome.webview"];
        names.iter().fold(code.to_string(), |code, name| code.replace(name, &port))
    }
    /// The script that hides what the lists name, the only one that the blocker asks for.
    pub fn script(source: &str) -> &'static str {
        static GUARD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        GUARD.get_or_init(|| with_port(&call(source)))
    }
}
/// Only Windows has passwords of other browsers to take.
mod sqlite {
    pub struct Db;
    pub struct Row;
    impl Row {
        pub fn text(&self, _: i32) -> String {
            String::new()
        }
        pub fn blob(&self, _: i32) -> Vec<u8> {
            vec![]
        }
    }
    impl Db {
        pub fn open(_: &std::path::Path) -> Option<Self> {
            None
        }
        pub fn each(&self, _: &str, _: Option<&str>, _: impl FnMut(Row)) -> Option<()> {
            None
        }
    }
}
mod feeds {
    pub fn download(url: &str) -> Result<String, ()> {
        String::from_utf8(crate::desktop::download(url).ok_or(())?).map_err(drop)
    }
}

use engine::Event;
use jni::{
    JNIEnv,
    objects::{JByteArray, JClass, JString},
    sys::{jint, jstring},
};
use serde_json::{Value, json};

fn read(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}
fn write(env: &mut JNIEnv, s: Option<String>) -> jstring {
    s.and_then(|s| env.new_string(s).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Starts from what was saved. `about` tells what the system is like.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_start<'a>(
    mut env: JNIEnv<'a>,
    class: JClass<'a>,
    about: JString<'a>,
) -> jstring {
    let about: Value = serde_json::from_str(&read(&mut env, &about)).unwrap_or_default();
    desktop::remember(&mut env, class, &about);
    let answer = begin(&about);
    write(&mut env, Some(answer))
}
fn begin(about: &Value) -> String {
    engine::start(about);
    store::erase_if_requested();
    backup::restore_if_requested();
    app::load();
    engine::post(Event::Ready);
    engine::run()
}
/// The key of the saved passwords, before the start.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_key<'a>(env: JNIEnv<'a>, _class: JClass<'a>, key: JByteArray<'a>) {
    if let Ok(k) = env.convert_byte_array(key) {
        crypto::set_key(&k);
    }
}
/// Something happened. Returns what the app has to do.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_send<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    event: JString<'a>,
) -> jstring {
    let event = read(&mut env, &event);
    engine::receive(&serde_json::from_str(&event).unwrap_or_default());
    let answer = engine::run();
    write(&mut env, Some(answer))
}
/// The icon of the site that a page shows.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_icon<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    page: jint,
    png: JByteArray<'a>,
) -> jstring {
    if let Ok(bytes) = env.convert_byte_array(png) {
        engine::post(Event::IconReceived(page, engine::kit::Image(bytes)));
    }
    let answer = engine::run();
    write(&mut env, Some(answer))
}
/// The page of Lys that has this name.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_page<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    name: JString<'a>,
) -> jstring {
    let name = read(&mut env, &name);
    let html = bridge::write(&name);
    write(&mut env, html)
}
/// The texts of the app, in the language of the settings.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_strings<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>) -> jstring {
    let mut all = i18n::all();
    desktop::adapt(&mut all);
    write(&mut env, Some(json!(all).to_string()))
}
/// What the address field offers for what is typed.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_matches<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    typed: JString<'a>,
) -> jstring {
    let typed = read(&mut env, &typed);
    write(&mut env, Some(app::window::matches(&typed).to_string()))
}

// From any thread

/// Suggestions of the search engine. Waits for the network.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_suggest<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    typed: JString<'a>,
) -> jstring {
    let typed = read(&mut env, &typed);
    write(&mut env, Some(json!(engine::suggest(&typed)).to_string()))
}
/// Whether the blocker refuses a request: nothing when it is fine, or the type and the content in base64 of what the
/// page gets instead.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_check<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    url: JString<'a>,
    site: JString<'a>,
    accept: JString<'a>,
) -> jstring {
    let (url, site, accept) = (read(&mut env, &url), read(&mut env, &site), read(&mut env, &accept));
    write(&mut env, engine::check(&url, &site, &accept))
}
/// The script that a site needs before it starts, after its number and a space.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_look<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    url: JString<'a>,
) -> jstring {
    let url = read(&mut env, &url);
    let look = engine::blocker().look(&url).map(|l| format!("{} {}", l.number, l.script));
    write(&mut env, look)
}
/// Style that hides some of the classes and ids that a page has.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_hide<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    url: JString<'a>,
    names: JString<'a>,
) -> jstring {
    let (url, names) = (read(&mut env, &url), read(&mut env, &names));
    let names: Vec<String> = serde_json::from_str(&names).unwrap_or_default();
    let css = engine::blocker().hide_names(&url, &names);
    write(&mut env, css)
}
/// The address without its trackers, when it has some.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_clean<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    url: JString<'a>,
) -> jstring {
    let url = read(&mut env, &url);
    let clean = engine::clean(&url);
    write(&mut env, clean)
}
/// Lets a site go without encryption, once the user has said so.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_insecure<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, url: JString<'a>) {
    let url = read(&mut env, &url);
    engine::allow_insecure(&url);
}
/// Name of the object that the scripts of the blocker talk to.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_lys_browser_Core_port<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>) -> jstring {
    write(&mut env, Some(engine::port().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Goes through a visit from the first start to the next one.
    #[test]
    fn lives_a_day() {
        let folder = store::profile_dir();
        let about = json!({ "locale": "fr-FR", "dark": true, "engine": "158.0.1", "system": "x" });
        let orders = |text: String| serde_json::from_str::<Vec<Value>>(&text).unwrap();
        let named = |v: &[Value], name: &str| v.iter().filter(|o| o["do"] == name).cloned().collect::<Vec<_>>();
        let say = |event: Value| {
            engine::receive(&event);
            orders(engine::run())
        };
        let state = |v: &[Value]| named(v, "state").pop().unwrap()["state"].clone();

        let v = orders(begin(&about));
        let made = named(&v, "create");
        assert_eq!(made.len(), 2, "{v:?}");
        assert_eq!((&made[0]["page"], &made[0]["own"]), (&json!(-1), &json!("sidebar")));
        assert_eq!(made[1]["own"], "home");
        let first = made[1]["page"].clone();

        let v = say(json!({ "is": "typed", "text": "example.com" }));
        assert_eq!(named(&v, "load")[0]["url"], "https://example.com");
        let v = say(json!({ "is": "address", "page": first, "url": "https://example.com/" }));
        assert_eq!(state(&v)["address"], "https://example.com/");
        say(json!({ "is": "title", "page": first, "title": "Example" }));
        let v = say(json!({ "is": "command", "name": "favorite" }));
        assert_eq!(state(&v)["star"], true);

        // What a private tab shows is neither remembered nor saved.
        let v = say(json!({ "is": "private" }));
        let private = named(&v, "create")[0].clone();
        assert_eq!(private["private"], true);
        let secret = "https://secret.example/";
        let v = say(json!({ "is": "address", "page": private["page"], "url": secret }));
        assert_eq!(state(&v)["private"], true);
        say(json!({ "is": "title", "page": private["page"], "title": "Secret" }));
        let v = say(json!({ "is": "open", "url": "https://secret.example/next", "behind": false }));
        assert_eq!(named(&v, "create")[0]["private"], true);
        assert!(!app::window::matches("secret").to_string().contains("next"));
        // Unlike what another app opens.
        let v = say(json!({ "is": "outside", "url": "https://b.fr/" }));
        assert_eq!(named(&v, "create")[0]["private"], false);

        // Passwords: offered once a site has accepted them, then filled in when the user agrees.
        let b = state(&v)["page"].clone();
        say(json!({ "is": "address", "page": b, "url": "https://b.fr/" }));
        say(json!({ "is": "site", "page": b, "text": r#"nav-sent["me","p"]"# }));
        let v = say(json!({ "is": "site", "page": b, "text": "nav-signed" }));
        assert!(state(&v)["strip"]["text"].as_str().unwrap().contains("(me)"), "{v:?}");
        let v = say(json!({ "is": "answer", "yes": true }));
        assert!(state(&v)["strip"].is_null() && state(&v)["about"]["accounts"] == true, "{v:?}");
        let v = say(json!({ "is": "site", "page": b, "text": "nav-login" }));
        assert!(state(&v)["strip"]["text"].as_str().unwrap().contains("me"));
        let v = say(json!({ "is": "answer", "yes": true }));
        assert!(named(&v, "script")[0]["code"].as_str().unwrap().contains(r#"["https://b.fr","me","p"]"#));
        assert!(!std::fs::read_to_string(folder.join("passwords.json")).unwrap().contains("\"p\""));

        // What was answered to a site is remembered, unlike in private.
        let asks = json!({ "is": "asks", "page": b, "number": 1, "origin": "https://b.fr/", "names": ["camera"] });
        assert!(!state(&say(asks.clone()))["strip"].is_null());
        let v = say(json!({ "is": "answer", "yes": false }));
        assert_eq!(named(&v, "answer")[0]["yes"], false);
        let v = say(asks);
        assert!(named(&v, "answer")[0]["yes"] == false && named(&v, "state").is_empty(), "{v:?}");

        // The zoom goes with the site, and the player with the choice of the user.
        let v = say(json!({ "is": "zoom", "by": 1 }));
        assert_eq!(named(&v, "settle").iter().find(|o| o["page"] == b).unwrap()["zoom"], 110);
        say(json!({ "is": "site", "page": b, "text": "nav-video1" }));
        let v = say(json!({ "is": "site", "page": b, "text": "nav-replace" }));
        assert!(!state(&v)["strip"].is_null() && state(&v)["about"]["video"] == true);
        let v = say(json!({ "is": "answer", "yes": true }));
        assert!(named(&v, "script")[0]["code"].as_str().unwrap().contains("lys-player-replace"));

        // The settings give their place back to the tab that was there.
        say(json!({ "is": "command", "name": "settings" }));
        let v = say(json!({ "is": "leave" }));
        assert_eq!(state(&v)["address"], "https://b.fr/");

        let html = bridge::write("history").unwrap();
        assert!(
            html.contains("lysPost.post") && html.contains("sur ce téléphone") && !html.contains("Langue de Windows")
        );
        say(json!({ "is": "save" }));
        for f in ["session.json", "history.json", "favorites.json"] {
            let text = std::fs::read_to_string(folder.join(f)).unwrap();
            assert!(text.contains("example.com") && !text.contains("secret"), "{f}");
        }
        let v = orders(begin(&about));
        assert_eq!(state(&v)["address"], "https://b.fr/", "{v:?}");
    }
}
