//! Tabs, the folders that hold them and the spaces that hold both, and what the sidebar shows of them.
use super::*;
use serde_json::{Value, json};

/// Closed tabs that can come back.
const MAX_CLOSED: usize = 100;
pub(super) const MAX_SPACES: usize = 12;
/// Same signs as on Windows.
pub(super) const SPACE_ICONS: [&str; 10] = [
    "\u{E80F}", "\u{E821}", "\u{E8B7}", "\u{EB51}", "\u{E7FC}", "\u{E8D6}", "\u{E7BE}", "\u{E943}", "\u{E7BF}",
    "\u{E774}",
];
/// Tab number of the sidebar, which is a page too.
pub(super) const SIDE: u64 = u64::MAX;

pub(super) fn default_space(i: usize) -> Space {
    Space {
        name: if i == 0 { t("personal") } else { format!("{} {}", t("space"), i + 1) },
        icon: i % SPACE_ICONS.len(),
        hue: (colors::DEFAULT_HUE + i as f32 * 105.0) % 360.0,
        uid: store::new_uid(),
        ..Default::default()
    }
}
/// Where something is after the space at `from` went to `to`.
fn moved(at: usize, from: usize, to: usize) -> usize {
    if at == from {
        to
    } else if from < at && at <= to {
        at - 1
    } else if to <= at && at < from {
        at + 1
    } else {
        at
    }
}

