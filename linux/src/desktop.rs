//! What Lys asks of the Linux desktop. Same functions as `src/desktop.rs` on Windows.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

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

/// Shows a folder in the file manager.
pub fn open_folder(folder: &Path) {
    let started = Command::new("xdg-open").arg(folder).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
    if let Ok(mut child) = started {
        std::thread::spawn(move || child.wait());
    }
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
