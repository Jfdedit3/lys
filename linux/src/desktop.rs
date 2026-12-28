//! What Lys asks of the Linux desktop. Same functions as `src/desktop.rs` on Windows.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const SYSTEM: &str = "Linux";
/// More than any list of rules or answer of a search engine.
const LARGEST: u64 = 64 << 20;

/// Downloads a file, without cookies.
pub fn download(url: &str) -> Option<Vec<u8>> {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent("Lys")
        .tls_config(tls)
        .build()
        .into();
    let mut r = agent.get(url).call().ok()?;
    (r.status() == 200).then(|| r.body_mut().with_config().limit(LARGEST).read_to_vec().ok())?
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| ".".into())
}
/// A folder of the XDG base directories, which must be absolute.
fn base(variable: &str, usual: &str) -> PathBuf {
    let chosen = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
    chosen.unwrap_or_else(|| home().join(usual))
}
/// Where the programs of this user keep their data.
pub fn data_folder() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}
/// The folder of the downloads, whose name depends on the language of the system.
pub fn downloads_folder() -> PathBuf {
    let text = fs::read_to_string(base("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs")).unwrap_or_default();
    read_downloads_folder(&text, &home()).unwrap_or_else(|| home().join("Downloads"))
}
fn read_downloads_folder(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?;
    let path = line.trim().trim_matches('"');
    match path.strip_prefix("$HOME") {
        // The home itself stands for a folder that was removed.
        Some(rest) => Some(rest.trim_matches('/')).filter(|r| !r.is_empty()).map(|r| home.join(r)),
        None => Some(PathBuf::from(path)).filter(|p| p.is_absolute()),
    }
}

/// Locale of the user, such as `fr-FR`.
pub fn system_locale() -> String {
    let set = |name: &&str| std::env::var(name).ok().filter(|v| !v.is_empty());
    locale_of(&["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(set).unwrap_or_default())
}
/// `fr_FR.UTF-8` is `fr-FR` on the web.
fn locale_of(posix: &str) -> String {
    match posix.split(['.', '@']).next().unwrap_or_default() {
        "" | "C" | "POSIX" => "en-US".into(),
        l => l.replace('_', "-"),
    }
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
/// The date of today. Not written in full yet, whatever the language.
pub fn long_date(_language: &str) -> String {
    let [year, month, day, ..] = local_time();
    format!("{year}-{month:02}-{day:02}")
}

/// Whether files of this type, in lower case without a dot, could run or install something.
pub fn is_dangerous(kind: &str) -> bool {
    const LINUX: [&str; 19] = [
        "desktop",
        "sh",
        "bash",
        "zsh",
        "csh",
        "fish",
        "run",
        "bin",
        "out",
        "so",
        "ko",
        "deb",
        "rpm",
        "snap",
        "flatpak",
        "flatpakref",
        "flatpakrepo",
        "appimage",
        "service",
    ];
    // Wine and the interpreters open these.
    const OTHERS: [&str; 24] = [
        "exe", "msi", "msix", "appx", "bat", "cmd", "com", "scr", "pif", "ps1", "vbs", "vbe", "js", "jse", "mjs",
        "wsf", "hta", "reg", "url", "cpl", "dll", "pl", "rb", "php",
    ];
    LINUX.contains(&kind) || OTHERS.contains(&kind)
}

fn start(program: &str, arguments: &[&std::ffi::OsStr]) {
    let started = Command::new(program).args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
    if let Ok(mut child) = started {
        std::thread::spawn(move || child.wait());
    }
}
/// Shows a folder in the file manager.
pub fn open_folder(folder: &Path) {
    start("xdg-open", &[folder.as_os_str()]);
}
/// Opens a file with its program. Shows its folder instead when it could run by itself.
pub fn open_file(file: &Path) {
    let kind = file.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    if is_dangerous(&kind) || kind.is_empty() {
        return show_file(file);
    }
    start("xdg-open", &[file.as_os_str()]);
}
/// Shows a file, selected in its folder where the file manager can do so.
pub fn show_file(file: &Path) {
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        let path = crate::store::encode(&file.to_string_lossy()).replace("%2F", "/");
        let shown = Command::new("dbus-send")
            .args(["--session", "--print-reply", "--reply-timeout=3000", "--dest=org.freedesktop.FileManager1"])
            .args(["/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems"])
            .args([format!("array:string:file://{path}").as_str(), "string:"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !shown.is_ok_and(|s| s.success())
            && let Some(folder) = file.parent()
        {
            open_folder(folder);
        }
    });
}
/// Whether the desktop asks for dark windows.
pub fn prefers_dark() -> bool {
    let asked = Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output();
    // Lys is dark where the desktop does not say.
    asked.map_or(true, |o| !o.status.success() || String::from_utf8_lossy(&o.stdout).contains("dark"))
}
/// Makes the texts written for Windows right here.
pub fn adapt(strings: &mut std::collections::HashMap<String, String>) {
    for name in ["about_text", "language_auto"] {
        if let Some(s) = strings.get_mut(name) {
            *s = s.replace("Windows", SYSTEM);
        }
    }
}
/// Whether a downloaded file is still where it was put.
pub fn is_there(path: &str) -> bool {
    Path::new(path).is_file()
}
/// Downloads end with Lys here.
pub fn download_number(_path: &str) -> u32 {
    0
}
/// Name of the system, for the reports.
pub fn system_name() -> String {
    let text = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    let name = name.map_or(SYSTEM, |n| n.trim_matches('"'));
    let set = |v: &str| std::env::var(v).unwrap_or_default();
    format!("{name}\nDesktop {}\nSession {}", set("XDG_CURRENT_DESKTOP"), set("XDG_SESSION_TYPE"))
}
/// Starts Lys with the same profile, once this copy is closed.
pub fn start_again() {
    let Ok(program) = std::env::current_exe() else { return };
    let mut arguments = vec![];
    let mut given = std::env::args_os().skip(1);
    while let Some(a) = given.next() {
        if a == "--profile" {
            arguments.extend([Some(a), given.next()].into_iter().flatten());
        } else if a.to_string_lossy().starts_with("--") {
            arguments.push(a);
        }
    }
    let _ = Command::new(program).args(arguments).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_locales() {
        for (posix, web) in
            [("fr_FR.UTF-8", "fr-FR"), ("de", "de"), ("sr_RS@latin", "sr-RS"), ("C.UTF-8", "en-US"), ("", "en-US")]
        {
            assert_eq!(locale_of(posix), web, "{posix}");
        }
    }
    #[test]
    fn finds_downloads() {
        let read = |line: &str| read_downloads_folder(&format!("# x\n{line}\n"), Path::new("/home/a"));
        assert_eq!(read("XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\""), Some("/home/a/Téléchargements".into()));
        assert_eq!(read("XDG_DOWNLOAD_DIR=\"/data/new\""), Some("/data/new".into()));
        assert_eq!(read("XDG_DOWNLOAD_DIR=\"$HOME/\""), None);
        assert_eq!(read("XDG_MUSIC_DIR=\"$HOME/Music\""), None);
    }
    #[test]
    fn programs_are_dangerous() {
        assert!(["sh", "deb", "desktop", "appimage"].iter().all(|k| is_dangerous(k)));
        assert!(!["pdf", "png", "zip"].iter().any(|k| is_dangerous(k)));
    }
}
