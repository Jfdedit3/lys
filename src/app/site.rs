//! What a site is and what it may do: connection, permissions, data and sign-in forms.
use super::*;
use crate::engine::{HTTPS_ONLY, PERMISSIONS};

/// Permissions shown in the site panel even before the site asks for them.
const COMMON_PERMISSIONS: usize = 4;
/// How long the list of passwords stays open after Windows Hello.
const UNLOCKED: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Connection {
    Encrypted,
    /// Anyone on the network can read or change the page.
    Open,
    BadCertificate,
    /// A site of this computer or of the local network, without encryption.
    Local,
}
impl Connection {
    pub fn is_safe(self) -> bool {
        matches!(self, Connection::Encrypted | Connection::Local)
    }
    pub fn glyph(self) -> &'static str {
        match self {
            Connection::Encrypted => "\u{E72E}",
            Connection::Local => "\u{E946}",
            _ => "\u{E7BA}",
        }
    }
    pub fn text(self) -> String {
        t(match self {
            Connection::Encrypted => "connection_secure",
            Connection::Open => "connection_open",
            Connection::BadCertificate => "connection_bad_certificate",
            Connection::Local => "connection_local",
        })
    }
}

/// Address that the HTTPS-only mode stopped.
pub(super) struct Insecure {
    url: String,
    /// The warning is on screen. Before that, the encrypted address is tried.
    warned: bool,
}

/// What the engine knows about the active site, read when its panel opens.
#[derive(Default)]
pub(super) struct SiteDetails {
    pub permissions: Vec<SavedPermission>,
    pub cookies: Option<usize>,
    /// The user must press twice to delete the data.
    pub confirming: bool,
}

/// How long the list of accounts stays closed on a site after it was shown.
const OFFER_LOGINS_AGAIN: Duration = Duration::from_secs(300);

/// Name and password of a form that the user has just sent.
pub(super) struct SentLogin {
    pub host: String,
    pub user: String,
    password: String,
    at: Instant,
}
pub(super) struct Offer {
    pub tab: u64,
    pub login: SentLogin,
    /// Lys has another password for this account.
    pub known: bool,
}

/// What the user answers when a site has a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerAnswer {
    Site,
    Everywhere,
    Once,
    Never,
}
/// Steps of a mode of Anime4K, written by `assets/anime4k/make.js`.
fn anime_programs(mode: &str) -> Option<&'static str> {
    Some(match mode {
        "fast" => include_str!("../../assets/anime4k/fast.json"),
        "a" => include_str!("../../assets/anime4k/a.json"),
        "b" => include_str!("../../assets/anime4k/b.json"),
        "c" => include_str!("../../assets/anime4k/c.json"),
        _ => return None,
    })
}
fn replace_player(o: &Tab, on: bool) {
    if let Some(p) = o.page() {
        p.run_script(&format!("dispatchEvent(new CustomEvent('lys-player-replace',{{detail:{on}}}))"));
    }
}

fn send_player_look(o: &Tab, look: &PlayerLook) {
    if let (Some(p), Ok(look)) = (o.page(), serde_json::to_string(look)) {
        p.run_script(&format!("dispatchEvent(new CustomEvent('lys-player-look',{{detail:{look}}}))"));
    }
}

impl App {
    pub(super) fn connection(&self, o: &Tab) -> Connection {
        if o.url.starts_with("https:") {
            let bad = self.data.bad_certificates.contains(host(&o.url));
            if bad { Connection::BadCertificate } else { Connection::Encrypted }
        } else if store::is_local(&o.url) {
            Connection::Local
        } else {
            Connection::Open
        }
    }
    /// Warning written next to the address of an unsafe site.
    pub(super) fn site_warning(&self) -> Option<String> {
        let o = self.active_tab().filter(|o| o.is_site())?;
        (!self.connection(o).is_safe()).then(|| t("not_secure"))
    }

