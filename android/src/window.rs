//! What the app shows around the pages: the address, the search in the page and the strip where pages ask for
//! something. The app draws them from one description, that it gets each time something in it has changed.
use super::*;
use crate::engine::order;
use serde_json::{Value, json};

/// Pages that stay in memory. The others come back from their address, or from what the app kept of them.
const MAX_LIVE: usize = 6;
/// Lines under the address field.
const MAX_MATCHES: usize = 8;

thread_local! {
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static TYPED: RefCell<String> = RefCell::default();
    static WORDS: RefCell<String> = RefCell::default();
    /// Tabs in the order they were seen, the last one at the end.
    static SEEN: RefCell<Vec<u64>> = RefCell::default();
}
fn change() {
    CHANGED.set(true);
}
fn set_typed(text: String) {
    TYPED.set(text);
}
pub fn set_words(text: String) {
    WORDS.set(text);
}

pub(super) struct Parts {
    finding: bool,
    /// What the search found.
    count: String,
}
impl Parts {
    pub fn hold(&self, _v: &BrowserView) {}
    pub fn let_go(&self, v: &BrowserView) {
        order(json!({ "do": "drop", "page": v.0 }));
    }
}

fn argb(c: Color) -> i64 {
    let part = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as i64;
    part(c.a) << 24 | part(c.r) << 16 | part(c.g) << 8 | part(c.b)
}
fn over(top: Color, under: Color) -> Color {
    let mix = |a: f32, b: f32| a * top.a + b * (1.0 - top.a);
    Color { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1.0 }
}

/// All that the app shows, when it is not the same as before.
pub fn changed() -> Option<Value> {
    CHANGED.take().then(|| APP.with_borrow(|a| a.as_ref().map(App::state)))?
}
/// Events that only Android has.
pub fn receive(v: &Value) {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    APP.with_borrow_mut(|a| {
        let Some(a) = a else { return };
        match v["is"].as_str().unwrap_or_default() {
            // What the user has written, where it belongs.
            "typed" => match a.destination(&text("text")) {
                Some(url) if store::is_web(&url) && a.send_home(&url) => {}
                _ => {
                    set_typed(text("text"));
                    engine::post(Event::AddressTyped);
                }
            },
            "private" => {
                let id = a.add_tab("", false);
                a.show_as(id, true);
            }
            "outside" if store::is_web(&text("url")) && a.send_home(&text("url")) => {}
            "outside" if store::is_web(&text("url")) => {
                let id = a.add_tab(&text("url"), false);
                a.show_as(id, false);
            }
            "dark" => {
                desktop::set_dark(v["dark"].as_bool().unwrap_or(true));
                a.system_dark = desktop::prefers_dark();
                a.refresh_theme();
            }
            // A page that did not open is not a visit.
            "failed" => {
                let url = text("url");
                if let Some(x) = a.page(v["page"].as_i64().unwrap_or(0) as Page) {
                    x.saved.title.clear();
                }
                a.history.retain_mut(|x| {
                    let is_it = x.url == url;
                    x.count -= (is_it && x.count > 1) as u32;
                    !is_it || x.count > 1 || !x.title.is_empty()
                });
                a.side_changed();
            }
            "later" => {
                if let Some(id) = a.active_tab().map(|x| x.saved.id) {
                    a.side_message("later", &json!(id));
                }
            }
            "unread" => {
                let url = a.active_tab().map(|x| x.saved.url.clone()).unwrap_or_default();
                a.reading.retain(|x| x.url != url);
                a.reading_changed();
            }
            // Closes the tab, and goes back to the one that was there before it.
            "leave" => {
                let (id, here) = (a.active, a.visible());
                let before = |s: &Vec<u64>| s.iter().rev().find(|x| **x != id && here.contains(x)).copied();
                if let Some(last) = SEEN.with_borrow(before) {
                    a.show(last);
                }
                a.close(id);
            }
            // The system needs memory.
            "narrow" => a.rest(1),
            _ => drop(a.phone_event(v)),
        }
        change();
    });
}
/// What the address field offers: where the text leads, then the pages that the user knows.
pub fn matches(typed: &str) -> Value {
    APP.with_borrow(|a| a.as_ref().map(|a| a.matches(typed)).unwrap_or_default())
}

