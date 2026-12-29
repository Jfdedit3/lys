//! What Lys does with sites, as on Windows: the player, passwords, reading, translation, permissions, the zoom of each
//! site, spaces with accounts of their own or a lock, and new versions. Texts and saved data are the same.
use super::*;
use crate::{
    engine::{order, post},
    i18n,
    passwords::{self, Login},
    store::{PlayerLook, ReaderLook, host},
    translate, webtools,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Instant,
};

/// The list of passwords locks again after this time.
const UNLOCKED: Duration = Duration::from_secs(300);
/// A form does not offer the same accounts again before this time.
const OFFER_AGAIN: Duration = Duration::from_secs(20);
/// Page of the engine that translates.
pub const TRANSLATOR: Page = -2;
const PERMISSIONS: &str = "permissions.json";
const KINDS: [(&str, &str); 4] =
    [("camera", "\u{E722}"), ("microphone", "\u{E720}"), ("location", "\u{E774}"), ("midi", "\u{E8D6}")];

struct Sent {
    host: String,
    user: String,
    password: String,
    at: Instant,
}
/// What the strip over a page asks, besides what sites ask for.
enum Question {
    Player,
    Fill(usize),
    Save(Sent, bool),
    /// Languages, and what is missing to translate.
    Language(String, String, u64),
    Update(String),
}
#[derive(Default)]
struct Sites {
    question: Option<(Page, Question)>,
    videos: HashSet<Page>,
    /// The player takes the place of the one of the site only for this visit.
    refused_player: HashSet<String>,
    sent: HashMap<Page, Sent>,
    offered: HashMap<Page, (String, Instant)>,
    logins: Vec<Login>,
    unlocked: Option<Instant>,
    translations: HashMap<Page, [String; 3]>,
    /// Orders that wait for the engine, or nothing once it is ready.
    translator: Option<Option<Vec<Value>>>,
    is_receiving: bool,
    missing: Vec<translate::Missing>,
    picking: Option<Page>,
    /// By origin, then by the name of what was asked.
    permissions: BTreeMap<String, BTreeMap<String, bool>>,
    hosts: HashMap<Page, String>,
    open_spaces: HashSet<u64>,
    update: (&'static str, String, String),
}
thread_local!(static SITES: RefCell<Sites> = RefCell::default());
fn sites<T>(f: impl FnOnce(&mut Sites) -> T) -> T {
    SITES.with_borrow_mut(f)
}

/// Sends a script to a page.
fn script(page: Page, code: &str) {
    order(json!({ "do": "script", "page": page, "code": code }));
}
/// The same, and its value comes back with this name.
fn ask(page: Page, name: &str, code: &str) {
    order(json!({ "do": "script", "page": page, "code": code, "answer": name }));
}
fn say(name: &str) {
    order(json!({ "do": "say", "text": t(name) }));
}
fn event(page: Page, name: &str, detail: &str) {
    script(page, &format!("dispatchEvent(new CustomEvent('{name}',{{detail:{detail}}}))"));
}
/// Runs away from the interface, then tells what came out of it.
fn away(work: impl FnOnce() -> Value + Send + 'static) {
    std::thread::spawn(move || desktop::tell(&work()));
}

/// The scripts of every page, for the settings. Only the ports of Lys hear them.
pub fn scripts(s: &Settings) -> String {
    let mut all = webtools::with_port(include_str!("../pages/names.js"));
    all += &webtools::with_port(include_str!("../../pages/inject.js"));
    if s.gpc {
        all += include_str!("../pages/gpc.js");
    }
    if s.fingerprint {
        thread_local!(static SEED: u64 = store::new_uid());
        let seed = SEED.with(|s| *s as u32);
        all += &format!("\n{}({seed});", webtools::call(include_str!("../../pages/fingerprint.js")));
    }
    if s.block_autoplay {
        all += "\n";
        all += include_str!("../../pages/autoplay.js");
    }
    let mut texts: serde_json::Map<String, Value> = i18n::all()
        .into_iter()
        .filter(|(k, _)| k.starts_with("player_") || k == "video_player")
        .map(|(k, v)| (k, v.into()))
        .collect();
    for name in ["mute", "speed", "float_video", "full_screen", "no_video", "close"] {
        texts.insert(name.into(), t(name).into());
    }
    texts.insert("offer".into(), s.player_button.into());
    texts.insert("touch".into(), true.into());
    let player = webtools::with_port(&webtools::call(include_str!("../../pages/player.js")));
    all + &format!("\n{player}({});", Value::from(texts))
}
/// Anime4K, as steps to replay.
fn anime(mode: &str) -> Option<&'static str> {
    Some(match mode {
        "fast" => include_str!("../../assets/anime4k/fast.json"),
        "a" => include_str!("../../assets/anime4k/a.json"),
        "b" => include_str!("../../assets/anime4k/b.json"),
        "c" => include_str!("../../assets/anime4k/c.json"),
        _ => return None,
    })
}
fn is_newer(a: &str, b: &str) -> bool {
    let numbers = |s: &str| s.split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(a) > numbers(b)
}
/// The last release for Android, when it is newer: its version and where it is.
fn newer(list: &Value) -> Option<(String, String)> {
    let version = |r: &Value| r["tag_name"].as_str()?.strip_prefix("android-v").map(String::from);
    let of = |r: &Value| {
        let v = version(r).filter(|_| r["draft"] == false && r["prerelease"] == false)?;
        let files = r["assets"].as_array()?;
        let file = files.iter().find(|f| f["name"].as_str().is_some_and(|n| n.ends_with(".apk")))?;
        Some((v, file["browser_download_url"].as_str()?.to_string()))
    };
    let all = list.as_array()?.iter().filter_map(of).filter(|x| is_newer(&x.0, env!("CARGO_PKG_VERSION")));
    all.reduce(|a, b| if is_newer(&b.0, &a.0) { b } else { a })
}