    // Permissions
    pub(super) fn permission_requested(&mut self, id: u64, request: PermissionRequest) {
        // Without a tab, the request is dropped and therefore refused.
        // A preview has no address field to ask from, so it must become a tab first.
        let Some(o) = self.tab_mut(id).filter(|o| o.glance_of.is_none()) else { return };
        o.requests.push(request);
        // With a single request, an open question is the one about the player, which can wait.
        let first = o.requests.len() == 1;
        if id == self.active && (first || !self.popover.is_open(PopoverKind::Ask)) {
            self.show_requests();
        }
    }
    /// Opens the question of the active page, if it has one. A window in the background only marks its address.
    pub(super) fn show_requests(&mut self) {
        let waiting = self.active_tab().is_some_and(|o| !o.requests.is_empty() || o.wishes_player);
        if self.popover.is_open(PopoverKind::Ask) {
            self.close_popover();
        }
        let in_front = window::is_foreground(self.hwnd) || window::is_foreground(self.popover_hwnd);
        if waiting && !self.bar.open && in_front {
            // The question about the player shows once, and does not come back when it is closed.
            if let Some(o) = self.active_tab_mut().filter(|o| o.requests.is_empty()) {
                o.wishes_player = false;
                let h = host(&o.url).to_string();
                self.data.player_asked.insert(h);
            }
            self.open_popover(PopoverKind::Ask);
        }
    }
    pub(super) fn answer_permission(&mut self, allow: bool, remember: bool) {
        let a = self.active;
        let Some(o) = self.tab_mut(a).filter(|o| !o.requests.is_empty()) else { return };
        o.requests.remove(0).answer(allow, remember);
        if !o.requests.is_empty() {
            self.open_popover(PopoverKind::Ask);
        }
    }
    /// Sends the choices of every site to the settings, or those of the active site to its panel.
    pub(super) fn permissions_read(&mut self, id: u64, v: Vec<SavedPermission>) {
        let Some(url) = self.index_of(id).map(|i| self.tabs[i].url.clone()) else { return };
        if url == SETTINGS_URL {
            let entry = |p: &SavedPermission| {
                let (_, name, icon) = PERMISSIONS[p.kind];
                serde_json::json!({
                    "origin": p.origin, "kind": p.kind, "name": t(name), "icon": icon, "allowed": p.allowed,
                })
            };
            self.send(id, "permissions", v.iter().map(entry).collect());
        } else if id == self.active {
            let origin = store::origin(&url);
            self.site.permissions = v.into_iter().filter(|p| p.origin == origin).collect();
            self.refresh_site_panel();
        }
    }
    /// Permissions listed in the site panel, with the choice of the user if there is one.
    pub(super) fn site_permissions(&self) -> Vec<(engine::Permission, Option<bool>)> {
        let saved = |kind| self.site.permissions.iter().find(|p| p.kind == kind).map(|p| p.allowed);
        let all = (0..PERMISSIONS.len()).map(|kind| (kind, saved(kind)));
        all.filter(|(kind, choice)| *kind < COMMON_PERMISSIONS || choice.is_some()).collect()
    }
    pub(super) fn set_permission(&mut self, kind: engine::Permission, allow: Option<bool>) {
        if let Some((o, p)) = self.active_tab().and_then(|o| Some((o, o.page()?))) {
            p.set_permission(o.id, store::origin(&o.url), kind, allow);
        }
    }

