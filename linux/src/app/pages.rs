//! What the pages of Lys show, such as the settings and the history, and what they ask for. They are the same files as
//! on Windows, so the names of the messages are too.
use super::*;
use crate::shortcuts::Conflict;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

/// Pages that open in a tab. Their saved address is `nav:` and this name, as on Windows.
const PAGES: [&str; 7] = ["settings", "favorites", "reading", "history", "downloads", "legal", "news"];
const OWN: &str = "nav:";
/// Most sites of the new tab page.
const MAX_SITES: usize = 14;
const MAX_DOWNLOADS: usize = 200;

/// Sections and settings of the shared pages that do nothing here.
#[cfg(phone)]
use crate::desktop::ABSENT;
/// The same, on Linux.
#[cfg(not(phone))]
const ABSENT: &[&str] = &[
    "account",
    "autofill",
    "colors",
    "compact",
    "connection",
    "extensions",
    "fingerprint",
    "force_dark",
    "glance",
    "grain",
    "home_background",
    "https_only",
    "import",
    "locked",
    "notify_download",
    "other_cookies",
    "own_favorites",
    "pages",
    "passwords",
    "permissions",
    "profiles",
    "separate",
    "show_favorites",
    "single_toolbar",
    "sites",
    "smartscreen",
    "space_folder",
    "suggestions",
    "tabs",
    "tabs_top",
    "text_size",
    "toolbar",
    "transparent",
    "updates",
];

/// The address that is shown and saved.
pub(super) fn public_url(url: &str) -> String {
    match bridge::name_of(url) {
        Some(name) if PAGES.contains(&name) => format!("{OWN}{name}"),
        Some(_) => String::new(),
        None if url == "about:blank" => String::new(),
        None => url.into(),
    }
}
/// The address that the engine opens. Pages that Linux does not have become a new tab.
pub(super) fn real_url(url: &str) -> String {
    match url.strip_prefix(OWN) {
        Some(name) if PAGES.contains(&name) => bridge::address(name),
        Some(_) => bridge::address("home"),
        None if url.is_empty() => bridge::address("home"),
        None => url.into(),
    }
}
/// `settings` for a tab of the settings.
pub(super) fn own_page(url: &str) -> Option<&str> {
    url.strip_prefix(OWN)
}

/// The names of the icon files, read once for a whole list.
struct Icons(HashSet<std::ffi::OsString>);
impl Icons {
    fn read() -> Self {
        let files = fs::read_dir(store::profile_dir().join("icons"));
        Icons(files.into_iter().flatten().flatten().map(|f| f.file_name()).collect())
    }
    fn name(&self, url: &str) -> Option<String> {
        let path = store::icon_path(url);
        path.file_name().filter(|n| self.0.contains(*n)).map(|n| n.to_string_lossy().into_owned())
    }
}

pub(super) struct Download {
    pub saved: SavedDownload,
    /// Of the engine, zero once it is over.
    number: u32,
    control: Option<DownloadItemCallback>,
}
impl Download {
    /// None can go on after Lys has closed.
    pub fn new(mut saved: SavedDownload) -> Self {
        if saved.is_active() {
            saved.state = DownloadState::Stopped;
        }
        // That of the system goes on without Lys.
        let number = desktop::download_number(&saved.path);
        Download { saved, number, control: None }
    }
}

fn strings() -> Value {
    let mut all = crate::i18n::all();
    desktop::adapt(&mut all);
    json!(all)
}