impl App {
    fn state(&self) -> Value {
        let s = &self.session.settings;
        let t = &self.theme;
        let mut state = json!({
            "colors": {
                "base": argb(t.base), "field": argb(over(t.field, t.base)), "raised": argb(over(t.raised, t.base)),
                "ink": argb(t.ink), "muted": argb(over(t.muted, t.base)), "accent": argb(t.accent),
            },
            "dark": self.is_dark(), "rtl": crate::i18n::is_rtl(),
            "tabs": self.visible().len(), "space": self.space().name, "web": false,
        });
        let (Some(x), Some(o)) = (self.active_tab(), state.as_object_mut()) else { return state };
        let (url, is_web) = (&x.saved.url, store::is_web(&x.saved.url));
        let allowed = s.allowed_sites.iter().any(|h| h == store::host(url));
        let named = |name: &str, value: Value| (name.to_string(), value);
        o.extend([
            named("page", json!(x.browser.as_ref().map(|b| b.0))),
            named("web", is_web.into()),
            named("own", json!(if is_web { None } else { own_page(url).or(Some("home")) })),
            named("private", x.private.into()),
            named("title", x.label().into()),
            named("address", if is_web { url.as_str() } else { "" }.into()),
            named("shown", if is_web { store::display_url(url) } else { "" }.into()),
            named("site", store::host(url).into()),
            named("loading", x.loading.into()),
            named("back", x.back.into()),
            named("forward", x.forward.into()),
            named("star", self.favorites.iter().any(|f| f.url == *url).into()),
            named("later", self.reading.iter().any(|r| r.url == *url).into()),
            named("blocked", x.blocked.into()),
            named("blocking", (s.blocker && !allowed).into()),
            named("strip", self.strip(x)),
            named("about", if is_web { self.about_page(x) } else { Value::Null }),
            named("locked", self.is_locked(self.session.main.space).into()),
            named("ground", self.ground().into_iter().map(argb).collect::<Vec<_>>().into()),
            named("find", self.parts.as_ref().filter(|p| p.finding).map_or(Value::Null, |p| p.count.as_str().into())),
        ]);
        state
    }
    /// What the active page asks for, or that it stopped working.
    fn strip(&self, x: &Tab) -> Value {
        if x.crashed {
            return json!({ "text": t("error_crash"), "yes": t("error_again"), "no": t("close") });
        }
        let Some(a) = self.asks.iter().find(|a| a.page == x.page) else { return self.question(x.page) };
        let names: Vec<String> = a.names.iter().map(|n| t(n)).collect();
        let what = t("asks_for").replace("{0}", &names.join(", "));
        json!({ "text": format!("{} \u{2013} {what}", store::host(&a.origin)), "yes": t("allow"), "no": t("block") })
    }
    fn matches(&self, typed: &str) -> Value {
        let typed = typed.trim();
        let mut v: Vec<Value> = vec![];
        let line = |kind: &str, title: &str, url: &str| json!({ "kind": kind, "title": title, "url": url });
        if !typed.is_empty() {
            if let Some(answer) = crate::calculator::answer(typed, crate::i18n::decimal_comma()) {
                v.push(line("answer", &answer, ""));
            }
            if let Some((_, url)) = crate::links::complete(typed, &self.history, &self.favorites) {
                v.push(line("page", store::display_url(&url), &url));
            }
            match store::parse_address(typed) {
                Some(url) => v.push(line("page", typed, &url)),
                None => v.push(line("search", typed, &self.destination(typed).unwrap_or_default())),
            }
        }
        let words: Vec<String> = typed.split_whitespace().map(crate::links::fold).collect();
        let fits = |title: &str, url: &str| {
            let text = format!("{} {}", crate::links::fold(title), url.to_lowercase());
            words.iter().all(|w| text.contains(w))
        };
        let favorites = self.favorites.iter().map(|f| ("favorite", &f.title, &f.url));
        let mut history: Vec<&Visit> = self.history.iter().collect();
        history.sort_by_key(|x| std::cmp::Reverse((x.count, x.time)));
        let history = history.into_iter().map(|x| ("history", &x.title, &x.url));
        for (kind, title, url) in favorites.chain(history).filter(|x| fits(x.1, x.2)) {
            if v.len() >= MAX_MATCHES {
                break;
            }
            if !v.iter().any(|x| x["url"] == url.as_str()) {
                v.push(line(kind, if title.is_empty() { store::display_url(url) } else { title }, url));
            }
        }
        v.into()
    }
    /// Shows a tab that was just made.
    fn show_as(&mut self, id: u64, private: bool) {
        if let Some(x) = self.tab(id) {
            x.private = private;
        }
        self.show(id);
    }
    /// Takes the pages that were not seen for the longest time out of the memory.
    fn rest(&mut self, most: usize) {
        let active = self.active;
        let mut live: Vec<(u64, u64)> = self
            .tabs
            .iter()
            // A private page leaves nothing to come back from.
            .filter(|x| x.view.is_some() && x.saved.id != active && !x.private)
            .map(|x| (x.saved.used, x.saved.id))
            .collect();
        live.sort_unstable();
        let extra = (live.len() + 1).saturating_sub(most);
        live.into_iter().take(extra).for_each(|(_, id)| self.put_to_rest(id, true));
        self.side_changed();
    }
    /// `keep` lets the page come back as it was.
    pub(super) fn put_to_rest(&mut self, id: u64, keep: bool) {
        let Some(x) = self.tab(id).filter(|x| x.view.is_some()) else { return };
        let page = x.page;
        (x.view, x.browser, x.page, x.loading, x.crashed) = (None, None, 0, false, false);
        self.refuse_asks(page);
        order(json!({ "do": if keep { "rest" } else { "drop" }, "page": page }));
    }