    // The player of Lys in the place of the one of a site
    /// Whether it may, or nothing when the user has not said.
    pub(super) fn player_choice(&self, o: &Tab) -> Option<bool> {
        let (s, h) = (&self.data.settings, host(&o.url));
        if o.player_once.as_deref() == Some(h) {
            return Some(true);
        }
        s.player_sites.get(h).copied().or(match s.player_replace.as_str() {
            "all" => Some(true),
            "none" => Some(false),
            _ => None,
        })
    }
    pub(super) fn player_wished(&mut self, id: u64) {
        let Some(o) = self.index_of(id).map(|i| &self.tabs[i]).filter(|o| o.is_site()) else { return };
        match self.player_choice(o) {
            Some(true) => replace_player(o, true),
            Some(false) => {}
            None if o.glance_of.is_some() || self.data.player_asked.contains(host(&o.url)) => {}
            None => {
                if let Some(o) = self.tab_mut(id) {
                    o.wishes_player = true;
                }
                if id == self.active && !self.popover.is_open(PopoverKind::Ask) {
                    self.show_requests();
                }
            }
        }
    }
    /// Sends the programs of Anime4K to the player of a page, and keeps the choice of the user for its site.
    pub(super) fn anime_asked(&mut self, id: u64, mode: &str) {
        let Some(h) = self.index_of(id).map(|i| &self.tabs[i]).filter(|o| o.is_site()).map(|o| host(&o.url)) else {
            return;
        };
        let h = h.to_string();
        let saved = &mut self.data.settings.player_anime;
        let mode = if mode.is_empty() { saved.get(&h).cloned().unwrap_or_default() } else { mode.into() };
        let graph = anime_programs(&mode);
        if !self.private && saved.get(&h) != graph.map(|_| &mode) {
            match graph {
                Some(_) => saved.insert(h, mode.clone()),
                None => saved.remove(&h),
            };
            (self.data.dirty, self.data.changed.settings) = (true, true);
        }
        let mode = if graph.is_some() { mode.as_str() } else { "off" };
        let detail = format!("{{mode:'{mode}',graph:{}}}", graph.unwrap_or("null"));
        if let Some(p) = self.index_of(id).and_then(|i| self.tabs[i].page()) {
            p.run_script(&format!("dispatchEvent(new CustomEvent('lys-player-anime',{{detail:{detail}}}))"));
        }
    }
    /// Sends the settings of the player to a page, or to every page once the user changes them in one.
    pub(super) fn player_look_asked(&mut self, id: u64, change: Option<serde_json::Value>) {
        let saved = &mut self.data.settings.player_look;
        if let Some(new) = change.and_then(|c| saved.with(&c)).filter(|new| new != saved) {
            *saved = new;
            (self.data.dirty, self.data.changed.settings) = (true, true);
            self.apply_player_look();
        }
        // Lys may not know of the video of this one.
        if let Some(i) = self.index_of(id) {
            send_player_look(&self.tabs[i], &self.data.settings.player_look);
        }
    }
    pub(super) fn apply_player_look(&self) {
        for o in self.tabs.iter().filter(|o| o.has_video) {
            send_player_look(o, &self.data.settings.player_look);
        }
    }
    pub(super) fn answer_player(&mut self, answer: PlayerAnswer) {
        let Some(h) = self.active_tab().filter(|o| o.is_site()).map(|o| host(&o.url).to_string()) else { return };
        match answer {
            PlayerAnswer::Site => return self.set_site_player(Some(true)),
            PlayerAnswer::Never => return self.set_site_player(Some(false)),
            PlayerAnswer::Everywhere => {
                self.data.settings.player_replace = "all".into();
                self.data.settings.player_sites.remove(&h);
                (self.data.dirty, self.data.changed.settings) = (true, true);
            }
            PlayerAnswer::Once => {
                if let Some(o) = self.active_tab_mut() {
                    o.player_once = Some(h);
                }
            }
        }
        self.apply_player_choice();
    }
    pub(super) fn set_site_player(&mut self, choice: Option<bool>) {
        let Some(h) = self.active_tab().filter(|o| o.is_site()).map(|o| host(&o.url).to_string()) else { return };
        if let Some(o) = self.active_tab_mut() {
            o.player_once = None;
        }
        self.data.player_asked.remove(&h);
        // A private window leaves no trace of its sites.
        if self.private {
            if let Some(o) = self.active_tab_mut().filter(|_| choice == Some(true)) {
                o.player_once = Some(h);
            } else {
                self.data.player_asked.insert(h);
            }
        } else {
            match choice {
                Some(x) => self.data.settings.player_sites.insert(h, x),
                None => self.data.settings.player_sites.remove(&h),
            };
            (self.data.dirty, self.data.changed.settings) = (true, true);
        }
        self.apply_player_choice();
        self.refresh_site_panel();
    }
    /// Tells every page whether the player of Lys takes the place of its own.
    pub(super) fn apply_player_choice(&self) {
        for o in self.tabs.iter().filter(|o| o.has_video) {
            replace_player(o, self.data.settings.player_button && self.player_choice(o) == Some(true));
        }
    }