impl App {
    /// The page of this name, for the engine.
    pub(super) fn page_html(&self, name: &str) -> Option<String> {
        let mut data = json!({
            "strings": strings(), "space": self.space(), "dark": self.is_dark(), "absent": ABSENT,
            "language": crate::i18n::engine_tag(&self.session.settings.language), "page": name, "phone": cfg!(phone),
        });
        let mut add = |more: Value| {
            if let (Some(d), Value::Object(m)) = (data.as_object_mut(), more) {
                d.extend(m);
            }
        };
        let html = match name {
            "sidebar" => {
                let keys = |c: &shortcuts::Command| {
                    (c.name.to_string(), shortcuts::shown(c, &self.session.settings.shortcuts).into())
                };
                add(
                    json!({ "keys": shortcuts::COMMANDS.iter().filter(|_| !cfg!(phone)).map(keys).collect::<serde_json::Map<_, _>>() }),
                );
                include_str!("../../pages/sidebar.html")
            }
            "home" => {
                add(json!({ "homeSites": self.home_sites(), "logo": logo() }));
                #[cfg(phone)]
                add(self.home_look());
                include_str!("../../pages/home.html")
            }
            "favorites" | "reading" | "history" | "downloads" => include_str!("../../../pages/lists.html"),
            "settings" => {
                add(self.settings_data());
                #[cfg(phone)]
                add(self.phone_settings());
                include_str!("../../../pages/settings.html")
            }
            "legal" => {
                add(self.legal_data());
                include_str!("../../../pages/legal.html")
            }
            "news" => {
                add(json!({ "logo": logo(), "version": env!("CARGO_PKG_VERSION") }));
                include_str!("../../../pages/news.html")
            }
            _ => return None,
        };
        Some(bridge::fill(html, &data))
    }
    fn legal_data(&self) -> Value {
        let language = crate::i18n::engine_tag(&self.session.settings.language);
        let french = language.starts_with("fr");
        let read = |s| serde_json::from_str::<Value>(s).unwrap_or_default();
        json!({
            "translated": french || language.starts_with("en"),
            "text": if french { include_str!("../../../legal/fr.md") } else { include_str!("../../../legal/en.md") },
            "publisher": read(include_str!("../../../legal/publisher.json")),
            "licenses": read(include_str!("../../../legal/licenses.json")),
        })
    }
    fn settings_data(&self) -> Value {
        let s = &self.session.settings;
        let usual = |n: &&String| store::SEARCH_ENGINES[..6].iter().any(|m| m.0 == **n);
        let mut absent: Vec<&str> = ABSENT.to_vec();
        if s.hidden.is_empty() {
            absent.push("hidden");
        }
        absent.push("welcome");
        json!({
            "absent": absent, "section": self.section, "wanted": "",
            "blockLanguages": crate::blocker::languages(),
            "usualLanguages": crate::blocker::usual_languages(&s.language),
            "profiles": [], "account": { "closed": true }, "report": self.report(), "isDefault": true,
            "publisher": serde_json::from_str::<Value>(include_str!("../../../legal/publisher.json")).unwrap_or_default(),
            "oldLanguage": false, "restart": false, "defaults": Settings::default(),
            "defaultSpace": tabs::default_space(self.session.main.space), "buttons": [],
            "shortcuts": self.shortcut_list(), "defaultFolder": desktop::downloads_folder(),
            "folder": engine::downloads_folder(), "version": env!("CARGO_PKG_VERSION"), "logo": logo(),
            "update": { "state": "" }, "dictionaries": [], "translations": [], "homeSites": self.home_sites(),
            "engine": engine::version(), "engineName": engine::NAME, "languages": crate::i18n::available(), "settings": s,
            "searchEngines": s.engines.iter().map(|x| &x.name).filter(usual).collect::<Vec<_>>(),
            "icons": tabs::SPACE_ICONS,
        })
    }
    /// What helps to understand a problem. The user sees all of it before it goes anywhere.
    fn report(&self) -> String {
        let s = &self.session.settings;
        [
            format!(
                "Lys {} for {}, {} {}",
                env!("CARGO_PKG_VERSION"),
                desktop::SYSTEM,
                engine::NAME,
                engine::version()
            ),
            desktop::system_name(),
            format!("Language {}, theme {}", crate::i18n::engine_tag(&s.language), s.theme),
            format!("{} tabs, {} spaces", self.tabs.len(), self.session.spaces.len()),
            format!("Blocker {}", if s.blocker { "on" } else { "off" }),
        ]
        .join("\n")
    }
    fn shortcut_list(&self) -> Value {
        let changes = &self.session.settings.shortcuts;
        let entry = |c: &shortcuts::Command| {
            json!({
                "name": c.name, "group": t(c.group), "label": t(c.name), "keys": shortcuts::shown(c, changes),
                "changed": changes.contains_key(c.name),
            })
        };
        shortcuts::COMMANDS.iter().map(entry).collect()
    }
    /// The sites of the new tab page: those that the user chose, or favorites and frequent sites.
    fn home_sites(&self) -> Value {
        let s = &self.session.settings;
        let mut sites = s.home_sites.clone().unwrap_or_else(|| {
            let mut v: Vec<Favorite> =
                self.favorites.iter().filter(|f| f.folder.is_empty()).take(MAX_SITES).cloned().collect();
            if s.show_frequent {
                let left = MAX_SITES.saturating_sub(v.len() + 1).min(8);
                v.extend(store::frequent_sites(&self.history, &v, left));
            }
            v
        });
        sites.truncate(MAX_SITES);
        let icons = Icons::read();
        let entry = |f: &Favorite| json!({ "url": f.url, "title": f.title, "icon": icons.name(&f.url) });
        json!({
            "own": s.home_sites.is_some(), "list": sites.iter().map(entry).collect::<Value>(), "max": MAX_SITES,
        })
    }
    fn list(&self, name: &str) -> Option<Value> {
        let icons = Icons::read();
        Some(match name {
            "history" => {
                let mut v: Vec<&Visit> = self.history.iter().collect();
                v.sort_by_key(|x| std::cmp::Reverse(x.time));
                let entry = |x: &Visit| {
                    json!({
                        "url": x.url, "title": x.title, "count": x.count, "time": x.time, "icon": icons.name(&x.url),
                    })
                };
                v.into_iter().map(entry).collect()
            }
            "favorites" => {
                let entry = |f: &Favorite| {
                    json!({
                        "url": f.url, "title": f.title, "folder": f.folder, "tags": f.tags, "icon": icons.name(&f.url),
                    })
                };
                self.favorites.iter().map(entry).collect()
            }
            "reading" => {
                let entry = |x: &Reading| {
                    json!({
                        "url": x.url, "title": x.title, "time": x.time, "read": x.read, "icon": icons.name(&x.url),
                    })
                };
                self.reading.iter().map(entry).collect()
            }
            "downloads" => {
                let entry = |d: &Download| {
                    let x = &d.saved;
                    let kind = store::safe_file_type(&x.file_type()).unwrap_or_default();
                    let missing = x.state == DownloadState::Done && !desktop::is_there(&x.path);
                    json!({
                        "id": x.id, "title": x.file_name(), "state": x.state, "received": x.received, "total": x.total,
                        "time": x.time, "url": x.url, "missing": missing, "open": x.open, "held": false, "type": kind,
                        "always": self.session.settings.open_types.contains(&kind),
                    })
                };
                self.downloads.iter().rev().map(entry).collect()
            }
            _ => return None,
        })
    }