    // The same names as on Linux
    pub(super) fn open_window(&mut self) {
        self.parts = Some(Parts { finding: false, count: String::new() });
        SEEN.take();
        self.clear_old();
        self.open_sites();
        self.label_parts();
        engine::prepare_lists(&self.session.settings);
        self.side.view = engine::create_page(tabs::SIDE, &bridge::address("sidebar"), false, None);
        let restore = self.session.settings.startup != "new";
        let keep = |x: &SavedTab| restore || x.pinned || x.kept || x.folder != 0;
        self.tabs = std::mem::take(&mut self.session.main.tabs).into_iter().filter(keep).map(Tab::new).collect();
        let asked = engine::asked_addresses();
        for url in &asked {
            self.active = self.add_tab(url, false);
        }
        let v = self.visible();
        let id = if v.contains(&self.active) && (restore || !asked.is_empty()) {
            self.active
        } else {
            let home = store::parse_address(&self.session.settings.home_page).unwrap_or_default();
            self.add_tab(&home, false)
        };
        self.show(id);
        change();
    }
    /// An app never knows when it closes, so what had to go away then goes now.
    fn clear_old(&mut self) {
        let clear = self.session.settings.clear_on_close.clone();
        let on = |kind: &str| clear.iter().any(|k| k == kind);
        if on("history") {
            self.history.clear();
        }
        if on("downloads") {
            self.downloads.clear();
        }
        if on("cookies") {
            order(json!({ "do": "clear_sites", "all": true, "origins": [] }));
        }
        if on("cache") {
            engine::clear_cache();
        }
    }
    pub(super) fn set_keys(&self, _on: bool) {}
    pub(super) fn label_parts(&self) {
        order(json!({ "do": "strings" }));
        // The player has texts too.
        engine::follow(&self.session.settings);
        change();
    }
    pub(super) fn place_side(&self) {}
    pub(super) fn show_parts(&self) {
        change();
    }
    pub(super) fn repaint(&self) {
        self.settle_all();
        change();
    }
    pub(super) fn paint(&self) {
        change();
    }
    pub(super) fn paint_pages(&self) {
        change();
    }
    pub(super) fn refresh_bar(&self) {
        change();
    }
    pub(super) fn refresh_star(&self) {
        change();
    }
    pub(super) fn refresh_blocked(&self) {
        change();
    }
    pub(super) fn refresh_strip(&self) {
        change();
    }
    pub(super) fn refresh_address(&self) {
        // It also follows the search engine of the space.
        let s = &self.session.settings;
        let named = |name: &str| s.engines.iter().find(|e| e.name == name);
        let private = self.active_tab().is_some_and(|x| x.private);
        let engine = named(&self.space().search_engine).or(named(&s.search_engine));
        engine::set_engine(engine.filter(|_| s.suggestions && !private).cloned());
        change();
    }
    pub(super) fn focus_address(&self) {
        order(json!({ "do": "write_address" }));
    }
    pub(super) fn focus_active(&self) {}
    pub(super) fn focus_page(&self) {}
    pub(super) fn focus_side(&self) {
        order(json!({ "do": "focus_side" }));
    }
    pub(super) fn is_typing(&self) -> bool {
        false
    }
    pub(super) fn typed(&self) -> String {
        TYPED.take()
    }
    pub(super) fn copy(&self, text: &str) {
        order(json!({ "do": "copy", "text": text }));
    }
    pub(super) fn lay_out_pages(&mut self) {
        let id = self.active;
        SEEN.with_borrow_mut(|s| {
            s.retain(|x| *x != id);
            s.push(id);
        });
        self.rest(MAX_LIVE);
    }
    pub(super) fn come_forward(&self) {}
    /// The app fills the screen by itself when a page asks.
    pub(super) fn fill_screen(&self, _on: Option<bool>) {}
    pub(super) fn keep_place(&mut self) {}
    pub(super) fn window_gone(&mut self) {}
    pub(super) fn side_gone(&mut self) {}
    pub(super) fn leave_when_idle(&self) {}
    pub(super) fn close_when_ready(&self) {}
    pub(super) fn close_window(&mut self) {
        self.save();
    }
    /// Starts the app again, which then reads what is on the disk.
    pub(super) fn restart(&mut self) {
        self.save();
        order(json!({ "do": "restart" }));
    }