    // Panel
    pub(super) fn open_site_panel(&mut self) {
        let Some(o) = self.active_tab().filter(|o| o.is_site()) else { return };
        if !o.requests.is_empty() {
            return self.toggle_popover(PopoverKind::Ask);
        }
        if let Some(p) = o.page() {
            p.read_permissions(o.id);
            p.count_cookies(o.id, &o.url);
        }
        self.site = SiteDetails::default();
        self.toggle_popover(PopoverKind::Site);
    }
    pub(super) fn cookies_counted(&mut self, id: u64, n: usize) {
        if id == self.active {
            self.site.cookies = Some(n);
            self.refresh_site_panel();
        }
    }
    pub(super) fn clear_site(&mut self) {
        if let Some((o, p)) = self.active_tab().and_then(|o| Some((o, o.page()?))) {
            p.clear_site(o.id, &o.url);
        }
    }

    // Sites without encryption
    /// The HTTPS-only mode stopped an address. Its encrypted version is tried first.
    pub(super) fn insecure_page(&mut self, id: u64, url: String) {
        let Some(o) = self.tab_mut(id) else { return };
        let Some(p) = &o.page else { return };
        if let Some(before) = o.insecure.as_mut().filter(|x| host(&x.url) == host(&url)) {
            // The site sends back to the open version, so it has no other.
            before.url = url;
            return self.warn_insecure(id);
        }
        let encrypted = url.replacen("http:", "https:", 1);
        p.navigate(&encrypted);
        o.insecure = Some(Insecure { url, warned: false });
        o.url = encrypted;
    }
    pub(super) fn site_unreachable(&mut self, id: u64, why: &str) {
        let tried = |o: &Tab| o.insecure.as_ref().is_some_and(|x| !x.warned && host(&x.url) == host(&o.url));
        if self.index_of(id).is_some_and(|i| tried(&self.tabs[i])) {
            self.warn_insecure(id);
        } else if !why.is_empty() {
            self.show_error(id, why);
        }
    }
    fn warn_insecure(&mut self, id: u64) {
        let Some(i) = self.index_of(id) else { return };
        let Some(url) = self.tabs[i].insecure.as_ref().map(|x| x.url.clone()) else { return };
        let j = serde_json::json!({
            "strings": i18n::all(), "space": self.data.spaces[self.current_space], "dark": self.dark(),
            "language": i18n::engine_tag(&self.data.settings.language), "site": host(&url),
        });
        let html = pages::fill(include_str!("../../pages/insecure.html"), &j);
        let o = &mut self.tabs[i];
        if let Some(x) = &mut o.insecure {
            x.warned = true;
        }
        o.url = url;
        if let Some(p) = &o.page {
            p.html(&html);
        }
    }
    pub(super) fn insecure_answer(&mut self, id: u64, open: bool) {
        let Some(o) = self.tab_mut(id).filter(|o| o.insecure.as_ref().is_some_and(|x| x.warned)) else { return };
        let Some(x) = o.insecure.take() else { return };
        if open {
            HTTPS_ONLY.with_borrow_mut(|h| h.allowed.insert(host(&x.url).into()));
            self.load(id);
        } else if let Some(p) = &o.page {
            p.leave_site(id, &x.url);
        }
    }
    /// The tab has no other page than the site that the user refused.
    pub(super) fn nothing_before(&mut self, id: u64) {
        let Some(i) = self.index_of(id) else { return };
        if self.tabs[i].pinned {
            // The user chose to keep this address.
            self.tabs[i].unload();
            self.open_tab(HOME_URL);
        } else if self.tab_order().len() > 1 {
            // Not among the closed tabs that can be opened again.
            self.keep_downloading(i);
            self.take_tab(id);
        } else {
            self.show_home(id);
        }
    }
    /// Replaces the page of a tab with the new tab page.
    pub(super) fn show_home(&mut self, id: u64) {
        let Some(i) = self.index_of(id) else { return };
        self.keep_downloading(i);
        let o = &mut self.tabs[i];
        o.unload();
        (o.url, o.title) = (HOME_URL.into(), String::new());
        if id == self.active {
            self.select(id);
        }
    }