    /// Sends one value to a page, under the name its script listens to.
    fn send(&self, id: u64, name: &str, value: Value) {
        if let Some(b) = self.tabs.iter().find(|x| x.saved.id == id).and_then(|x| x.browser.as_ref()) {
            bridge::send(b, &json!({ name: value }));
        }
    }
    /// Tabs that show a page of Lys.
    fn showing(&self, name: &str) -> Vec<u64> {
        let is = |x: &&Tab| own_page(&x.saved.url).unwrap_or(if x.saved.url.is_empty() { "home" } else { "" }) == name;
        self.tabs.iter().filter(|x| x.browser.is_some()).filter(is).map(|x| x.saved.id).collect()
    }
    pub(super) fn refresh_list(&self, name: &str) {
        let open = self.showing(name);
        if let Some(list) = (!open.is_empty()).then(|| self.list(name)).flatten() {
            open.into_iter().for_each(|id| self.send(id, "list", list.clone()));
        }
    }
    fn refresh_home(&self) {
        for id in self.showing("home") {
            self.send(id, "homeSites", self.home_sites());
        }
    }
    /// Gives the colors to the pages of Lys, except the one where they are being chosen.
    pub(super) fn send_theme(&self, except: u64) {
        let s = self.space();
        let theme = json!({ "dark": self.is_dark(), "hue": s.hue, "intensity": s.intensity });
        self.send_side("theme", theme.clone());
        for x in self.tabs.iter().filter(|x| x.saved.id != except && !store::is_web(&x.saved.url)) {
            self.send(x.saved.id, "theme", theme.clone());
        }
    }
    fn reload_own_pages(&self) {
        let own = self.tabs.iter().filter(|x| !store::is_web(&x.saved.url)).filter_map(|x| x.browser.as_ref());
        own.chain(&self.side.browser).filter_map(|b| b.main_frame()).for_each(|f| {
            // Loading its address again is always allowed.
            let url = engine::owned(f.url());
            if url.starts_with(bridge::ORIGIN) {
                f.load_url(Some(&url.as_str().into()));
            }
        });
    }

