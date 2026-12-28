//! Lys for Linux. The web engine is Chromium, through CEF, and the parts that do not depend on the system come from the
//! `src/` folder of the Windows version.

// The shared modules also hold what this version does not use yet.
#[allow(dead_code)]
#[path = "../../src/backup.rs"]
mod backup;
#[allow(dead_code)]
#[path = "../../src/blocker.rs"]
mod blocker;
#[allow(dead_code)]
#[path = "../../src/calculator.rs"]
mod calculator;
#[allow(dead_code)]
#[path = "../../src/colors.rs"]
mod colors;
#[allow(dead_code)]
#[path = "../../src/i18n.rs"]
mod i18n;
#[allow(dead_code)]
#[path = "../../src/links.rs"]
mod links;
#[allow(dead_code)]
#[path = "../../src/store.rs"]
mod store;

#[allow(dead_code)]
#[path = "../../src/shortcuts.rs"]
mod shortcuts;

mod app;
mod bridge;
#[allow(dead_code)]
mod crypto;
#[allow(dead_code)]
mod desktop;
mod engine;

/// What the shared modules take from those that are not ported yet.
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
    pub fn script(source: &str) -> &str {
        source[source.find("\n(").map_or(0, |i| i + 1)..].trim_end()
    }
}
mod feeds {
    pub fn download(url: &str) -> Option<String> {
        String::from_utf8(crate::desktop::download(url)?).ok()
    }
}

fn main() {
    std::process::exit(engine::run());
}

#[cfg(test)]
mod tests {
    /// Both versions of Lys go by the same number.
    #[test]
    fn has_the_version_of_windows() {
        let line = format!("version = \"{}\"", env!("CARGO_PKG_VERSION"));
        assert!(include_str!("../../Cargo.toml").lines().any(|l| l == line));
    }
}
