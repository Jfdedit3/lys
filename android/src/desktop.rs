//! What Lys asks of Android. Same functions as `src/desktop.rs` on Windows.
use crate::engine::order;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteArray, JClass, JValue},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

pub const SYSTEM: &str = "Android";

/// Sections and settings of the shared pages that do nothing on Android yet.
pub const ABSENT: &[&str] = &[
    "account",
    "autofill",
    "awake_sites",
    "battery_saver",
    "compact",
    "connection",
    "data_folder",
    "downloads",
    "extensions",
    "glance",
    "grain",
    "import",
    "local_toolbar",
    "memory_saver",
    "news",
    "own_favorites",
    "pause",
    "profiles",
    "recent_order",
    "shortcuts",
    "show_favorites",
    "sidebar_right",
    "single_toolbar",
    "site_apps",
    "sleep_minutes",
    "small_window",
    "smartscreen",
    "space_folder",
    "spelling",
    "tab_previews",
    "tabs_top",
    "task_manager",
    "text_size",
    "toolbar",
    "transparent",
    "unload_minutes",
];

/// What the app says about the phone when it starts.
static ABOUT: Mutex<Value> = Mutex::new(Value::Null);
fn about(name: &str) -> String {
    let a = ABOUT.lock().unwrap_or_else(|e| e.into_inner());
    a[name].as_str().unwrap_or_default().into()
}
pub fn set_about(v: &Value) {
    *ABOUT.lock().unwrap_or_else(|e| e.into_inner()) = v.clone();
}
pub fn set_dark(dark: bool) {
    ABOUT.lock().unwrap_or_else(|e| e.into_inner())["dark"] = dark.into();
}

/// The class that the app talks through, which other threads could not find by its name.
static CORE: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
pub fn remember(env: &mut JNIEnv, class: JClass, v: &Value) {
    set_about(v);
    if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) {
        let _ = CORE.set((vm, class));
    }
}
/// Whether the phone has a lock on its screen.
pub fn has_lock() -> bool {
    ABOUT.lock().unwrap_or_else(|e| e.into_inner())["lock"].as_bool().unwrap_or(false)
}
/// Sends an event from another thread. The app gives it back on the one of the interface.
pub fn tell(event: &Value) {
    let Some((vm, class)) = CORE.get() else { return };
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let Ok(text) = env.new_string(event.to_string()) else { return };
    let class: &JClass = class.as_obj().into();
    let _ = env.call_static_method(class, "tell", "(Ljava/lang/String;)V", &[JValue::Object(&text)]);
    let _ = env.exception_clear();
}
/// Downloads a file, without cookies. The app does it, with the certificates of the system.
pub fn download(url: &str) -> Option<Vec<u8>> {
    let (vm, class) = CORE.get()?;
    let mut env = vm.attach_current_thread().ok()?;
    let url = env.new_string(url).ok()?;
    let class: &JClass = class.as_obj().into();
    let answer = env.call_static_method(class, "download", "(Ljava/lang/String;)[B", &[JValue::Object(&url)]);
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
        return None;
    }
    let bytes = answer.ok()?.l().ok().filter(|b| !b.is_null())?;
    env.convert_byte_array(JByteArray::from(bytes)).ok()
}

pub fn data_folder() -> PathBuf {
    if cfg!(test) {
        // Whichever test comes first.
        return std::env::temp_dir().join(format!("lys-android-{}", std::process::id()));
    }
    about("folder").into()
}
/// Only its name: the files belong to the system.
pub fn downloads_folder() -> PathBuf {
    "Download".into()
}
pub fn system_locale() -> String {
    Some(about("locale")).filter(|l| !l.is_empty()).unwrap_or("en-US".into())
}
/// Year, month, day, hour, minute and second.
pub fn local_time() -> [u16; 6] {
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut t);
    }
    [t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec].map(|x| x as u16)
}
pub fn long_date(_language: &str) -> String {
    let [year, month, day, ..] = local_time();
    format!("{year}-{month:02}-{day:02}")
}
/// Android asks before it installs anything, but a site must not even get it to ask.
pub fn is_dangerous(kind: &str) -> bool {
    [
        "apk", "apks", "apkm", "xapk", "aab", "dex", "sh", "js", "exe", "msi", "bat", "cmd", "ps1", "vbs", "scr",
        "reg", "hta", "url",
    ]
    .contains(&kind)
}
pub fn prefers_dark() -> bool {
    ABOUT.lock().unwrap_or_else(|e| e.into_inner())["dark"].as_bool().unwrap_or(true)
}
pub fn system_name() -> String {
    about("system")
}