/// What was answered to a site before. Nothing when a part of it was not.
pub fn remembered(origin: &str, names: &[&'static str]) -> Option<bool> {
    let known: Vec<bool> = sites(|s| {
        let of = s.permissions.get(store::origin(origin))?;
        names.iter().map(|n| of.get(*n).copied()).collect::<Option<Vec<bool>>>()
    })?;
    // One refusal is enough.
    Some(known.iter().all(|x| *x))
}

impl App {
    /// Reads what only this part knows.
    pub(super) fn open_sites(&mut self) {
        SITES.set(Sites {
            logins: passwords::load(),
            permissions: store::load(PERMISSIONS).unwrap_or_default(),
            ..Default::default()
        });
        self.close_old_tabs();
        if self.session.settings.updates {
            order(json!({ "do": "check_later" }));
        }
    }
    /// Tabs that nobody has used for the time chosen in the settings.
    fn close_old_tabs(&mut self) {
        let limit = self.session.settings.close_after * 3600;
        let now = store::now();
        if limit > 0 {
            let is_old = |x: &SavedTab| !x.pinned && !x.kept && x.folder == 0 && x.used > 0 && x.used + limit <= now;
            self.session.main.tabs.retain(|x| !is_old(x));
        }
    }
    fn tab_of(&self, page: Page) -> Option<&Tab> {
        self.tabs.iter().find(|x| x.page == page && page != 0)
    }
    fn site_of(&self, page: Page) -> Option<(String, bool)> {
        let x = self.tab_of(page).filter(|x| store::is_web(&x.saved.url))?;
        Some((host(&x.saved.url).into(), x.private))
    }

    // The strip
    fn put(&mut self, page: Page, q: Question) {
        sites(|s| s.question = Some((page, q)));
        self.refresh_strip();
    }
    pub(super) fn question(&self, page: Page) -> Value {
        let named = |yes: &str, no: &str| (t(yes), t(no));
        sites(|s| {
            let Some((p, q)) = &s.question else { return Value::Null };
            // A new version is for no page in particular.
            if *p != page && !matches!(q, Question::Update(_)) {
                return Value::Null;
            }
            let (text, (yes, no)) = match q {
                Question::Player => (t("player_replace_ask"), named("player_replace_site", "player_replace_never")),
                Question::Fill(i) => {
                    let user = s.logins.get(*i).map(|l| l.user.clone()).unwrap_or_default();
                    let user = if user.is_empty() { t("no_user_name") } else { user };
                    (desktop::own_text("use_account").replace("{0}", &user), named("allow", "passwords_saved"))
                }
                Question::Save(x, known) => {
                    let what = t(if *known { "password_update" } else { "password_save" });
                    let user = if x.user.is_empty() { t("no_user_name") } else { x.user.clone() };
                    (format!("{what} ({user})"), named("save", "password_never"))
                }
                Question::Language(_, _, size) => {
                    let size = (size >> 20).max(1).to_string();
                    let private = desktop::own_words(&t("translate_private"));
                    let text = format!("{}. {private}.", t("translate_needs").replace("{0}", &size));
                    (text, named("translate_download", "cancel"))
                }
                Question::Update(v) => {
                    let yes = desktop::own_text("update_restart");
                    (t("update_ready").replace("{0}", v), (yes, t("cancel")))
                }
            };
            json!({ "text": text, "yes": yes, "no": no, "closes": true })
        })
    }
    /// The user pressed one of the two buttons. Returns whether the question was one of these.
    fn answer_question(&mut self, yes: bool) -> bool {
        let page = self.active_tab().map_or(0, |x| x.page);
        // What the site asks for shows first.
        let waits = self.active_tab().is_some_and(|x| x.crashed) || self.asks.iter().any(|a| a.page == page);
        if waits {
            self.remember_answer(page, yes);
            return false;
        }
        let is_mine = |q: &(Page, Question)| q.0 == page || matches!(q.1, Question::Update(_));
        let Some((_, q)) = sites(|s| s.question.take_if(|q| is_mine(q))) else { return false };
        let site = self.site_of(page);
        match q {
            Question::Player => {
                if let Some((h, private)) = site {
                    if private {
                        sites(|s| s.refused_player.insert(h));
                    } else {
                        self.session.settings.player_sites.insert(h, yes);
                    }
                    event(page, "lys-player-replace", if yes { "true" } else { "false" });
                }
            }
            Question::Fill(i) if yes => self.fill(page, i),
            // The other accounts.
            Question::Fill(_) => self.show_accounts(page),
            Question::Save(x, _) if yes => {
                let saved = sites(|s| {
                    passwords::remember(&mut s.logins, &x.host, &x.user, &x.password) && passwords::save(&s.logins)
                });
                if !saved {
                    say("save_failed");
                }
                self.send_logins();
            }
            Question::Save(x, _) => self.session.settings.no_password_sites.push(x.host),
            Question::Language(from, to, _) if yes => self.fetch_language(page, from, to),
            Question::Language(..) => {}
            Question::Update(_) if yes => self.install_update(),
            Question::Update(v) => self.session.settings.update_closed = v,
        }
        self.refresh_strip();
        self.save_soon();
        true
    }

    // Permissions
    fn remember_answer(&mut self, page: Page, yes: bool) {
        let private = self.tab_of(page).is_none_or(|x| x.private || x.crashed);
        let Some(a) = self.asks.iter().find(|a| a.page == page).filter(|_| !private) else { return };
        let (origin, names) = (store::origin(&a.origin).to_string(), a.names.clone());
        sites(|s| {
            let of = s.permissions.entry(origin).or_default();
            of.extend(names.iter().map(|n| (n.to_string(), yes)));
        });
        save_permissions();
    }
    fn send_permissions(&self, id: u64) {
        let list: Vec<Value> = sites(|s| {
            let each = |(origin, of): (&String, &BTreeMap<String, bool>)| {
                let origin = origin.clone();
                let entry = move |(name, allowed): (&String, &bool)| {
                    let kind = KINDS.iter().position(|k| k.0 == name)?;
                    let icon = KINDS[kind].1;
                    Some(json!({
                        "origin": origin, "kind": kind, "name": t(name), "icon": icon, "allowed": allowed,
                    }))
                };
                of.iter().filter_map(entry).collect::<Vec<_>>()
            };
            s.permissions.iter().flat_map(each).collect()
        });
        self.tell(id, "permissions", list.into());
    }

    // The player
    fn player_choice(&self, h: &str) -> Option<bool> {
        let s = &self.session.settings;
        s.player_sites.get(h).copied().or(match s.player_replace.as_str() {
            "all" => Some(true),
            "none" => Some(false),
            _ => None,
        })
    }
    fn player_wished(&mut self, page: Page) {
        let Some((h, _)) = self.site_of(page) else { return };
        match self.player_choice(&h) {
            Some(true) => event(page, "lys-player-replace", "true"),
            Some(false) => {}
            // Once for each site.
            None if sites(|s| s.question.is_some() || !s.refused_player.insert(h)) => {}
            None => self.put(page, Question::Player),
        }
    }
    fn apply_player(&self) {
        for page in sites(|s| s.videos.iter().copied().collect::<Vec<_>>()) {
            if let Some((h, _)) = self.site_of(page) {
                let on = self.session.settings.player_button && self.player_choice(&h) == Some(true);
                event(page, "lys-player-replace", if on { "true" } else { "false" });
            }
        }
    }
    fn anime_asked(&mut self, page: Page, mode: &str) {
        let Some((h, private)) = self.site_of(page) else { return };
        let saved = &mut self.session.settings.player_anime;
        let mode = if mode.is_empty() { saved.get(&h).cloned().unwrap_or_default() } else { mode.into() };
        let graph = anime(&mode);
        if !private {
            match graph {
                Some(_) => saved.insert(h, mode.clone()),
                None => saved.remove(&h),
            };
            self.save_soon();
        }
        let mode = if graph.is_some() { mode.as_str() } else { "off" };
        event(page, "lys-player-anime", &format!("{{mode:'{mode}',graph:{}}}", graph.unwrap_or("null")));
    }
    fn send_look(&self, pages: impl IntoIterator<Item = Page>) {
        let look = json!(self.session.settings.player_look).to_string();
        pages.into_iter().for_each(|p| event(p, "lys-player-look", &look));
    }
    fn change_look(&mut self, change: Option<Value>) {
        let saved: &mut PlayerLook = &mut self.session.settings.player_look;
        if let Some(new) = change.and_then(|c| saved.with(&c)).filter(|new| new != saved) {
            *saved = new;
            self.send_look(sites(|s| s.videos.clone()));
            self.save_soon();
        }
    }

    // Passwords
    /// Those that can be used on this page, by their place.
    fn logins_for(&self, page: Page) -> Vec<usize> {
        let Some(x) = self.tab_of(page).filter(|x| !x.private) else { return vec![] };
        let url = &x.saved.url;
        // Never sent where someone else could read them.
        if !(url.starts_with("https:") || url.starts_with("http:") && store::is_local(url)) {
            return vec![];
        }
        sites(|s| s.logins.iter().enumerate().filter(|(_, l)| l.host == host(url)).map(|x| x.0).collect())
    }
    /// The page says that the user is in a sign-in form, but any script in it could. So nothing is filled in here.
    fn login_focused(&mut self, page: Page) {
        let Some(first) = self.logins_for(page).first().copied() else { return };
        let site = self.site_of(page).unwrap_or_default().0;
        let again = sites(|s| {
            let last = s.offered.insert(page, (site.clone(), Instant::now()));
            s.question.is_some() || last.is_some_and(|x| x.0 == site && x.1.elapsed() < OFFER_AGAIN)
        });
        if !again && self.active_tab().is_some_and(|x| x.page == page) {
            self.put(page, Question::Fill(first));
        }
    }
    fn show_accounts(&self, page: Page) {
        let entry = |i: usize| {
            let user = sites(|s| s.logins.get(i).map(|l| l.user.clone())).unwrap_or_default();
            json!({ "at": i, "user": if user.is_empty() { t("no_user_name") } else { user } })
        };
        let list: Vec<Value> = self.logins_for(page).into_iter().map(entry).collect();
        order(json!({ "do": "accounts", "page": page, "title": t("passwords_saved"), "list": list }));
    }
    fn fill(&self, page: Page, i: usize) {
        let Some(x) = self.tab_of(page).filter(|_| self.logins_for(page).contains(&i)) else { return };
        let login = sites(|s| s.logins.get(i).cloned());
        if let Some((l, password)) = login.and_then(|l| l.password().map(|p| (l, p))) {
            script(page, &passwords::fill_script(store::origin(&x.saved.url), &l.user, &password));
        }
    }
    fn login_sent(&mut self, page: Page, user: String, password: String) {
        let on = self.session.settings.passwords;
        let Some(x) = self.tab_of(page).filter(|x| on && !x.private) else { return };
        let is_safe = x.saved.url.starts_with("https:") || store::is_local(&x.saved.url);
        let host = host(&x.saved.url).to_lowercase();
        if is_safe && !host.is_empty() && !password.is_empty() {
            sites(|s| s.sent.insert(page, Sent { host, user, password, at: Instant::now() }));
        }
    }
    /// Offers to save the password, now that the site has accepted it.
    fn signed_in(&mut self, page: Page) {
        let Some(x) = sites(|s| s.sent.remove(&page)) else { return };
        let known = sites(|s| s.logins.iter().find(|l| l.host == x.host && l.user == x.user).cloned());
        let same = known.as_ref().is_some_and(|l| l.password().as_ref() == Some(&x.password));
        let refused = self.session.settings.no_password_sites.contains(&x.host);
        if !same && !refused && x.at.elapsed() < Duration::from_secs(120) {
            self.put(page, Question::Save(x, known.is_some()));
        }
    }
    fn is_unlocked(&self) -> bool {
        sites(|s| s.unlocked.is_some_and(|at| at.elapsed() < UNLOCKED))
    }
    /// Sends the list to the settings while it is unlocked, and only its length otherwise.
    fn send_logins(&self) {
        let is_open = self.is_unlocked();
        let v = sites(|s| {
            let entry = |l: &Login| json!({ "host": l.host, "user": l.user });
            let list = is_open.then(|| s.logins.iter().map(entry).collect::<Vec<_>>());
            let left = s.unlocked.map_or(0, |at| UNLOCKED.saturating_sub(at.elapsed()).as_millis() as u64);
            json!({ "total": s.logins.len(), "list": list, "hello": desktop::has_lock(), "left": left })
        });
        self.tell_settings("logins", v);
    }
    fn password_message(&mut self, id: u64, key: &str, v: &Value) -> bool {
        let is = |l: &Login| v["host"] == l.host.as_str() && v["user"] == l.user.as_str();
        let password = || sites(|s| s.logins.iter().find(|l| is(l)).and_then(Login::password));
        match key {
            "logins" => self.send_logins(),
            "unlock_logins" if !self.is_unlocked() => {
                order(json!({ "do": "verify", "what": "logins", "title": t("passwords_verify") }));
            }
            "unlock_logins" => {}
            "lock_logins" => {
                sites(|s| s.unlocked = None);
                self.send_logins();
            }
            "show_login" | "copy_login" | "delete_login" | "forget_passwords" if !self.is_unlocked() => {
                self.send_logins();
            }
            "show_login" => {
                self.tell(id, "login_shown", json!({ "host": v["host"], "user": v["user"], "password": password() }));
            }
            "copy_login" => {
                if let Some(p) = password() {
                    order(json!({ "do": "copy", "text": p, "secret": true }));
                    self.tell(id, "login_copied", true.into());
                }
            }
            "delete_login" | "forget_passwords" => {
                let saved = sites(|s| {
                    s.logins.retain(|l| key == "delete_login" && !is(l));
                    passwords::save(&s.logins)
                });
                if !saved {
                    say("save_failed");
                }
                self.send_logins();
            }
            "pick_passwords" => order(json!({ "do": "pick", "what": "passwords", "kind": "text/*" })),
            "save_on_site" => self.session.settings.no_password_sites.retain(|h| v != h.as_str()),
            _ => return false,
        }
        true
    }

    // Reading and translation
    fn read(&self, mode: &str) {
        let Some(x) = self.active_tab().filter(|x| store::is_web(&x.saved.url)) else { return };
        const NAMES: [&str; 20] = [
            "reader",
            "read_aloud",
            "minutes",
            "text_smaller",
            "text_bigger",
            "narrower",
            "wider",
            "auto",
            "light",
            "sepia",
            "dark",
            "previous",
            "next",
            "pause",
            "resume",
            "stop",
            "speed",
            "voice",
            "no_voice",
            "close",
        ];
        let strings: HashMap<_, _> = NAMES.iter().map(|n| (*n, desktop::own_words(&t(n)))).collect();
        let o = json!({
            "mode": mode, "strings": strings, "hue": self.space().hue, "dark": self.is_dark(),
            "language": i18n::engine_tag(&self.session.settings.language), "prefs": self.session.settings.reader,
        });
        let voice = webtools::with_port(include_str!("../pages/voice.js"));
        // The font goes in as bytes, which no site can refuse.
        let icons = BASE64_STANDARD.encode(include_bytes!("../../linux/assets/icons.woff2"));
        let voice = format!(
            "{voice}\n{{const f=new FontFace('Lys Icons',Uint8Array.from(atob('{icons}'),c=>c.charCodeAt(0)));\
             document.fonts.add(f);f.load()}}"
        );
        let reader = webtools::call(include_str!("../../pages/reader.js"))
            .replace("\"Segoe Fluent Icons\",\"Segoe MDL2 Assets\"", "\"Lys Icons\"");
        ask(x.page, "reader", &format!("{voice}\n{}", webtools::with_port(&format!("{reader}({o})"))));
    }
    fn toggle_translation(&mut self, page: Page) {
        if sites(|s| s.translations.remove(&page)).is_some() {
            self.tell_translator(json!({ "cancel": page }));
            return script(page, "window.__lysTranslation?.stop()");
        }
        if sites(|s| s.is_receiving) {
            return say("translate_loading");
        }
        let code = webtools::with_port(&webtools::call(include_str!("../../pages/translate.js")));
        ask(page, "language", &format!("{code}({{detect:true}})"));
    }
    fn language_found(&mut self, page: Page, language: &str) {
        let to = translate::code(&i18n::engine_tag(&self.session.settings.language));
        let from = translate::code(language);
        if from.is_empty() || from == to {
            say(if from == to { "translate_same" } else { "translate_unknown" });
        } else if translate::is_ready(&from, &to) {
            self.translate(page, from, to);
        } else {
            say("translate_loading");
            away(move || {
                let step = translate::missing(&from, &to);
                let (size, why) = match step {
                    translate::Step::Needs(size, files) => {
                        *MISSING.lock().unwrap_or_else(|e| e.into_inner()) = files;
                        (size, "")
                    }
                    translate::Step::Failed(why) => (0, why),
                    _ => (0, "translate_failed"),
                };
                json!({ "is": "missing", "page": page, "from": from, "to": to, "size": size, "why": why })
            });
        }
    }
    fn fetch_language(&mut self, page: Page, from: String, to: String) {
        sites(|s| s.is_receiving = true);
        say("translate_loading");
        let files = sites(|s| std::mem::take(&mut s.missing));
        away(move || {
            let why = match translate::fetch(&files, |_| {}) {
                translate::Step::Failed(why) => why,
                _ => "",
            };
            json!({ "is": "received", "page": page, "from": from, "to": to, "why": why })
        });
    }
    fn translate(&mut self, page: Page, from: String, to: String) {
        let Some((h, _)) = self.site_of(page) else { return };
        sites(|s| s.translations.insert(page, [from, to, h]));
        let code = webtools::with_port(&webtools::call(include_str!("../../pages/translate.js")));
        script(page, &format!("{code}({{}})"));
    }
    fn tell_translator(&self, message: Value) {
        let now = sites(|s| match &mut s.translator {
            None => {
                s.translator = Some(Some(vec![message.clone()]));
                Some(true)
            }
            Some(Some(waiting)) => {
                waiting.push(message.clone());
                None
            }
            Some(None) => Some(false),
        });
        match now {
            Some(true) => order(json!({
                "do": "create", "page": TRANSLATOR, "url": "lys://translator/", "own": "translator", "private": false,
                "profile": "",
            })),
            Some(false) => order(json!({ "do": "tell", "page": TRANSLATOR, "values": message })),
            None => {}
        }
    }
    fn translator_said(&mut self, text: &str) {
        if text == "ready" {
            let waiting = sites(|s| s.translator.replace(None).flatten()).unwrap_or_default();
            for m in waiting {
                order(json!({ "do": "tell", "page": TRANSLATOR, "values": m }));
            }
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(text) else { return };
        let page = v["tab"].as_i64().unwrap_or(0) as Page;
        if !sites(|s| s.translations.contains_key(&page)) {
            return;
        }
        if v["error"].is_null() {
            script(page, &format!("window.__lysTranslation?.receive({v})"));
        } else {
            // The engine may be short of memory, so a new one starts next time.
            sites(|s| s.translator = None);
            order(json!({ "do": "drop", "page": TRANSLATOR }));
            self.toggle_translation(page);
            say("translate_failed");
        }
    }

    // The page as a whole
    /// Gives a page the zoom and the colors that go with its site.
    fn settle(&self, page: Page) {
        let Some((h, _)) = self.site_of(page) else { return };
        let s = &self.session.settings;
        order(json!({
            "do": "settle", "page": page, "zoom": (s.zooms.get(&h).copied().unwrap_or(1.0) * 100.0).round() as i64,
            "dark": s.force_dark && self.is_dark() && !s.light_sites.contains(&h),
        }));
    }
    pub(super) fn settle_all(&self) {
        self.tabs.iter().filter(|x| x.browser.is_some()).for_each(|x| self.settle(x.page));
    }
    fn zoom(&mut self, by: i64) {
        let Some((h, private)) = self.active_tab().and_then(|x| self.site_of(x.page)) else { return };
        let page = self.active_tab().map_or(0, |x| x.page);
        let zooms = &mut self.session.settings.zooms;
        let now = zooms.get(&h).copied().unwrap_or(1.0);
        let new = if by == 0 { 1.0 } else { ((now * 10.0).round() + by as f64).clamp(5.0, 25.0) / 10.0 };
        if private {
            return order(json!({ "do": "settle", "page": page, "zoom": (new * 100.0) as i64 }));
        }
        match new {
            1.0 => zooms.remove(&h),
            _ => zooms.insert(h, new),
        };
        self.settle_all();
        self.save_soon();
    }
    fn moved(&mut self, page: Page) {
        let Some((h, _)) = self.site_of(page) else { return };
        let is_new = sites(|s| s.hosts.insert(page, h.clone()).as_deref() != Some(&h));
        sites(|s| {
            s.videos.remove(&page);
            // What was asked about the site before has no meaning, except for the password that it has just accepted.
            let keep = |q: &Question| !is_new || matches!(q, Question::Save(..));
            s.question.take_if(|q| q.0 == page && !keep(&q.1));
        });
        if is_new {
            self.settle(page);
        }
        self.refresh_strip();
    }
    fn loaded(&mut self, page: Page) {
        if sites(|s| s.sent.contains_key(&page)) {
            script(page, &webtools::with_port(passwords::SIGNED_IN));
        }
        if let Some([from, to, h]) = sites(|s| s.translations.remove(&page))
            && self.site_of(page).is_some_and(|x| x.0 == h)
        {
            self.translate(page, from, to);
        }
    }
    /// A site that always opens in one space. Returns whether it went there.
    pub(super) fn send_home(&mut self, url: &str) -> bool {
        let h = host(url);
        let at = self.session.spaces.iter().position(|s| s.sites.iter().any(|x| x == h));
        let Some(i) = at.filter(|i| *i != self.session.main.space && !self.is_locked(*i)) else { return false };
        self.go_to_space(i);
        let id = self.add_tab(url, false);
        self.show(id);
        true
    }

    /// Something that a site says, through the scripts that Lys adds to it. Any script in the page could say it.
    fn site_said(&mut self, page: Page, m: &str) {
        let rest = |start: &str, most: usize| m.strip_prefix(start).filter(|_| m.len() < most);
        if self.site_of(page).is_none() {
            return;
        }
        match m {
            "nav-video1" => drop(sites(|s| s.videos.insert(page))),
            "nav-video0" => drop(sites(|s| s.videos.remove(&page))),
            "nav-replace" => self.player_wished(page),
            "nav-login" => self.login_focused(page),
            "nav-signed" => self.signed_in(page),
            _ => {
                if let Some(mode) = rest("nav-anime", 16) {
                    self.anime_asked(page, mode);
                } else if let Some(change) = rest("nav-look", 300) {
                    self.change_look(serde_json::from_str(change).ok());
                    self.send_look([page]);
                } else if let Some(x) = rest("nav-sent", 4000) {
                    if let Ok([user, password]) = serde_json::from_str::<[String; 2]>(x) {
                        self.login_sent(page, user, password);
                    }
                } else if let Some(x) = rest("nav-reader", 1000) {
                    if let Ok(look) = serde_json::from_str::<ReaderLook>(x) {
                        self.session.settings.reader = look.checked();
                        self.save_soon();
                    }
                } else if let Some(x) = rest("nav-translate", 300_000) {
                    if let (Ok(v), Some([from, to, _])) =
                        (serde_json::from_str::<Value>(x), sites(|s| s.translations.get(&page).cloned()))
                    {
                        let tab = page as u64;
                        self.tell_translator(translate::order(tab, &v["job"], &from, &to, &v["texts"]));
                    }
                } else if let Some(x) = rest("nav-hide", 2000) {
                    self.hidden(page, serde_json::from_str::<Option<String>>(x).ok().flatten());
                }
            }
        }
    }
    fn hidden(&mut self, page: Page, selector: Option<String>) {
        // A page could send this by itself.
        if sites(|s| s.picking.take()) != Some(page) {
            return;
        }
        let Some(css) = selector.filter(|s| !s.is_empty() && !s.contains(['{', '}', '<', '\n'])) else { return };
        let Some((h, private)) = self.site_of(page) else { return };
        let rule = json!(format!("{css}{{display:none!important}}"));
        script(
            page,
            &format!(
                "(()=>{{const s=new CSSStyleSheet;s.replaceSync({rule});\
                 document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}})()"
            ),
        );
        if private {
            return;
        }
        let list = self.session.settings.hidden.entry(h).or_default();
        if !list.contains(&css) {
            list.push(css);
        }
        self.follow_privacy(false);
        self.save_soon();
    }

    /// A tool of the menu, for the page that shows.
    fn tool(&mut self, name: &str) {
        let Some(x) = self.active_tab().filter(|x| store::is_web(&x.saved.url)) else { return };
        let (page, url) = (x.page, x.saved.url.clone());
        let h = host(&url).to_string();
        match name {
            "reader" => self.read("reader"),
            "speak" => self.read("speak"),
            "translate" => self.toggle_translation(page),
            "player" => ask(
                page,
                "player",
                "new Promise(r=>dispatchEvent(new CustomEvent('lys-player',{detail:r})))&&document.querySelector('video,iframe')?'ok':'none'",
            ),
            "hide" => {
                sites(|s| s.picking = Some(page));
                let words = json!({
                    "text": t("pick_text"), "hide": t("pick_hide"), "larger": t("pick_larger"),
                    "smaller": t("pick_smaller"), "cancel": t("cancel"),
                });
                let code = webtools::call(include_str!("../../pages/pick.js"));
                script(page, &webtools::with_port(&format!("{code}({words})")));
            }
            "accounts" => self.show_accounts(page),
            "darken" => {
                let light = &mut self.session.settings.light_sites;
                match light.iter().position(|x| *x == h) {
                    Some(i) => drop(light.remove(i)),
                    None => light.push(h),
                }
                self.settle_all();
                self.save_soon();
            }
            "clear_site" => {
                order(json!({ "do": "clear_sites", "all": false, "origins": [store::origin(&url)] }));
                order(json!({ "do": "reload", "page": page }));
            }
            "qr" => match qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium) {
                Ok(code) => {
                    let n = code.size();
                    let dark: String =
                        (0..n * n).map(|i| if code.get_module(i % n, i / n) { '1' } else { '0' }).collect();
                    order(json!({ "do": "qr", "side": n, "dark": dark, "title": store::display_url(&url) }));
                }
                Err(_) => say("qr_too_long"),
            },
            _ => {}
        }
    }

    // Spaces with a lock
    pub(super) fn is_locked(&self, i: usize) -> bool {
        let Some(s) = self.session.spaces.get(i).filter(|s| s.locked) else { return false };
        !sites(|x| x.open_spaces.contains(&s.uid))
    }
    pub(super) fn unlock_space(&self, i: usize) {
        let Some(s) = self.session.spaces.get(i) else { return };
        order(json!({
            "do": "verify", "what": format!("space{i}"), "title": t("space_verify").replace("{0}", &s.name),
        }));
    }
    fn verified(&mut self, what: &str, ok: Option<bool>) {
        // Without a lock on the phone there is nothing to ask, and the settings say so.
        let is_open = ok != Some(false);
        if what == "logins" {
            if is_open {
                sites(|s| s.unlocked = Some(Instant::now()));
            }
            return self.send_logins();
        }
        if let Some(i) = what.strip_prefix("space").and_then(|n| n.parse::<usize>().ok()) {
            if let Some(uid) = self.session.spaces.get(i).filter(|_| is_open).map(|s| s.uid) {
                sites(|s| s.open_spaces.insert(uid));
                if i == self.session.main.space { self.side_changed() } else { self.go_to_space(i) }
            }
        } else if let Some(on) = what.strip_prefix("lock") {
            let i = self.session.main.space;
            if ok == Some(true) {
                let s = &mut self.session.spaces[i];
                s.locked = on == "1";
                let uid = s.uid;
                sites(|s| s.open_spaces.insert(uid));
                self.save_soon();
            }
            let on = self.session.spaces[i].locked;
            self.tell_settings("locked", json!({ "on": on, "hello": ok.is_some() }));
        }
    }

    // New versions
    fn check_update(&mut self) {
        sites(|s| s.update.0 = "checking");
        self.tell_update();
        away(|| {
            let list = desktop::download("https://api.github.com/repos/Jfdedit3/lys/releases?per_page=30");
            let list = list.and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let found = list.as_ref().and_then(newer).unwrap_or_default();
            json!({ "is": "update", "ok": list.is_some(), "version": found.0, "url": found.1 })
        });
    }
    fn tell_update(&self) {
        let v = sites(|s| json!({ "state": s.update.0, "version": s.update.1 }));
        self.tell_settings("update", v);
    }
    fn install_update(&self) {
        let (_, version, url) = sites(|s| s.update.clone());
        if !url.is_empty() {
            order(json!({ "do": "install", "url": url, "version": version }));
        }
    }

    // Settings
    fn tell(&self, id: u64, name: &str, v: Value) {
        if let Some(b) = self.tabs.iter().find(|x| x.saved.id == id).and_then(|x| x.browser.as_ref()) {
            bridge::send(b, &json!({ name: v }));
        }
    }
    fn tell_settings(&self, name: &str, v: Value) {
        for x in self.tabs.iter().filter(|x| x.saved.url == "nav:settings") {
            self.tell(x.saved.id, name, v.clone());
        }
    }
    /// What the settings page shows more than on Linux.
    pub(super) fn phone_settings(&self) -> Value {
        let size = |(from, to, size): (String, String, u64)| json!({ "from": from, "to": to, "size": size });
        json!({
            "translations": translate::installed().into_iter().map(size).collect::<Vec<_>>(),
            "update": sites(|s| json!({ "state": s.update.0, "version": s.update.1 })),
        })
    }
    /// Behind the new tab page.
    pub(super) fn home_look(&self) -> Value {
        let chosen = &self.session.settings.home_background;
        let file = store::profile_dir().join(store::HOME_PICTURE);
        if chosen == "picture" && file.is_file() {
            // Another name for another picture.
            let time = fs::metadata(file).and_then(|m| m.modified()).ok();
            let time = time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            return json!({ "background": format!("/home.jpg?{time}"), "backgroundDark": true });
        }
        colors::parse(chosen)
            .map_or(json!({}), |c| json!({ "background": chosen, "backgroundDark": colors::is_dark(c) }))
    }
    fn set_home_background(&mut self, v: &str) {
        let is_picture = v == "picture";
        if !is_picture {
            let _ = fs::remove_file(store::profile_dir().join(store::HOME_PICTURE));
        }
        self.session.settings.home_background =
            if is_picture || colors::parse(v).is_some() { v.into() } else { String::new() };
        // Pages that are open show it once they are written again.
        for x in self.tabs.iter().filter(|x| x.saved.url.is_empty()) {
            if let Some(b) = &x.browser {
                bridge::open(b, &bridge::address("home"));
            }
        }
        self.save_soon();
    }
    /// Messages of the pages of Lys that Linux does not know. Returns whether it was one of them.
    pub(super) fn phone_message(&mut self, id: u64, page: &str, key: &str, v: &Value) -> bool {
        if page != "settings" {
            return false;
        }
        if self.password_message(id, key, v) {
            self.save_soon();
            return true;
        }
        let (text, on) = (v.as_str().unwrap_or("").to_string(), v.as_bool().unwrap_or(false));
        let here = self.session.main.space;
        let s = &mut self.session.settings;
        let mut follow = false;
        match key {
            "passwords" => s.passwords = on,
            "permissions" => self.send_permissions(id),
            "set_permission" => {
                let name = v["kind"].as_u64().and_then(|k| KINDS.get(k as usize)).map_or("", |k| k.0);
                let origin = v["origin"].as_str().unwrap_or("");
                sites(|s| {
                    let Some(of) = s.permissions.get_mut(origin) else { return };
                    match v["allow"].as_bool() {
                        Some(yes) => drop(of.insert(name.into(), yes)),
                        None => drop(of.remove(name)),
                    }
                    if of.is_empty() {
                        s.permissions.remove(origin);
                    }
                });
                save_permissions();
                self.send_permissions(id);
            }
            "player_button" => {
                (s.player_button, follow) = (on, true);
                self.apply_player();
            }
            "player_replace" => {
                s.player_replace = text;
                self.apply_player();
            }
            "player_site" => {
                let h = v["host"].as_str().unwrap_or("").to_string();
                match v["allow"].as_bool() {
                    Some(x) => drop(s.player_sites.insert(h, x)),
                    None => drop(s.player_sites.remove(&h)),
                }
                self.apply_player();
            }
            "player_look" => self.change_look(Some(v.clone())),
            "auto_float" => (s.auto_float, follow) = (on, true),
            "block_autoplay" => (s.block_autoplay, follow) = (on, true),
            "fingerprint" => (s.fingerprint, follow) = (on, true),
            "other_cookies" => (s.other_cookies, follow) = (text, true),
            "https_only" => (s.https_only, follow) = (on, true),
            "reset_zoom" => {
                s.zooms.remove(&text);
                self.settle_all();
            }
            "force_dark" => {
                s.force_dark = on;
                self.settle_all();
            }
            "darken_site" => {
                s.light_sites.retain(|h| *h != text);
                self.settle_all();
            }
            "remove_language" => {
                if let Some((from, to)) = text.split_once('_') {
                    translate::remove(from, to);
                }
            }
            "close_after" => s.close_after = v.as_u64().unwrap_or(0),
            "updates" => s.updates = on,
            "check_update" => self.check_update(),
            "update_now" => self.install_update(),
            "home_background" => self.set_home_background(&text),
            "pick_home_picture" => order(json!({ "do": "pick", "what": "picture", "kind": "image/*" })),
            "home_preview" => {
                if let Some(url) = self.home_look()["background"].as_str() {
                    self.tell(id, "home_preview", url.into());
                }
            }
            "colors" => {
                let hues: Vec<f32> = serde_json::from_value(v.clone()).unwrap_or_default();
                self.session.spaces[here].colors = hues.into_iter().take(4).map(|h| h.clamp(0.0, 360.0)).collect();
                self.repaint();
            }
            "separate" => {
                self.session.spaces[here].separate = on;
                // Pages that are open belong to the other accounts.
                let all = self.tabs.iter().filter(|x| x.saved.space == here && store::is_web(&x.saved.url));
                let all: Vec<u64> = all.filter(|x| !x.private && !x.saved.pinned).map(|x| x.saved.id).collect();
                all.into_iter().for_each(|id| self.put_to_rest(id, false));
            }
            "locked" => {
                let what = format!("lock{}", on as u8);
                order(json!({ "do": "verify", "what": what, "title": t("space_lock") }));
            }
            "add_site" => {
                if let Some(u) = store::parse_address(&text) {
                    let h = host(&u).to_string();
                    self.session.spaces.iter_mut().for_each(|s| s.sites.retain(|x| *x != h));
                    self.session.spaces[here].sites.push(h);
                }
                self.tell(id, "sites", json!(self.session.spaces[here].sites));
            }
            "remove_site" => self.session.spaces[here].sites.retain(|x| *x != text),
            _ => return false,
        }
        if follow {
            self.follow_privacy(false);
        }
        self.save_soon();
        true
    }

    /// Events that only Android has. Returns whether it was one of them.
    pub(super) fn phone_event(&mut self, v: &Value) -> bool {
        let page = v["page"].as_i64().unwrap_or(0) as Page;
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        match text("is") {
            "site" => self.site_said(page, text("text")),
            "translator" => self.translator_said(text("text")),
            "moved" => self.moved(page),
            "loaded" => self.loaded(page),
            "tool" => self.tool(text("name")),
            "zoom" => self.zoom(v["by"].as_i64().unwrap_or(0)),
            "answer" => {
                let yes = v["yes"].as_bool().unwrap_or(false);
                if !self.answer_question(yes) {
                    post(Event::Command(Command::Answer(yes)));
                }
            }
            "dismiss" => {
                if let Some((_, Question::Update(version))) = sites(|s| s.question.take()) {
                    self.session.settings.update_closed = version;
                }
                self.refresh_strip();
            }
            "fill" => self.fill(page, v["at"].as_u64().unwrap_or(u64::MAX) as usize),
            "result" => match (text("name"), text("value")) {
                ("reader", "none") => say("no_article"),
                ("player", "none") => say("no_video"),
                ("language", language) => self.language_found(page, language),
                _ => {}
            },
            "missing" | "received" => {
                let (from, to, why) = (text("from").to_string(), text("to").to_string(), text("why"));
                sites(|s| s.is_receiving = false);
                if !why.is_empty() {
                    say(why);
                } else if text("is") == "received" {
                    self.translate(page, from, to);
                } else {
                    let files = std::mem::take(&mut *MISSING.lock().unwrap_or_else(|e| e.into_inner()));
                    sites(|s| s.missing = files);
                    self.put(page, Question::Language(from, to, v["size"].as_u64().unwrap_or(0)));
                }
            }
            "verified" => self.verified(text("what"), v["ok"].as_bool()),
            "unlock" => self.unlock_space(self.session.main.space),
            // The app is out of sight.
            "hidden" => {
                sites(|s| (s.unlocked, s.open_spaces) = (None, HashSet::new()));
                self.side_changed();
            }
            "file" if text("what") == "passwords" => {
                let added = sites(|s| {
                    let n = passwords::import(&mut s.logins, text("text"))?;
                    (n == 0 || passwords::save(&s.logins)).then_some(n)
                });
                self.tell_settings("passwords_added", json!(added));
                self.send_logins();
            }
            "file" => {
                let ok = v["ok"].as_bool().unwrap_or(false);
                if ok {
                    self.set_home_background("picture");
                }
                self.tell_settings("home_background", if ok { "picture".into() } else { Value::Null });
                if let Some(url) = self.home_look()["background"].as_str() {
                    self.tell_settings("home_preview", url.into());
                }
            }
            "check_update" if self.session.settings.updates => self.check_update(),
            "update" => {
                let (version, url) = (text("version").to_string(), text("url").to_string());
                let state = match (v["ok"].as_bool(), version.is_empty()) {
                    (Some(true), true) => "latest",
                    (Some(true), false) => "ready",
                    _ => "failed",
                };
                sites(|s| s.update = (state, version.clone(), url));
                self.tell_update();
                // Once for each version.
                if state == "ready" && self.session.settings.update_closed != version {
                    let page = self.active_tab().map_or(0, |x| x.page);
                    if sites(|s| s.question.is_none()) {
                        self.put(page, Question::Update(version));
                    }
                }
            }
            _ => return false,
        }
        true
    }
    /// What the menu of the app has to know about the page.
    pub(super) fn about_page(&self, x: &Tab) -> Value {
        let (page, h) = (x.page, host(&x.saved.url));
        let s = &self.session.settings;
        json!({
            "video": s.player_button && sites(|s| s.videos.contains(&page)),
            "translated": sites(|s| s.translations.contains_key(&page)),
            "accounts": !self.logins_for(page).is_empty(),
            "darkens": s.force_dark && self.is_dark(), "light": s.light_sites.iter().any(|l| l == h),
        })
    }
    /// Colors behind the bars, from one corner to the other.
    pub(super) fn ground(&self) -> Vec<Color> {
        let s = self.space();
        colors::ground(s.hue, &s.colors, s.intensity, self.is_dark())
    }
}
/// Files that a thread has found missing, on their way to `Sites`.
static MISSING: std::sync::Mutex<Vec<translate::Missing>> = std::sync::Mutex::new(vec![]);
fn save_permissions() {
    let bytes = sites(|s| serde_json::to_vec(&s.permissions).ok());
    if let Some(b) = bytes {
        store::write(PERMISSIONS, &b);
    }
}
/// Cookies and accounts that a tab uses, by the name of a folder. Nothing for those that all share.
pub fn profile_of(space: Option<&Space>) -> String {
    space.filter(|s| s.separate).map_or(String::new(), |s| format!("space-{:x}", s.uid))
}
/// What a site asks for, when the user has already answered.
pub fn answer_now(origin: &str, names: &[&'static str], answer: Answer) -> Option<Answer> {
    match remembered(origin, names) {
        Some(yes) => {
            answer.give(yes);
            None
        }
        None => Some(answer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_newer_versions() {
        let release = |tag: &str, draft: bool| {
            json!({ "tag_name": tag, "draft": draft, "prerelease": false,
                "assets": [{ "name": "SHA256SUMS.txt" }, { "name": "lys.apk", "browser_download_url": format!("https://x/{tag}") }] })
        };
        let list = json!([
            release("v9.9.9", false),
            release("android-v90.1.0", false),
            release("android-v90.10.0", false),
            release("android-v99.0.0", true),
            release("android-v0.0.1", false)
        ]);
        assert_eq!(newer(&list), Some(("90.10.0".into(), "https://x/android-v90.10.0".into())));
        assert_eq!(newer(&json!([release("android-v0.0.1", false), release("v9.9.9", false)])), None);
        assert_eq!(newer(&json!({ "message": "no" })), None);
    }
    #[test]
    fn scripts_have_no_open_door() {
        let all = scripts(&Settings { fingerprint: true, block_autoplay: true, ..Default::default() });
        assert!(all.contains(crate::engine::port()));
        let left = all.find("chrome?.webview").map(|i| &all[i.saturating_sub(60)..i + 40]);
        assert_eq!(left, None);
    }
}