    /// Shows a page of Lys, in the tab that already has it if there is one.
    pub(super) fn open_named(&mut self, name: &str) {
        if !PAGES.contains(&name) {
            return;
        }
        let url = format!("{OWN}{name}");
        let visible = self.visible();
        let open = self.tabs.iter().find(|x| x.saved.url == url && visible.contains(&x.saved.id)).map(|x| x.saved.id);
        let is_blank = self.active_tab().is_some_and(|x| x.saved.url.is_empty() && x.browser.is_some());
        match open {
            Some(id) => self.show(id),
            None if is_blank => self.go(&url),
            None => {
                let id = self.add_tab(&url, true);
                self.show(id);
            }
        }
    }
    pub(super) fn open_settings(&mut self, section: &str) {
        self.section = section.into();
        self.open_named("settings");
        let open = self.showing("settings");
        for b in self.tabs.iter().filter(|x| open.contains(&x.saved.id)).filter_map(|x| x.browser.as_ref()) {
            bridge::open(b, &bridge::address("settings"));
        }
    }

    /// A page of Lys sent this.
    pub(super) fn said(&mut self, page: Page, name: &str, text: &str) {
        let Ok(m) = serde_json::from_str::<Value>(text) else { return };
        let (key, v) = (m["key"].as_str().unwrap_or(""), &m["value"]);
        if name == "sidebar" {
            if self.side.page == page {
                self.side_message(key, v);
            }
            return;
        }
        let Some(id) = self.page(page).map(|x| x.saved.id) else { return };
        #[cfg(phone)]
        if self.phone_message(id, name, key, v) {
            return;
        }
        let text = v.as_str().unwrap_or("");
        match (key, name) {
            ("open_folder", _) => desktop::open_folder(&engine::downloads_folder()),
            ("pick_folder", _) => {
                if let Some(b) = self.tab(id).and_then(|x| x.browser.clone()) {
                    engine::pick_folder(&b, &engine::downloads_folder().to_string_lossy());
                }
            }
            ("reset_folder", "settings") => self.folder_picked(""),
            ("clear_data", _) => self.clear_data(id, v),
            ("export_data", _) => {
                self.keep_window();
                let s = &self.session;
                let mut all = backup::contents(
                    &s.settings,
                    &s.spaces,
                    std::slice::from_ref(&s.main),
                    &self.favorites,
                    &self.reading,
                );
                all["history"] = json!(self.history);
                all["downloads"] = self.downloads.iter().map(|d| json!(d.saved)).collect();
                self.send(id, "export", all);
            }
            ("erase_data", _) => {
                if store::request_erase() {
                    self.restart();
                }
            }
            ("backups", "settings") if v.is_null() => self.send(id, "backups", backup::list().into()),
            ("restore", "settings") => {
                let known = v["name"].as_str().and_then(backup::read);
                let file = || v["text"].as_str().and_then(|x| serde_json::from_str(x).ok());
                match known.or_else(file).filter(backup::is_usable) {
                    Some(v) if store::write(backup::WAITING, v.to_string().as_bytes()) => self.restart(),
                    _ => self.send(id, "restore_refused", true.into()),
                }
            }
            ("open_page", _) => self.open_named(text),
            #[cfg(phone)]
            ("save_file" | "make_default", _) => engine::order(json!({ "do": key, "value": v })),
            ("open", "legal") if text.starts_with("https://") => self.open(text, false),
            ("finish", "news") => self.close(id),
            ("go", "home") => {
                if let Some(url) = self.destination(text) {
                    self.go(&url);
                }
            }
            ("open_background", "home") if store::is_web(text) => self.open(text, true),
            ("address", "home") => self.focus_address(),
            ("home_sites", "home" | "settings") => self.set_home_sites(v),
            (_, "favorites" | "reading" | "history" | "downloads") => self.list_message(id, name, key, v),
            (_, "settings") => self.apply_setting(id, key, v),
            _ => {}
        }
    }
    fn set_home_sites(&mut self, v: &Value) {
        let list = serde_json::from_value::<Vec<Favorite>>(v.clone()).ok();
        let valid = |mut f: Favorite| {
            f.url = store::parse_address(&f.url).filter(|u| store::is_web(u))?;
            Some(f)
        };
        self.session.settings.home_sites = list.map(|v| v.into_iter().filter_map(valid).take(MAX_SITES).collect());
        self.refresh_home();
        self.save_soon();
    }
    pub(super) fn favorites_changed(&mut self) {
        if let Ok(o) = serde_json::to_vec(&self.favorites) {
            store::write("favorites.json", &o);
        }
        self.refresh_list("favorites");
        self.refresh_home();
        self.refresh_star();
    }
    pub(super) fn reading_changed(&mut self) {
        if let Ok(o) = serde_json::to_vec(&self.reading) {
            store::write("reading.json", &o);
        }
        self.refresh_list("reading");
    }
    fn history_changed(&mut self) {
        self.refresh_list("history");
        self.refresh_home();
        self.save_soon();
    }
    fn list_message(&mut self, id: u64, page: &str, key: &str, v: &Value) {
        let text = v.as_str().unwrap_or("");
        match (key, page) {
            ("ready", _) => {
                if let Some(list) = self.list(page) {
                    self.send(id, "list", list);
                }
                self.send(id, "folder", json!(engine::downloads_folder()));
            }
            (_, "downloads") => self.download_message(key, v.as_u64().unwrap_or(0)),
            ("open" | "open_background", _) if store::is_web(text) => {
                if page == "reading" {
                    self.reading.iter_mut().filter(|x| x.url == text).for_each(|x| x.read = true);
                    self.reading_changed();
                }
                self.open(text, key == "open_background");
            }
            ("save", "reading") => {
                let Ok(v) = serde_json::from_value::<Vec<Reading>>(v.clone()) else { return };
                self.reading = v.into_iter().filter(|x| store::is_web(&x.url)).collect();
                self.reading_changed();
            }
            ("save", "favorites") => {
                let Ok(v) = serde_json::from_value::<Vec<Favorite>>(v.clone()) else { return };
                self.favorites = v.into_iter().filter(|f| store::is_web(&f.url)).collect();
                self.favorites_changed();
            }
            ("open_all", "favorites") => {
                let v: Vec<Favorite> = serde_json::from_value(v.clone()).unwrap_or_default();
                v.iter().filter(|f| store::is_web(&f.url)).take(50).for_each(|f| self.open(&f.url, true));
            }
            ("remove", "history") => {
                let urls: HashSet<&str> = v.as_array().into_iter().flatten().filter_map(|u| u.as_str()).collect();
                self.history.retain(|x| !urls.contains(x.url.as_str()));
                engine::forget_history();
                self.history_changed();
            }
            ("restore", "history") => {
                let visits: Vec<Visit> = serde_json::from_value(v.clone()).unwrap_or_default();
                for x in visits {
                    if store::is_web(&x.url) && !self.history.iter().any(|y| y.url == x.url) {
                        self.history.push(x);
                    }
                }
                self.history_changed();
            }
            _ => {}
        }
    }
    fn clear_data(&mut self, id: u64, v: &Value) {
        let on = |k: &str| v[k].as_bool().unwrap_or(false);
        let since = match v["seconds"].as_u64() {
            Some(0) => 0,
            Some(s) => store::now().saturating_sub(s),
            None => return,
        };
        if on("cookies") {
            let visited = self.history.iter().filter(|x| x.time >= since).map(|x| x.url.as_str());
            let open = self.tabs.iter().map(|x| x.saved.url.as_str());
            let sites = visited.chain(open).filter(|u| store::is_web(u)).map(|u| store::origin(u).to_string());
            let sites: BTreeSet<String> = sites.collect();
            if let Some(b) = &self.side.browser {
                engine::clear_sites(b, since, &sites);
            }
        }
        if on("cache") {
            engine::clear_cache();
        }
        if on("history") {
            self.history.retain(|x| x.time < since);
            engine::forget_history();
            self.closed.clear();
            self.history_changed();
            self.side_changed();
        }
        self.send(id, "cleared", true.into());
    }