/// A file goes by what the app calls it, then its name.
pub fn open_file(file: &Path) {
    order(json!({ "do": "open_file", "path": file }));
}
pub fn show_file(_file: &Path) {
    order(json!({ "do": "open_downloads" }));
}
pub fn open_folder(folder: &Path) {
    show_file(folder);
}
/// The system does not say when it deletes a file. Opening it tells.
pub fn is_there(_path: &str) -> bool {
    true
}
/// Those of Android have their number in their path.
pub fn download_number(path: &str) -> u32 {
    path.strip_prefix("dm:").and_then(|p| p.split('/').next()?.parse().ok()).unwrap_or(0)
}

/// How each language calls this device, in the place of a computer.
const DEVICES: &[(&str, &[(&str, &str)])] = &[
    ("fr", &[("cet ordinateur", "ce téléphone"), ("ton ordinateur", "ton téléphone")]),
    ("en", &[("this computer", "this phone"), ("your computer", "your phone")]),
    ("es", &[("este ordenador", "este teléfono"), ("este equipo", "este teléfono")]),
    ("de", &[("diesem Computer", "diesem Handy"), ("diesem PC", "diesem Handy")]),
    ("it", &[("questo computer", "questo telefono")]),
    ("pt", &[("neste computador", "neste telefone"), ("este computador", "este telefone")]),
    ("pl", &[("tym komputerze", "tym telefonie")]),
    ("ja", &[("このコンピューター", "このスマートフォン")]),
    ("zh", &[("这台电脑", "这部手机"), ("此计算机", "这部手机")]),
    ("ko", &[("이 컴퓨터", "이 휴대전화")]),
    ("ru", &[("этом компьютере", "этом телефоне")]),
    ("tr", &[("bu bilgisayarda", "bu telefonda"), ("bu bilgisayara", "bu telefona")]),
    ("ar", &[("هذا الكمبيوتر", "هذا الهاتف")]),
];
/// Code of the language of the texts.
fn language() -> String {
    let name = crate::i18n::t("_name");
    crate::i18n::available().into_iter().find(|l| l.1 == name).map_or("en".into(), |l| l.0)
}
fn own() -> &'static HashMap<String, HashMap<String, String>> {
    static OWN: OnceLock<HashMap<String, HashMap<String, String>>> = OnceLock::new();
    OWN.get_or_init(|| serde_json::from_str(include_str!("../strings.json")).unwrap_or_default())
}
/// A text that only Android has.
pub fn own_text(name: &str) -> String {
    own().get(&language()).and_then(|t| t.get(name)).cloned().unwrap_or_else(|| name.into())
}
fn in_words_of(code: &str, s: &str) -> String {
    let words = DEVICES.iter().find(|d| d.0 == code).map_or(&[][..], |d| d.1);
    let s = words.iter().fold(s.to_string(), |s, (from, to)| s.replace(from, to));
    s.replace("Windows Hello", SYSTEM).replace("Windows", SYSTEM)
}
/// The same text, for a phone.
pub fn own_words(s: &str) -> String {
    in_words_of(&language(), s)
}
/// Makes the texts written for Windows right here, and adds those of Android.
pub fn adapt(strings: &mut HashMap<String, String>) {
    let code = language();
    strings.values_mut().for_each(|s| *s = in_words_of(&code, s));
    strings.extend(own().get(&code).into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_has_the_texts_of_android() {
        let own: HashMap<String, HashMap<String, String>> =
            serde_json::from_str(include_str!("../strings.json")).unwrap();
        let mut names: Vec<_> = own["fr"].keys().collect();
        names.sort();
        for (code, _) in crate::i18n::available() {
            let mut v: Vec<_> = own[&code].keys().collect();
            v.sort();
            assert_eq!(v, names, "{code}");
        }
    }
    #[test]
    fn packages_are_dangerous() {
        assert!(is_dangerous("apk") && !is_dangerous("pdf"));
    }
}