    // Passwords
    /// Passwords that can be used on this address, as positions in `Data::logins`.
    pub(super) fn logins_for(&self, url: &str) -> Vec<usize> {
        // Never sent where someone else could read them.
        if self.private || !(url.starts_with("https:") || url.starts_with("http:") && store::is_local(url)) {
            return vec![];
        }
        let h = host(url);
        self.data.logins.iter().enumerate().filter(|(_, l)| l.host == h).map(|x| x.0).collect()
    }
    /// The user entered a sign-in form, or so the page says: any script in it can send this message. So nothing is
    /// filled in here. The accounts are shown, and the password only goes to the page once the user picks one.
    pub(super) fn login_focused(&mut self, id: u64) {
        let Some(o) = self.active_tab().filter(|o| o.id == id && !self.logins_for(&o.url).is_empty()) else { return };
        // The form gets the keyboard back when the list closes, which must not open it again.
        let site = store::origin(&o.url).to_string();
        let recent = |x: &(String, Instant)| x.0 == site && x.1.elapsed() < OFFER_LOGINS_AGAIN;
        let busy = self.bar.open || self.popover.is_any_open() || !window::is_foreground(self.hwnd);
        if busy || o.offered_logins.as_ref().is_some_and(recent) {
            return;
        }
        if let Some(o) = self.tab_mut(id) {
            o.offered_logins = Some((site, Instant::now()));
        }
        self.open_popover(PopoverKind::Logins);
    }
    pub(super) fn fill_login(&mut self, i: usize) {
        let Some(o) = self.active_tab().filter(|o| self.logins_for(&o.url).contains(&i)) else { return };
        let login = &self.data.logins[i];
        if let Some((p, password)) = o.page().zip(login.password()) {
            p.run_script(&passwords::fill_script(store::origin(&o.url), &login.user, &password));
        }
    }
    pub(super) fn login_sent(&mut self, id: u64, user: String, password: String) {
        let on = self.data.settings.passwords && !self.private;
        let Some(o) = self.tab_mut(id) else { return };
        let safe = o.url.starts_with("https:") || store::is_local(&o.url);
        let host = host(&o.url).to_lowercase();
        o.sent = (on && safe && !host.is_empty()).then(|| SentLogin { host, user, password, at: Instant::now() });
    }
    /// Offers to save the password, now that the site has accepted it.
    pub(super) fn signed_in(&mut self, id: u64) {
        let Some(s) = self.tab_mut(id).and_then(|o| o.sent.take()) else { return };
        let known = self.data.logins.iter().find(|l| l.host == s.host && l.user == s.user);
        let same = known.is_some_and(|l| l.password().as_ref() == Some(&s.password));
        let refused = self.data.settings.no_password_sites.contains(&s.host);
        if same || refused || s.at.elapsed() > Duration::from_secs(120) {
            return;
        }
        self.offer = Some(Offer { tab: id, known: known.is_some(), login: s });
        if id == self.active && !self.bar.open && window::is_foreground(self.hwnd) {
            self.open_popover(PopoverKind::SaveLogin);
        }
    }
    /// Password to save that comes from the active tab.
    pub(super) fn offered(&self) -> Option<&Offer> {
        self.offer.as_ref().filter(|o| o.tab == self.active)
    }
    pub(super) fn save_login(&mut self) {
        let Some(Offer { login: s, .. }) = self.offer.take() else { return };
        if passwords::remember(&mut self.data.logins, &s.host, &s.user, &s.password) {
            self.logins_changed();
        }
    }
    pub(super) fn never_save_logins(&mut self) {
        let Some(o) = self.offer.take() else { return };
        self.data.settings.no_password_sites.push(o.login.host);
        (self.data.dirty, self.data.changed.settings) = (true, true);
    }
    fn logins_changed(&mut self) {
        if !passwords::save(&self.data.logins) {
            self.save_failed();
        }
        self.data.changed.logins = true;
        self.send_logins();
    }
    pub(super) fn import_passwords(&mut self, path: &str) {
        let big = std::fs::metadata(path).is_ok_and(|m| m.len() > 20_000_000);
        let text = if big { None } else { std::fs::read_to_string(path).ok() };
        let added = text.and_then(|text| passwords::import(&mut self.data.logins, &text));
        if added.is_some_and(|n| n > 0) {
            self.logins_changed();
        }
        for o in self.tabs.iter().filter(|o| o.url == SETTINGS_URL) {
            self.send(o.id, "passwords_added", serde_json::json!(added));
        }
    }