    // Downloads
    pub(super) fn downloaded(&mut self, p: engine::Progress, control: Option<DownloadItemCallback>) {
        let i = match self.downloads.iter().position(|d| d.number == p.number) {
            Some(i) => i,
            // The end of one that was taken out of the list.
            None if matches!(p.state, DownloadState::Stopped) => return,
            None => {
                let id = self.downloads.iter().map(|d| d.saved.id).max().unwrap_or(0) + 1;
                let saved = SavedDownload {
                    id,
                    path: String::new(),
                    state: DownloadState::Running,
                    received: 0,
                    total: 0,
                    time: store::now(),
                    url: p.url,
                    open: false,
                    held: false,
                };
                self.downloads.push(Download { saved, number: p.number, control: None });
                let extra = self.downloads.len().saturating_sub(MAX_DOWNLOADS);
                self.downloads.drain(..extra);
                self.recent_download = id;
                self.downloads.len() - 1
            }
        };
        let types = self.session.settings.open_types.clone();
        let d = &mut self.downloads[i];
        let x = &mut d.saved;
        (x.path, x.received, x.total) = (p.path, p.received, p.total);
        let ended = x.is_active() && matches!(p.state, DownloadState::Done | DownloadState::Stopped);
        x.state = p.state;
        d.control = control.filter(|_| !ended);
        if ended {
            d.number = 0;
            if x.state == DownloadState::Done && (x.open || types.contains(&x.file_type())) {
                desktop::open_file(x.path.as_ref());
            }
        }
        self.downloads_changed(ended);
    }
    fn downloads_changed(&mut self, now: bool) {
        self.side_changed();
        if now {
            self.save_soon();
        }
        if !std::mem::replace(&mut self.lists_due, true) {
            engine::post_later(Event::Lists, Duration::from_millis(if now { 0 } else { 400 }));
        }
    }
    pub(super) fn show_downloads(&mut self) {
        self.lists_due = false;
        self.refresh_list("downloads");
    }
    /// What the sidebar shows: the files that come, or the last one.
    pub(super) fn progress(&self) -> Value {
        let running: Vec<&SavedDownload> = self.downloads.iter().map(|d| &d.saved).filter(|x| x.is_active()).collect();
        let last = self.downloads.iter().map(|d| &d.saved).find(|x| x.id == self.recent_download);
        let Some(shown) = running.last().copied().or(last) else { return Value::Null };
        let total: i64 = running.iter().map(|x| x.total.max(0)).sum();
        let received: i64 = running.iter().map(|x| x.received).sum();
        let is_known = total > 0 && running.iter().all(|x| x.total > 0);
        let percent = is_known.then(|| (received * 100 / total).clamp(0, 100));
        json!({ "count": running.len(), "percent": percent, "name": shown.file_name() })
    }
    fn download_message(&mut self, key: &str, id: u64) {
        if key == "clear_list" {
            self.downloads.retain(|d| d.saved.is_active());
            return self.downloads_changed(true);
        }
        let Some(i) = self.downloads.iter().position(|d| d.saved.id == id) else { return };
        let d = &mut self.downloads[i];
        match (key, &d.control) {
            ("open", _) => return desktop::open_file(d.saved.path.as_ref()),
            ("show", _) => return desktop::show_file(d.saved.path.as_ref()),
            ("pause", Some(c)) => return c.pause(),
            ("resume", Some(c)) => return c.resume(),
            ("cancel", Some(c)) => return c.cancel(),
            ("open_done", Some(_)) => d.saved.open ^= true,
            ("open_type", _) => {
                let Some(kind) = store::safe_file_type(&d.saved.file_type()) else { return };
                let types = &mut self.session.settings.open_types;
                match types.iter().position(|k| *k == kind) {
                    Some(i) => drop(types.remove(i)),
                    None => types.push(kind),
                }
            }
            // Only the entry goes away, the file stays on disk.
            ("remove", None) => drop(self.downloads.remove(i)),
            ("retry", None) if store::is_web(&d.saved.url) => {
                let url = self.downloads.remove(i).saved.url;
                self.download(&url);
            }
            _ => return,
        }
        self.downloads_changed(true);
    }
    /// Downloads an address, from the page that is shown.
    pub(super) fn download(&self, url: &str) {
        let b = self.active_tab().and_then(|x| x.browser.as_ref()).or(self.side.browser.as_ref());
        if let Some(h) = b.and_then(|b| b.host()) {
            h.start_download(Some(&url.into()));
        }
    }
    pub(super) fn folder_picked(&mut self, path: &str) {
        self.session.settings.download_folder = path.into();
        engine::follow(&self.session.settings);
        self.save_soon();
        for id in self.showing("settings").into_iter().chain(self.showing("downloads")) {
            self.send(id, "folder", json!(engine::downloads_folder()));
        }
    }