    fn search(&mut self, what: Value) {
        if let Some(x) = self.active_tab() {
            order(json!({ "do": "find", "page": x.page, "words": what }));
        }
    }
    pub(super) fn open_find(&mut self) {
        if let Some(p) = &mut self.parts {
            (p.finding, p.count) = (true, String::new());
        }
        change();
    }
    /// `next` goes on with the same words.
    pub(super) fn find(&mut self, forward: bool, next: bool) {
        if next {
            self.search(forward.into());
        } else {
            let words = WORDS.with_borrow(Clone::clone);
            if words.is_empty() {
                self.count("".into());
            }
            self.search(words.into());
        }
    }
    fn count(&mut self, text: String) {
        if let Some(p) = &mut self.parts {
            p.count = text;
        }
        change();
    }
    pub(super) fn found(&mut self, at: i32, count: i32) {
        self.count(match count {
            0 if WORDS.with_borrow(String::is_empty) => String::new(),
            0 => t("no_results"),
            _ => t("find_count").replace("{0}", &at.max(1).to_string()).replace("{1}", &count.to_string()),
        });
    }
    pub(super) fn close_find(&mut self) {
        if self.parts.as_ref().is_some_and(|p| p.finding) {
            if let Some(p) = &mut self.parts {
                p.finding = false;
            }
            WORDS.take();
            self.search("".into());
            change();
        }
    }
}