impl App {
    pub(super) fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|x| x.saved.id == id)
    }
    pub(super) fn page(&mut self, page: Page) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|x| x.page == page && page != 0)
    }
    pub(super) fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|x| x.saved.id == self.active)
    }
    pub(super) fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }
    pub(super) fn space(&self) -> &Space {
        &self.session.spaces[self.session.main.space]
    }
    /// Folders right inside another one, or at the top for zero.
    fn folders_in(&self, parent: u64) -> impl Iterator<Item = &Folder> {
        let all = &self.session.main.folders;
        let here = self.session.main.space;
        // A folder whose own folder is gone is at the top.
        all.iter().filter(move |f| {
            let is_top = f.parent == 0 || !all.iter().any(|g| g.id == f.parent);
            f.space == here && if parent == 0 { is_top } else { f.parent == parent }
        })
    }
    fn list_folder(&self, f: &Folder, depth: usize, into: &mut Vec<u64>) {
        if !f.closed && depth < 16 {
            self.folders_in(f.id).for_each(|g| self.list_folder(g, depth + 1, into));
        }
        let inside = self.tabs.iter().filter(|x| x.saved.folder == f.id && !x.saved.pinned);
        into.extend(inside.map(|x| x.saved.id).filter(|id| !f.closed || *id == self.active));
    }
    /// Tabs of the current space, in the order of the sidebar. The essentials show in every space.
    pub(super) fn visible(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self.tabs.iter().filter(|x| x.saved.pinned).map(|x| x.saved.id).collect();
        self.folders_in(0).for_each(|f| self.list_folder(f, 0, &mut v));
        let space = self.session.main.space;
        for kept in [true, false] {
            let loose = |x: &&Tab| {
                let s = &x.saved;
                !s.pinned && s.space == space && s.kept == kept && s.folder == 0
            };
            v.extend(self.tabs.iter().filter(loose).map(|x| x.saved.id));
        }
        v
    }
    /// `beside` puts it after the active tab instead of the end.
    pub(super) fn add_tab(&mut self, url: &str, beside: bool) -> u64 {
        let id = self.new_id();
        let space = self.session.main.space;
        let url = public_url(url);
        let saved = SavedTab { id, uid: store::new_uid(), url, space, used: store::now(), ..Default::default() };
        let at = self.tabs.iter().position(|x| x.saved.id == self.active && beside).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, Tab::new(saved));
        self.side_changed();
        id
    }
    pub(super) fn close(&mut self, id: u64) {
        let Some(x) = self.tab(id) else { return };
        // The page can ask the user first. The tab goes with `Event::Closed`.
        match x.browser.as_ref().and_then(|b| b.host()) {
            Some(h) => h.close_browser(0),
            None => self.remove(id),
        }
    }
    pub(super) fn remove(&mut self, id: u64) {
        let before = self.visible();
        let at = before.iter().position(|x| *x == id).unwrap_or(0);
        self.drop_view(id);
        let Some(i) = self.tabs.iter().position(|x| x.saved.id == id) else { return };
        let gone = self.tabs.remove(i);
        if store::is_web(&gone.saved.url) && !gone.private {
            self.closed.push(gone.saved);
            let extra = self.closed.len().saturating_sub(MAX_CLOSED);
            self.closed.drain(..extra);
        }
        if self.active == id {
            self.show_near(at);
        }
        self.side_changed();
        self.save_soon();
    }
    /// Shows what took a place of the list, or a new tab when nothing is left.
    fn show_near(&mut self, at: usize) {
        let v = self.visible();
        let next = v.get(at).or(v.last()).copied();
        let next = next.unwrap_or_else(|| self.add_tab("", false));
        self.show(next);
    }
    pub(super) fn reopen(&mut self) {
        let Some(mut s) = self.closed.pop() else { return };
        s.id = self.new_id();
        let id = s.id;
        // Its space or its folder can be gone.
        if !s.pinned && s.space != self.session.main.space {
            match s.space < self.session.spaces.len() {
                true => self.enter_space(s.space),
                false => s.space = self.session.main.space,
            }
        }
        if !self.session.main.folders.iter().any(|f| f.id == s.folder) {
            s.folder = 0;
        }
        self.tabs.push(Tab::new(s));
        self.show(id);
    }
    /// Moves the active tab among those of its part.
    pub(super) fn step_tab(&mut self, forward: bool) {
        let part = |x: &Tab| (x.saved.pinned, x.saved.kept, x.saved.folder);
        let Some(i) = self.tabs.iter().position(|x| x.saved.id == self.active) else { return };
        let (mine, space) = (part(&self.tabs[i]), self.tabs[i].saved.space);
        let same = |x: &Tab| part(x) == mine && (mine.0 || x.saved.space == space);
        let other = if forward {
            (i + 1..self.tabs.len()).find(|j| same(&self.tabs[*j]))
        } else {
            (0..i).rev().find(|j| same(&self.tabs[*j]))
        };
        if let Some(j) = other {
            self.tabs.swap(i, j);
            self.arranged();
        }
    }
    fn arranged(&mut self) {
        self.side_changed();
        self.save_soon();
    }

    // Folders
    fn folder(&mut self, id: u64) -> Option<&mut Folder> {
        self.session.main.folders.iter_mut().find(|f| f.id == id)
    }
    fn new_folder(&mut self) -> u64 {
        let (id, space) = (self.new_id(), self.session.main.space);
        let folder = Folder { id, uid: store::new_uid(), name: t("folder"), space, ..Default::default() };
        self.session.main.folders.push(folder);
        self.ask_name(format!("folder{id}"));
        id
    }
    /// Puts a tab in a folder, or out of it with zero.
    fn put_into(&mut self, id: u64, folder: u64) {
        let space = self.session.main.folders.iter().find(|f| f.id == folder).map(|f| f.space);
        if folder != 0 && space.is_none() {
            return;
        }
        if let Some(x) = self.tab(id) {
            x.saved.folder = folder;
            x.saved.pinned &= folder == 0;
            x.keep(folder != 0 || x.saved.kept);
            x.saved.space = space.unwrap_or(x.saved.space);
        }
    }
    /// The folder and those inside it.
    fn family(&self, id: u64) -> Vec<u64> {
        let mut v = vec![id];
        let mut i = 0;
        while let Some(parent) = v.get(i).copied() {
            let inside = self.session.main.folders.iter().filter(|f| f.parent == parent).map(|f| f.id);
            let inside: Vec<u64> = inside.filter(|f| !v.contains(f)).collect();
            v.extend(inside);
            i += 1;
        }
        v
    }

    // Spaces
    /// Goes to a space without choosing what it shows.
    fn enter_space(&mut self, i: usize) {
        let (now, active) = (self.session.main.space, self.active);
        let recent = &mut self.session.main.recent;
        recent.resize(self.session.spaces.len().max(now + 1), 0);
        recent[now] = active;
        self.session.main.space = i;
        self.space_changed();
    }
    /// Follows the name, the sign or the colors of the space.
    pub(super) fn space_changed(&mut self) {
        self.refresh_theme();
        self.arranged();
    }
    pub(super) fn go_to_space(&mut self, i: usize) {
        if i >= self.session.spaces.len() || i == self.session.main.space {
            return;
        }
        #[cfg(phone)]
        if self.is_locked(i) {
            return self.unlock_space(i);
        }
        self.enter_space(i);
        let last = self.session.main.recent.get(i).copied().unwrap_or(0);
        let v = self.visible();
        let own = |id: &&u64| self.tabs.iter().any(|x| x.saved.id == **id && !x.saved.pinned);
        let id = v.iter().find(|x| **x == last).or(v.iter().find(own)).copied();
        let id = id.unwrap_or_else(|| self.add_tab("", false));
        self.show(id);
    }
    pub(super) fn next_space(&mut self, forward: bool) {
        let n = self.session.spaces.len();
        self.go_to_space((self.session.main.space + if forward { 1 } else { n - 1 }) % n);
    }
    pub(super) fn new_space(&mut self) {
        let i = self.session.spaces.len();
        if i < MAX_SPACES {
            self.session.spaces.push(default_space(i));
            self.go_to_space(i);
            self.ask_name(format!("space{i}"));
        }
    }
    /// Gives the number of its new space to all that knows the old one.
    fn renumber(&mut self, new: impl Fn(usize) -> usize) {
        for x in &mut self.tabs {
            x.saved.space = new(x.saved.space);
        }
        let windows = std::iter::once(&mut self.session.main).chain(&mut self.session.more_windows);
        for w in windows {
            w.tabs.iter_mut().for_each(|x| x.space = new(x.space));
            w.folders.iter_mut().for_each(|f| f.space = new(f.space));
            w.space = new(w.space);
        }
        self.closed.iter_mut().for_each(|x| x.space = new(x.space));
    }
    fn move_space(&mut self, from: usize, to: usize) {
        let n = self.session.spaces.len();
        if from >= n || to >= n {
            return;
        }
        let x = self.session.spaces.remove(from);
        self.session.spaces.insert(to, x);
        let recent = &mut self.session.main.recent;
        recent.resize(n, 0);
        let x = recent.remove(from);
        recent.insert(to, x);
        self.renumber(|i| moved(i, from, to));
        self.arranged();
    }
    fn delete_space(&mut self, i: usize) {
        let n = self.session.spaces.len();
        if n < 2 || i >= n {
            return;
        }
        if self.session.main.space == i {
            self.go_to_space(if i > 0 { i - 1 } else { 1 });
        }
        self.session.main.folders.retain(|f| f.space != i);
        let ids: Vec<u64> =
            self.tabs.iter().filter(|x| x.saved.space == i && !x.saved.pinned).map(|x| x.saved.id).collect();
        for id in &ids {
            if let Some(x) = self.tab(*id) {
                x.saved.folder = 0;
            }
        }
        self.session.spaces.remove(i);
        if i < self.session.main.recent.len() {
            self.session.main.recent.remove(i);
        }
        // A page that refuses to close is then in the space beside.
        self.renumber(|s| if s > i || s == i && i == n - 1 { s - 1 } else { s });
        ids.into_iter().for_each(|id| self.close(id));
        self.arranged();
    }

    /// What the sidebar asks for.
    pub(super) fn side_message(&mut self, key: &str, v: &Value) {
        let number = v.as_u64().unwrap_or(0);
        let part = |k: &str| v[k].as_u64().unwrap_or(0);
        let name = || v["name"].as_str().unwrap_or("").chars().take(60).collect::<String>();
        match key {
            "ready" => self.side_changed(),
            "named" => self.naming = false,
            "new" => self.run(Command::NewTab),
            "show" => self.show(number),
            "close" => self.close(number),
            "reopen" => self.reopen(),
            "page" => self.open_named(v.as_str().unwrap_or("")),
            "settings" => self.open_settings(v.as_str().unwrap_or("")),
            "close_others" | "close_below" => {
                let ids = self.visible();
                let from = if key == "close_below" { ids.iter().position(|x| *x == number) } else { Some(0) };
                let is_free = |id: &u64| {
                    self.tabs.iter().any(|x| {
                        let s = &x.saved;
                        s.id == *id && s.id != number && !s.pinned && !s.kept && s.folder == 0
                    })
                };
                let gone: Vec<u64> = ids.into_iter().skip(from.unwrap_or(usize::MAX)).filter(is_free).collect();
                gone.into_iter().for_each(|id| self.close(id));
            }
            "pin" => {
                if let Some(x) = self.tab(number) {
                    let on = !x.saved.pinned;
                    x.saved.pinned = on;
                    x.saved.folder = 0;
                    x.keep(false);
                }
                // Without its place in every space, it stays in this one.
                let space = self.session.main.space;
                if let Some(x) = self.tab(number) {
                    x.saved.space = space;
                }
                self.arranged();
            }
            "keep" => {
                if let Some(x) = self.tab(number) {
                    let on = !x.saved.kept;
                    x.saved.folder = 0;
                    x.keep(on);
                }
                self.arranged();
            }
            "rename" => {
                let name = name();
                if let Some(x) = self.tab(part("id")) {
                    x.saved.name = name;
                }
                self.refresh_bar();
                self.arranged();
            }
            "duplicate" => {
                let Some(i) = self.tabs.iter().position(|x| x.saved.id == number) else { return };
                let private = self.tabs[i].private;
                let mut s = SavedTab { pinned: false, ..self.tabs[i].saved.clone() };
                (s.id, s.uid, s.space) = (self.new_id(), store::new_uid(), self.session.main.space);
                let id = s.id;
                self.tabs.insert(i + 1, Tab { private, ..Tab::new(s) });
                self.show(id);
            }
            "later" => {
                let Some(s) = self.tab(number).map(|x| x.saved.clone()).filter(|s| store::is_web(&s.url)) else {
                    return;
                };
                self.reading.retain(|x| x.url != s.url);
                self.reading.insert(0, Reading { url: s.url, title: s.title, time: store::now(), read: false });
                self.reading_changed();
            }
            "new_folder" => {
                self.new_folder();
                self.arranged();
            }
            "folder_with" => {
                let folder = self.new_folder();
                self.put_into(number, folder);
                self.arranged();
            }
            "into" => {
                self.put_into(part("id"), part("folder"));
                self.arranged();
            }
            "new_in" => {
                let id = self.add_tab("", false);
                self.put_into(id, number);
                if let Some(f) = self.folder(number) {
                    f.closed = false;
                }
                self.show(id);
            }
            "fold" => {
                if let Some(f) = self.folder(number) {
                    f.closed ^= true;
                }
                self.arranged();
            }
            "rename_folder" => {
                let name = name();
                if let Some(f) = self.folder(part("id")).filter(|_| !name.is_empty()) {
                    f.name = name;
                }
                self.arranged();
            }
            "ungroup" => {
                let Some(parent) = self.folder(number).map(|f| f.parent) else { return };
                self.tabs.iter_mut().filter(|x| x.saved.folder == number).for_each(|x| x.saved.folder = parent);
                let folders = &mut self.session.main.folders;
                folders.retain(|f| f.id != number);
                folders.iter_mut().filter(|f| f.parent == number).for_each(|f| f.parent = parent);
                self.arranged();
            }
            "close_folder" => {
                let family = self.family(number);
                let inside = |x: &&Tab| family.contains(&x.saved.folder);
                let gone: Vec<u64> = self.tabs.iter().filter(inside).map(|x| x.saved.id).collect();
                self.session.main.folders.retain(|f| !family.contains(&f.id));
                for id in gone {
                    if let Some(x) = self.tab(id) {
                        x.saved.folder = 0;
                    }
                    self.close(id);
                }
                self.arranged();
            }
            "drop" => self.drop_tab(part("id"), part("before"), v["part"].as_str().unwrap_or(""), part("folder")),
            "space" => self.go_to_space(number as usize),
            "new_space" => self.new_space(),
            "rename_space" => {
                let name = name();
                if let Some(s) = self.session.spaces.get_mut(part("space") as usize).filter(|_| !name.is_empty()) {
                    s.name = name;
                }
                self.arranged();
            }
            "move_space" => self.move_space(part("from") as usize, part("to") as usize),
            "delete_space" => self.delete_space(number as usize),
            "to_space" => {
                let (id, space) = (part("id"), part("space") as usize);
                if space >= self.session.spaces.len() {
                    return;
                }
                let at = self.visible().iter().position(|x| *x == id).unwrap_or(0);
                if let Some(x) = self.tab(id) {
                    (x.saved.space, x.saved.folder, x.saved.pinned) = (space, 0, false);
                }
                if id == self.active {
                    self.show_near(at);
                }
                self.arranged();
            }
            _ => {}
        }
    }
    /// Puts a tab before another one, or at the end of a part of the list.
    fn drop_tab(&mut self, id: u64, before: u64, part: &str, folder: u64) {
        let Some(i) = self.tabs.iter().position(|x| x.saved.id == id) else { return };
        let mut x = self.tabs.remove(i);
        x.saved.pinned = part == "pinned";
        x.saved.space = self.session.main.space;
        x.saved.folder = if self.session.main.folders.iter().any(|f| f.id == folder) { folder } else { 0 };
        x.keep(part == "kept");
        let at = self.tabs.iter().position(|y| y.saved.id == before && before != 0).unwrap_or(self.tabs.len());
        self.tabs.insert(at, x);
        self.arranged();
    }

    /// Several changes in a row are shown at once.
    pub(super) fn side_changed(&mut self) {
        if !std::mem::replace(&mut self.side_due, true) {
            engine::post_later(Event::Side, Duration::from_millis(25));
        }
    }
    pub(super) fn send_side(&self, name: &str, value: Value) {
        if let Some(b) = &self.side.browser {
            bridge::send(b, &json!({ name: value }));
        }
    }
    /// Opens the field of the name of a new space or folder.
    fn ask_name(&mut self, what: String) {
        self.show_side();
        self.send_side("edit", what.into());
        self.naming = true;
        self.focus_side();
    }
    pub(super) fn show_side(&mut self) {
        self.side_due = false;
        let space = self.session.main.space;
        let known = |id: u64| self.session.main.folders.iter().any(|f| f.id == id);
        let tab = |x: &Tab| {
            let s = &x.saved;
            json!({
                "id": s.id, "url": s.url.chars().take(300).collect::<String>(), "label": x.label(), "icon": x.icon,
                "web": store::is_web(&s.url), "full": s.url, "pinned": s.pinned, "kept": s.kept,
                "folder": if known(s.folder) { s.folder } else { 0 }, "loading": x.loading, "awake": x.view.is_some(), "private": x.private,
            })
        };
        let folder = |f: &Folder| json!({ "id": f.id, "name": f.name, "parent": f.parent, "closed": f.closed });
        let sign = |s: &Space| json!({ "name": s.name, "icon": SPACE_ICONS[s.icon % SPACE_ICONS.len()] });
        #[cfg(phone)]
        let space = if self.is_locked(space) { usize::MAX } else { space };
        let here = |x: &&Tab| space != usize::MAX && (x.saved.pinned || x.saved.space == space);
        let state = json!({
            "tabs": self.tabs.iter().filter(here).map(tab).collect::<Value>(),
            "folders": self.session.main.folders.iter().filter(|f| f.space == space).map(folder).collect::<Value>(),
            "spaces": self.session.spaces.iter().map(sign).collect::<Value>(), "most": MAX_SPACES,
            "space": self.session.main.space, "active": self.active, "closed": !self.closed.is_empty(), "downloads": self.progress(),
        });
        self.send_side("state", state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spaces_keep_what_they_hold() {
        let names = |from, to| {
            let mut v = vec!['a', 'b', 'c', 'd'];
            let x = v.remove(from);
            v.insert(to, x);
            v
        };
        for (from, to) in [(0, 3), (3, 0), (1, 2), (2, 1), (2, 2)] {
            let v = names(from, to);
            for (i, c) in ['a', 'b', 'c', 'd'].into_iter().enumerate() {
                assert_eq!(v[moved(i, from, to)], c, "{from} {to}");
            }
        }
    }
    fn app() -> App {
        let tab = |id, kept, folder, space| SavedTab { id, kept, folder, space, ..Default::default() };
        let mut s = Session { spaces: vec![Space::default(), Space::default()], ..Default::default() };
        s.main.folders.push(Folder { id: 10, name: "f".into(), ..Default::default() });
        s.main.folders.push(Folder { id: 11, parent: 10, ..Default::default() });
        let mut a = App::new(s, vec![], vec![], vec![], vec![]);
        let all =
            [tab(1, false, 0, 0), tab(2, true, 0, 0), tab(3, true, 10, 0), tab(4, true, 11, 0), tab(5, false, 0, 1)];
        a.tabs = all.into_iter().map(Tab::new).collect();
        a.active = 1;
        a
    }
    #[test]
    fn lists_the_tabs_of_a_space() {
        let mut a = app();
        assert_eq!(a.visible(), [4, 3, 2, 1]);
        a.folder(10).unwrap().closed = true;
        assert_eq!(a.visible(), [2, 1]);
        a.active = 3;
        assert_eq!(a.visible(), [3, 2, 1]);
        a.session.main.space = 1;
        assert_eq!(a.visible(), [5]);
        a.tabs[0].saved.pinned = true;
        assert_eq!(a.visible(), [1, 5]);
    }
    #[test]
    fn folders_know_their_family() {
        let mut a = app();
        assert_eq!(a.family(10), [10, 11]);
        // Even when a file says that two folders hold each other.
        a.folder(10).unwrap().parent = 11;
        assert_eq!(a.family(10), [10, 11]);
        assert!(a.visible().len() < 6);
    }
}