    // Settings
    fn apply_setting(&mut self, id: u64, key: &str, v: &Value) {
        let (text, on, num) = (v.as_str().unwrap_or(""), v.as_bool().unwrap_or(false), v.as_f64().unwrap_or(0.0));
        let here = self.session.main.space;
        let (s, space) = (&mut self.session.settings, &mut self.session.spaces[here]);
        match key {
            "section" => self.section = text.into(),
            "open_data" => desktop::open_folder(store::profile_dir()),
            "reset" => self.reset_settings(),
            "language" => {
                s.language = text.into();
                crate::i18n::set_language(text);
                self.label_parts();
                self.reload_own_pages();
            }
            "theme" => {
                s.theme = text.into();
                self.system_dark = desktop::prefers_dark();
                self.refresh_theme();
            }
            "sidebar_right" => {
                s.sidebar_right = on;
                self.place_side();
            }
            "startup" => s.startup = text.into(),
            "home_page" => s.home_page = text.trim().into(),
            "show_frequent" => {
                s.show_frequent = on;
                self.refresh_home();
            }
            "backups" => s.backups = on,
            "suggestions" => s.suggestions = on,
            "force_dark" => {
                s.force_dark = on;
                self.follow_privacy(false);
            }
            "search_engine" => s.search_engine = text.into(),
            "save_engine" => {
                let Ok(x) = serde_json::from_value::<SearchEngine>(v["engine"].clone()) else { return };
                self.save_engine(v["old"].as_str().unwrap_or(""), x);
            }
            "remove_engine" if s.engines.len() > 1 => {
                s.engines.retain(|x| x.name != text);
                self.engine_renamed(text, "");
            }
            "reset_engines" => {
                s.engines = Settings::default().engines;
                s.check();
            }
            "record" => self.set_keys(!on),
            "try_shortcut" | "set_shortcut" => self.shortcut_message(id, key, v),
            "blocker" | "clean_links" | "gpc" | "ask_download" => {
                *match key {
                    "blocker" => &mut s.blocker,
                    "clean_links" => &mut s.clean_links,
                    "gpc" => &mut s.gpc,
                    _ => &mut s.ask_download,
                } = on;
                self.follow_privacy(key == "blocker");
            }
            "block_site" => {
                s.allowed_sites.retain(|h| h != text);
                self.follow_privacy(false);
            }
            "own_rules" => {
                s.own_rules = text.chars().take(500_000).collect();
                self.follow_privacy(false);
            }
            "unhide" => {
                s.hidden.remove(text);
                self.follow_privacy(false);
            }
            "block_cookie_notices" => {
                s.block_cookie_notices = on;
                self.follow_privacy(true);
            }
            "block_annoyances" => {
                s.block_annoyances = on;
                self.follow_privacy(true);
            }
            "block_languages" => {
                s.block_languages = serde_json::from_value(v.clone()).unwrap_or_default();
                self.follow_privacy(true);
            }
            "remove_block_list" => {
                s.block_lists.retain(|u| u != text);
                self.follow_privacy(true);
            }
            "add_block_list" => {
                let text = text.trim();
                let valid = text.starts_with("https://") && text.len() > 12 && !text.contains([' ', '"']);
                if valid && !s.block_lists.iter().any(|u| u == text) {
                    s.block_lists.push(text.into());
                }
                let lists = json!({ "lists": s.block_lists, "refused": !valid });
                self.send(id, "block_lists", lists);
                self.follow_privacy(valid);
            }
            "clear_on_close" => s.clear_on_close = serde_json::from_value(v.clone()).unwrap_or_default(),
            "add_open_type" => {
                let kind = store::safe_file_type(text);
                let refused = kind.is_none();
                if let Some(kind) = kind.filter(|k| !s.open_types.contains(k)) {
                    s.open_types.push(kind);
                }
                let types = json!({ "types": s.open_types, "refused": refused });
                self.send(id, "open_types", types);
            }
            "remove_open_type" => s.open_types.retain(|k| k != text),
            "name" => {
                space.name = text.chars().take(40).collect();
                self.side_changed();
            }
            "icon" => {
                space.icon = num as usize % tabs::SPACE_ICONS.len();
                self.side_changed();
            }
            "hue" | "intensity" => {
                if key == "hue" {
                    space.hue = num.clamp(0.0, 360.0) as f32;
                } else {
                    space.intensity = num.clamp(0.0, 180.0) as f32;
                }
                self.refresh_theme_except(id);
            }
            "space_search" => space.search_engine = text.into(),
            _ => return,
        }
        self.save_soon();
    }
    /// Gives the blocker its settings. Those of the lists take longer.
    pub(super) fn follow_privacy(&self, lists: bool) {
        engine::follow(&self.session.settings);
        if lists {
            engine::prepare_lists(&self.session.settings);
        }
        self.tabs.iter().filter_map(|x| x.browser.as_ref()).for_each(engine::forget_scripts);
        self.refresh_blocked();
    }
    fn shortcut_message(&mut self, id: u64, key: &str, v: &Value) {
        let (name, held) = (v["name"].as_str().unwrap_or(""), |k: &str| v[k].as_bool().unwrap_or(false));
        let changes = &mut self.session.settings.shortcuts;
        if key == "try_shortcut" {
            let code = v["key"].as_u64().unwrap_or(0) as u32;
            let Some(keys) = shortcuts::write(held("ctrl"), held("alt"), held("shift"), code) else { return };
            let conflict = shortcuts::conflict(name, &keys, changes);
            let other = if let Conflict::Command(c) = conflict { Some(t(c)) } else { None };
            let answer = json!({
                "name": name, "keys": keys, "other": other, "page": conflict == Conflict::Page,
                "usable": shortcuts::is_usable(&keys),
            });
            return self.send(id, "shortcut_tried", answer);
        }
        shortcuts::set(name, v["keys"].as_str().map(String::from), changes);
        self.set_keys(true);
        self.send(id, "shortcuts", self.shortcut_list());
    }
    /// Adds a search engine, or changes the one named `old`.
    fn save_engine(&mut self, old: &str, x: SearchEngine) {
        let same = |a: &str, b: &str| !a.is_empty() && a.to_lowercase() == b.to_lowercase();
        let engines = &mut self.session.settings.engines;
        let taken = engines.iter().any(|e| e.name != old && (same(&e.name, &x.name) || same(&e.keyword, &x.keyword)));
        if !x.is_valid() || taken {
            return;
        }
        let name = x.name.clone();
        match engines.iter_mut().find(|e| e.name == old) {
            Some(e) => *e = x,
            None => engines.push(x),
        }
        self.engine_renamed(old, &name);
    }
    /// Spaces and settings refer to search engines by name. Without a new one, they use another.
    fn engine_renamed(&mut self, old: &str, new: &str) {
        if old.is_empty() {
            return;
        }
        for e in self.session.spaces.iter_mut().filter(|e| e.search_engine == old) {
            e.search_engine = new.into();
        }
        let s = &mut self.session.settings;
        if s.search_engine == old {
            s.search_engine = new.into();
            // Without a name, it becomes the first one.
            s.check();
        }
    }
    fn reset_settings(&mut self) {
        let old = &mut self.session.settings;
        // What this version cannot change is not lost.
        *old = Settings {
            download_folder: std::mem::take(&mut old.download_folder),
            passwords_moved: old.passwords_moved,
            news: std::mem::take(&mut old.news),
            site_apps: std::mem::take(&mut old.site_apps),
            panels: std::mem::take(&mut old.panels),
            ..Default::default()
        };
        let here = self.session.main.space;
        let default = tabs::default_space(here);
        let space = &mut self.session.spaces[here];
        (space.hue, space.intensity) = (default.hue, default.intensity);
        crate::i18n::set_language("");
        self.follow_privacy(true);
        self.set_keys(true);
        self.place_side();
        self.label_parts();
        self.refresh_theme();
        self.reload_own_pages();
    }
}