    // List of passwords, behind Windows Hello
    fn is_unlocked(&self) -> bool {
        self.data.unlocked.is_some_and(|at| at.elapsed() < UNLOCKED)
    }
    /// Sends the list to the settings while it is unlocked, and only its length otherwise.
    pub(super) fn send_logins(&self) {
        let entry = |l: &passwords::Login| serde_json::json!({ "host": l.host, "user": l.user });
        let list = self.is_unlocked().then(|| self.data.logins.iter().map(entry).collect::<Vec<_>>());
        let left = self.data.unlocked.map_or(0, |at| UNLOCKED.saturating_sub(at.elapsed()).as_millis() as u64);
        let j = serde_json::json!({
            "total": self.data.logins.len(), "list": list, "hello": self.data.hello != Some(false), "left": left,
        });
        for o in self.tabs.iter().filter(|o| o.url == SETTINGS_URL) {
            self.send(o.id, "logins", j.clone());
        }
    }
    pub(super) fn verified(&mut self, answer: Option<bool>) {
        self.data.verifying = false;
        self.data.hello = Some(answer.is_some());
        // Without Windows Hello there is nothing to ask, and the page says so.
        if answer != Some(false) {
            self.data.unlocked = Some(Instant::now());
        }
        self.data.changed.logins = true;
        self.send_logins();
    }
    /// Messages of the passwords section of the settings. Returns whether it was one of them.
    fn password_message(&mut self, id: u64, key: &str, v: &serde_json::Value) -> bool {
        let is = |l: &passwords::Login| v["host"] == l.host.as_str() && v["user"] == l.user.as_str();
        match key {
            "logins" => self.send_logins(),
            "unlock_logins" => {
                if !self.is_unlocked() && !std::mem::replace(&mut self.data.verifying, true) {
                    window::verify_user(self.hwnd, id, t("passwords_verify"));
                }
            }
            "lock_logins" => {
                self.data.unlocked = None;
                self.data.changed.logins = true;
                self.send_logins();
            }
            "show_login" | "copy_login" | "delete_login" if !self.is_unlocked() => self.send_logins(),
            "show_login" => {
                let password = self.data.logins.iter().find(|l| is(l)).and_then(|l| l.password());
                let j = serde_json::json!({ "host": v["host"], "user": v["user"], "password": password });
                self.send(id, "login_shown", j);
            }
            "copy_login" => {
                let password = self.data.logins.iter().find(|l| is(l)).and_then(|l| l.password());
                if password.is_some_and(|p| window::copy_secret(self.hwnd, &p).is_ok()) {
                    self.send(id, "login_copied", true.into());
                }
            }
            "delete_login" => {
                self.data.logins.retain(|l| !is(l));
                self.logins_changed();
            }
            "forget_passwords" => {
                self.data.logins.clear();
                self.logins_changed();
            }
            "pick_passwords" => window::pick_passwords(self.hwnd),
            "save_on_site" => {
                self.data.settings.no_password_sites.retain(|h| v != h.as_str());
                (self.data.dirty, self.data.changed.settings) = (true, true);
            }
            _ => return false,
        }
        true
    }

    // Settings
    pub(super) fn apply_smartscreen(&self) {
        for p in self.tabs.iter().filter_map(Tab::page) {
            p.smartscreen(self.data.settings.smartscreen);
        }
    }
    /// Messages of the settings page about permissions, passwords and extensions. Returns whether it was one of them.
    pub(super) fn security_message(&mut self, id: u64, key: &str, v: &serde_json::Value) -> bool {
        if self.password_message(id, key, v) || self.extension_message(id, key, v) {
            return true;
        }
        let profile = self.space_profile(self.current_space);
        match key {
            "permissions" => self.with_profile(profile, move |p| p.read_permissions(id)),
            "set_permission" => {
                let kind = v["kind"].as_u64().map_or(usize::MAX, |k| k as usize);
                let (origin, allow) = (v["origin"].as_str().unwrap_or("").to_string(), v["allow"].as_bool());
                self.with_profile(profile, move |p| p.set_permission(id, &origin, kind, allow));
            }
            _ => return false,
        }
        true
    }
}