/// The petals, which the pages draw themselves.
fn logo() -> &'static str {
    let logo = include_str!("../../../assets/lys.svg");
    logo.split_once("<g fill=\"#fff\">").and_then(|x| x.1.split_once("</g>")).map_or("", |x| x.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_those_of_windows() {
        for name in PAGES {
            assert_eq!(public_url(&real_url(&format!("nav:{name}"))), format!("nav:{name}"));
        }
        assert_eq!(public_url(&real_url("")), "");
        assert_eq!(real_url("nav:tasks"), "lys://home/");
        assert_eq!(
            (public_url("https://a.fr/"), real_url("https://a.fr/")),
            ("https://a.fr/".into(), "https://a.fr/".into())
        );
    }
    #[test]
    fn writes_every_page() {
        let a = App::new(Session::default(), vec![], vec![], vec![], vec![]);
        for name in PAGES.iter().chain(&["home", "sidebar"]) {
            let html = a.page_html(name).unwrap();
            assert!(
                html.contains("lysPost") && !html.contains("/*DATA*/null") && !html.contains("Segoe Fluent"),
                "{name}"
            );
        }
        assert!(a.page_html("other").is_none());
    }
    #[test]
    fn downloads_stop_with_lys() {
        let v = json!({ "id": 1, "path": "/tmp/a.pdf", "state": "running", "received": 1, "total": 2, "time": 0 });
        assert!(Download::new(serde_json::from_value(v).unwrap()).saved.state == DownloadState::Stopped);
    }
}
