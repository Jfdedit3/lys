//! The parts of the window that the engine does not draw: the address and its buttons, the search in the page, and the
//! strip where pages ask for something.
use super::*;

const BAR: i32 = 48;
const STRIP: i32 = 44;

thread_local! {
    /// What the shortcuts do, by the number that the engine gives back.
    static KEYS: RefCell<Vec<Command>> = const { RefCell::new(vec![]) };
    /// For the colors that the window gives by itself.
    static THEME: Cell<Option<Theme>> = const { Cell::new(None) };
}

/// What exists once the window is open.
pub(super) struct Parts {
    pub window: Window,
    pub side: Panel,
    pub pages: Panel,
    pub address: Textfield,
    bar: Panel,
    toggle: LabelButton,
    back: LabelButton,
    forward: LabelButton,
    reload: LabelButton,
    star: LabelButton,
    blocked: LabelButton,
    find: Panel,
    words: Textfield,
    count: LabelButton,
    find_back: LabelButton,
    find_next: LabelButton,
    find_close: LabelButton,
    strip: Panel,
    asked: LabelButton,
    yes: LabelButton,
    no: LabelButton,
}
impl Parts {
    /// Puts a page in the window, or takes it out.
    pub fn hold(&self, v: &BrowserView) {
        v.set_prefer_accelerators(1);
        self.pages.add_child_view(Some(&mut View::from(v)));
    }
    pub fn let_go(&self, v: &BrowserView) {
        self.pages.remove_child_view(Some(&mut View::from(v)));
    }
    fn buttons(&self) -> [&LabelButton; 13] {
        [
            &self.toggle,
            &self.back,
            &self.forward,
            &self.reload,
            &self.star,
            &self.blocked,
            &self.count,
            &self.find_back,
            &self.find_next,
            &self.find_close,
            &self.asked,
            &self.yes,
            &self.no,
        ]
    }
}

pub(super) fn argb(c: Color) -> u32 {
    let part = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    part(c.a) << 24 | part(c.r) << 16 | part(c.g) << 8 | part(c.b)
}
/// The color seen when a translucent one is laid over another.
fn over(top: Color, under: Color) -> Color {
    let mix = |a: f32, b: f32| a * top.a + b * (1.0 - top.a);
    Color { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1.0 }
}
/// Shortens a name to what a line can show. The buttons of the engine would cut it without a sign.
fn shorten(s: &str, longest: usize) -> String {
    if s.chars().count() <= longest {
        return s.into();
    }
    let start: String = s.chars().take(longest - 1).collect();
    format!("{}\u{2026}", start.trim_end())
}
/// Ctrl, Alt and Shift, then the code of a key written as in the settings.
fn read_keys(keys: &str) -> Option<([bool; 3], i32)> {
    let mut left = keys;
    let mut held = [false; 3];
    for (i, name) in ["Ctrl+", "Alt+", "Shift+"].into_iter().enumerate() {
        if let Some(rest) = left.strip_prefix(name) {
            (held[i], left) = (true, rest);
        }
    }
    let code = match left {
        "Tab" => 0x09,
        "Esc" => 0x1b,
        "Space" => 0x20,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "Left" => 0x25,
        "Up" => 0x26,
        "Right" => 0x27,
        "Down" => 0x28,
        "Insert" => 0x2d,
        "Delete" => 0x2e,
        "+" => 0xbb,
        "," => 0xbc,
        "-" => 0xbd,
        "." => 0xbe,
        _ => match left.as_bytes() {
            [c @ (b'A'..=b'Z' | b'0'..=b'9')] => *c as i32,
            [b'F', ..] => left[1..].parse().ok().filter(|n| (1..=24).contains(n)).map(|n: i32| 0x6f + n)?,
            _ => return None,
        },
    };
    Some((held, code))
}

wrap_button_delegate! {
    struct Press { command: Command, width: i32, height: i32 }
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.width, height: self.height }
        }
    }
    impl ButtonDelegate {
        fn on_button_pressed(&self, _button: Option<&mut Button>) {
            engine::post(Event::Command(self.command));
        }
    }
}
wrap_panel_delegate! {
    struct Sized { width: i32, height: i32 }
    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.width, height: self.height }
        }
    }
    impl PanelDelegate {}
}
wrap_textfield_delegate! {
    struct AddressKeys {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            match e.windows_key_code {
                0x0d => engine::post(Event::AddressTyped),
                0x1b => engine::post(Event::AddressLeft),
                _ => return 0,
            }
            1
        }
    }
}
wrap_textfield_delegate! {
    struct FindKeys {}
    impl ViewDelegate {}
    impl TextfieldDelegate {
        fn on_key_event(&self, _field: Option<&mut Textfield>, event: Option<&KeyEvent>) -> i32 {
            let Some(e) = event.filter(|e| e.type_ == KeyEventType::RAWKEYDOWN) else { return 0 };
            let back = e.modifiers & sys::cef_event_flags_t::CEF_EVENTFLAG_SHIFT_DOWN.0 != 0;
            match e.windows_key_code {
                0x0d => engine::post(Event::Command(Command::FindStep(!back))),
                0x1b => engine::post(Event::FindLeft),
                _ => return 0,
            }
            1
        }
        fn on_after_user_action(&self, _field: Option<&mut Textfield>) {
            engine::post(Event::FindTyped);
        }
    }
}
wrap_window_delegate! {
    struct Frame { place: Option<[i32; 4]>, maximized: bool }
    impl ViewDelegate {
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 560, height: 360 }
        }
    }
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            engine::post(Event::WindowGone);
        }
        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            let [x, y, width, height] = self.place.unwrap_or([0, 0, 1280, 800]);
            Rect { x, y, width, height }
        }
        fn initial_show_state(&self, _window: Option<&mut Window>) -> ShowState {
            if self.maximized { ShowState::MAXIMIZED } else { ShowState::NORMAL }
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            if CAN_CLOSE.get() {
                return 1;
            }
            engine::post(Event::CloseAsked);
            0
        }
        fn on_accelerator(&self, _window: Option<&mut Window>, command: i32) -> i32 {
            let Some(c) = KEYS.with_borrow(|k| k.get(command as usize).copied()) else { return 0 };
            engine::post(Event::Command(c));
            1
        }
        fn on_theme_colors_changed(&self, window: Option<&mut Window>, _chrome_theme: i32) {
            let (Some(w), Some(t)) = (window, THEME.get()) else { return };
            let colors = [
                (ColorId::COLOR_PRIMARY_BACKGROUND, t.base),
                (ColorId::COLOR_DIALOG_BACKGROUND, t.base),
                (ColorId::COLOR_TEXTFIELD_BACKGROUND, over(t.field, t.base)),
                (ColorId::COLOR_TEXTFIELD_FOREGROUND, t.ink),
                (ColorId::COLOR_TEXTFIELD_FOREGROUND_PLACEHOLDER, t.muted),
            ];
            for (id, c) in colors {
                w.set_theme_color(sys::cef_color_id_t::from(id) as i32, argb(c));
            }
            engine::post(Event::Colors);
        }
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
        /// Links the window to `lys.desktop`, for its icon in the dock.
        fn linux_window_properties(&self, _window: Option<&mut Window>, p: Option<&mut LinuxWindowProperties>) -> i32 {
            let Some(p) = p else { return 0 };
            for name in [&mut p.wayland_app_id, &mut p.wm_class_class, &mut p.wm_class_name] {
                *name = "lys".into();
            }
            1
        }
    }
}

/// The window and its parts.
impl App {
    fn button(&self, text: &str, command: Command, width: i32, height: i32) -> Option<LabelButton> {
        let b = label_button_create(Some(&mut Press::new(command, width, height)), Some(&text.into()))?;
        b.set_enabled_text_colors(argb(self.theme.ink));
        b.set_background_color(argb(self.theme.base));
        b.set_maximum_size(Some(&Size { width, height }));
        b.set_minimum_size(Some(&Size { width, height }));
        Some(b)
    }
    fn panel(
        &self,
        width: i32,
        height: i32,
        horizontal: bool,
        space: i32,
        inside: [i32; 4],
    ) -> Option<(Panel, BoxLayout)> {
        let p = panel_create(Some(&mut Sized::new(width, height)))?;
        p.set_background_color(argb(self.theme.base));
        let [top, left, bottom, right] = inside;
        let layout = p.set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: horizontal as i32,
            between_child_spacing: space,
            inside_border_insets: Insets { top, left, bottom, right },
            cross_axis_alignment: if horizontal { AxisAlignment::CENTER } else { AxisAlignment::STRETCH },
            ..Default::default()
        }))?;
        Some((p, layout))
    }
    fn side_width(&self) -> i32 {
        self.session.settings.sidebar_width.clamp(200.0, 400.0) as i32
    }

    pub(super) fn open_window(&mut self) {
        THEME.set(Some(self.theme));
        self.was_open = true;
        let w = &self.session.main;
        let mut frame = Frame::new(w.window.filter(|b| b[2] > 200 && b[3] > 200), w.maximized);
        let Some(window) = window_create_top_level(Some(&mut frame)) else { return quit_message_loop() };
        self.parts = self.build(window);
        if self.parts.is_none() {
            return quit_message_loop();
        }
        self.set_keys(true);
        self.label_parts();
        self.place_side();
        self.show_parts();
        engine::put_pages_in(self.parts.as_ref().map(|p| p.pages.clone()));
        engine::follow(&self.session.settings);
        engine::prepare_lists(&self.session.settings);
        self.open_side();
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
        if let Some(p) = &self.parts {
            p.window.show();
        }
        self.focus_active();
    }
    /// The sidebar is a page of Lys.
    fn open_side(&mut self) {
        let Some(p) = &self.parts else { return };
        let ground = argb(self.theme.base);
        let Some(v) = engine::create_page(tabs::SIDE, &bridge::address("sidebar"), false, None) else { return };
        v.set_background_color(ground);
        v.set_prefer_accelerators(1);
        p.side.add_child_view(Some(&mut View::from(&v)));
        p.side.layout();
        self.side.view = Some(v);
    }
    fn field(&self, keys: &mut TextfieldDelegate) -> Option<Textfield> {
        let f = textfield_create(Some(keys))?;
        f.set_font_list(Some(&"sans-serif, 14px".into()));
        f.set_background_color(argb(over(self.theme.field, self.theme.base)));
        f.apply_text_color(argb(self.theme.ink), None);
        Some(f)
    }
    fn build(&self, window: Window) -> Option<Parts> {
        let row = window.set_to_box_layout(Some(&BoxLayoutSettings {
            horizontal: 1,
            cross_axis_alignment: AxisAlignment::STRETCH,
            ..Default::default()
        }))?;
        window.set_background_color(argb(self.theme.base));
        window.set_title(Some(&"Lys".into()));
        if let Some(mut icon) = image_create() {
            icon.add_png(1.0, Some(include_bytes!("../../../assets/lys.png")));
            window.set_window_icon(Some(&mut icon));
            window.set_window_app_icon(Some(&mut icon));
        }

        let side = panel_create(Some(&mut Sized::new(self.side_width(), 0)))?;
        side.set_background_color(argb(self.theme.base));
        // The page inside has no size of its own.
        side.set_to_box_layout(Some(&BoxLayoutSettings {
            cross_axis_alignment: AxisAlignment::STRETCH,
            minimum_cross_axis_size: self.side_width(),
            default_flex: 1,
            ..Default::default()
        }))?;

        let (main, column) = self.panel(0, 0, false, 0, [0; 4])?;
        let sign = |text: &str, command: Command, width: i32| {
            let b = self.button(text, command, width, 34)?;
            b.set_horizontal_alignment(HorizontalAlignment::CENTER);
            b.set_font_list(Some(&"sans-serif, 17px".into()));
            Some(b)
        };
        let (bar, line) = self.panel(0, BAR, true, 4, [6, 8, 6, 8])?;
        let toggle = sign("\u{2630}", Command::Sidebar, 34)?;
        let back = sign("\u{2190}", Command::Back, 34)?;
        let forward = sign("\u{2192}", Command::Forward, 34)?;
        let reload = sign("\u{21bb}", Command::Reload, 34)?;
        let star = sign("\u{2606}", Command::Favorite, 34)?;
        let blocked = sign("", Command::Allow, 58)?;
        blocked.set_font_list(Some(&"sans-serif, 13px".into()));
        let address = self.field(&mut AddressKeys::new())?;
        for b in [&toggle, &back, &forward, &reload] {
            bar.add_child_view(Some(&mut View::from(b)));
        }
        bar.add_child_view(Some(&mut View::from(&address)));
        for b in [&star, &blocked] {
            bar.add_child_view(Some(&mut View::from(b)));
        }
        line.set_flex_for_view(Some(&mut View::from(&address)), 1);

        let (find, line) = self.panel(0, STRIP, true, 4, [4, 12, 6, 8])?;
        let words = self.field(&mut FindKeys::new())?;
        let count = self.button("", Command::Nothing, 170, 34)?;
        count.set_focusable(0);
        let find_back = sign("\u{2191}", Command::FindStep(false), 34)?;
        let find_next = sign("\u{2193}", Command::FindStep(true), 34)?;
        let find_close = sign("\u{d7}", Command::CloseFind, 34)?;
        find.add_child_view(Some(&mut View::from(&words)));
        for b in [&count, &find_back, &find_next, &find_close] {
            find.add_child_view(Some(&mut View::from(b)));
        }
        line.set_flex_for_view(Some(&mut View::from(&words)), 1);

        let (strip, line) = self.panel(0, STRIP, true, 6, [4, 12, 6, 8])?;
        let asked = self.button("", Command::Nothing, 200, 34)?;
        asked.set_maximum_size(Some(&Size { width: 4000, height: 34 }));
        asked.set_focusable(0);
        let yes = self.button("", Command::Answer(true), 130, 34)?;
        let no = self.button("", Command::Answer(false), 130, 34)?;
        for b in [&yes, &no] {
            b.set_horizontal_alignment(HorizontalAlignment::CENTER);
        }
        for b in [&asked, &yes, &no] {
            strip.add_child_view(Some(&mut View::from(b)));
        }
        line.set_flex_for_view(Some(&mut View::from(&asked)), 1);

        let pages = panel_create(None)?;
        pages.set_background_color(argb(self.theme.base));
        pages.set_to_fill_layout();
        for v in [&bar, &find, &strip, &pages] {
            main.add_child_view(Some(&mut View::from(v)));
        }
        column.set_flex_for_view(Some(&mut View::from(&pages)), 1);
        find.set_visible(0);
        strip.set_visible(0);

        window.add_child_view(Some(&mut View::from(&side)));
        window.add_child_view(Some(&mut View::from(&main)));
        row.set_flex_for_view(Some(&mut View::from(&main)), 1);
        window.layout();
        Some(Parts {
            window,
            side,
            pages,
            address,
            bar,
            toggle,
            back,
            forward,
            reload,
            star,
            blocked,
            find,
            words,
            count,
            find_back,
            find_next,
            find_close,
            strip,
            asked,
            yes,
            no,
        })
    }
    /// Gives the shortcuts to the window, or takes them away while the settings page reads a new one.
    pub(super) fn set_keys(&self, on: bool) {
        let Some(p) = &self.parts else { return };
        p.window.remove_all_accelerators();
        let mut all = shortcuts::list(&self.session.settings.shortcuts);
        all.extend(FIXED.map(|(k, c)| (k.into(), c)));
        all.extend((0..9).map(|n| (format!("Ctrl+{}", n + 1), Command::Nth(n))));
        let mut commands = vec![];
        for (keys, command) in all.into_iter().filter(|_| on) {
            if let Some(([ctrl, alt, shift], code)) = read_keys(&keys) {
                let n = commands.len() as i32;
                p.window.set_accelerator(n, code, shift as i32, ctrl as i32, alt as i32, 1);
                commands.push(command);
                // The keys of the numbers have codes of their own.
                let pad = [("Ctrl++", 0x6b), ("Ctrl+-", 0x6d), ("Ctrl+0", 0x60)];
                if let Some((_, code)) = pad.iter().find(|x| x.0 == keys) {
                    p.window.set_accelerator(n + 1, *code, 0, 1, 0, 1);
                    commands.push(command);
                }
            }
        }
        KEYS.set(commands);
    }
    /// Texts of the buttons, in the language of the settings.
    pub(super) fn label_parts(&self) {
        let Some(p) = &self.parts else { return };
        let hints = [
            (&p.toggle, "toggle_sidebar"),
            (&p.back, "back"),
            (&p.forward, "forward"),
            (&p.find_back, "find_previous"),
            (&p.find_next, "find_next"),
            (&p.find_close, "close"),
        ];
        hints.into_iter().for_each(|(b, name)| hint(b, &t(name)));
        p.address.set_placeholder_text(Some(&t("search_placeholder").as_str().into()));
        p.address.set_accessible_name(Some(&t("address").as_str().into()));
        p.words.set_placeholder_text(Some(&t("find_placeholder").as_str().into()));
        p.words.set_accessible_name(Some(&t("find").as_str().into()));
        self.refresh_bar();
        self.refresh_strip();
    }
    /// Puts the sidebar at the side that the user chose.
    pub(super) fn place_side(&self) {
        if let Some(p) = &self.parts {
            let at = self.session.settings.sidebar_right as i32;
            p.window.reorder_child_view(Some(&mut View::from(&p.side)), at);
            p.window.layout();
        }
    }
    pub(super) fn show_parts(&self) {
        let Some(p) = &self.parts else { return };
        p.side.set_visible((!self.page_full && !self.session.settings.collapsed) as i32);
        p.bar.set_visible(!self.page_full as i32);
        if self.page_full {
            p.find.set_visible(0);
        }
        p.window.layout();
    }

    /// Takes the colors of the theme.
    pub(super) fn repaint(&self) {
        THEME.set(Some(self.theme));
        if let Some(p) = &self.parts {
            p.window.theme_changed();
        }
        self.paint();
    }
    /// Puts back the colors of the parts that do not have those of the window.
    pub(super) fn paint(&self) {
        let Some(p) = &self.parts else { return };
        let base = argb(self.theme.base);
        p.window.set_background_color(base);
        for b in p.buttons() {
            b.set_background_color(base);
            b.set_enabled_text_colors(argb(self.theme.ink));
            b.set_text_color(ButtonState::DISABLED, argb(Color { a: 0.4, ..self.theme.muted }));
        }
        for x in [&p.side, &p.bar, &p.find, &p.strip, &p.pages] {
            x.set_background_color(base);
        }
        for b in [&p.yes, &p.no] {
            b.set_background_color(argb(over(self.theme.raised, self.theme.base)));
        }
        p.asked.set_enabled_text_colors(argb(self.theme.ink));
        p.count.set_enabled_text_colors(argb(self.theme.muted));
        for f in [&p.address, &p.words] {
            f.set_background_color(argb(over(self.theme.field, self.theme.base)));
            f.apply_text_color(argb(self.theme.ink), None);
        }
        if let Some(v) = &self.side.view {
            v.set_background_color(base);
        }
        self.paint_pages();
        self.refresh_star();
        self.refresh_blocked();
    }
    /// Sites are on white paper, and the pages of Lys on the color of the window.
    pub(super) fn paint_pages(&self) {
        for x in &self.tabs {
            let is_own = !store::is_web(&x.saved.url);
            if let Some(v) = &x.view {
                v.set_background_color(if is_own { argb(self.theme.base) } else { engine::PAPER });
            }
        }
    }
    pub(super) fn refresh_bar(&self) {
        let (Some(p), Some(x)) = (&self.parts, self.active_tab()) else { return };
        p.back.set_enabled(x.back as i32);
        p.forward.set_enabled(x.forward as i32);
        let (sign, text) = if x.loading { ("\u{d7}", t("stop")) } else { ("\u{21bb}", t("reload")) };
        p.reload.set_text(Some(&sign.into()));
        hint(&p.reload, &text);
        p.window.set_title(Some(&format!("{} \u{2013} Lys", x.label()).as_str().into()));
        self.refresh_blocked();
        self.refresh_star();
    }
    pub(super) fn refresh_star(&self) {
        let (Some(p), Some(x)) = (&self.parts, self.active_tab()) else { return };
        let on = self.favorites.iter().any(|f| f.url == x.saved.url);
        p.star.set_visible(store::is_web(&x.saved.url) as i32);
        p.star.set_text(Some(&if on { "\u{2605}" } else { "\u{2606}" }.into()));
        p.star.set_enabled_text_colors(argb(if on { self.theme.accent } else { self.theme.ink }));
        hint(&p.star, &t(if on { "remove_favorite" } else { "add_favorite" }));
    }
    /// How much was blocked in the page. A click turns the blocker off for the site.
    pub(super) fn refresh_blocked(&self) {
        let (Some(p), Some(x)) = (&self.parts, self.active_tab()) else { return };
        let s = &self.session.settings;
        let allowed = s.allowed_sites.iter().any(|h| h == store::host(&x.saved.url));
        let (text, about) = match (s.blocker, allowed) {
            (false, _) => ("\u{2298} \u{2013}".into(), t("blocker_off")),
            (_, true) => ("\u{2298} \u{2013}".into(), t("blocker_paused")),
            _ => (
                format!("\u{2298} {}", x.blocked),
                format!("{} : {}\n{}", t("blocked_here"), x.blocked, t("allow_site")),
            ),
        };
        p.blocked.set_visible(store::is_web(&x.saved.url) as i32);
        p.blocked.set_text(Some(&text.as_str().into()));
        let on = s.blocker && !allowed && x.blocked > 0;
        p.blocked.set_enabled_text_colors(argb(if on { self.theme.accent } else { self.theme.muted }));
        hint(&p.blocked, &about);
        p.bar.layout();
    }
    pub(super) fn refresh_address(&self) {
        let Some(p) = &self.parts else { return };
        p.address.set_text(Some(&store::display_url(&self.shown_address()).into()));
        p.address.apply_text_color(argb(self.theme.ink), None);
    }
    /// The pages of Lys have no address that is worth typing.
    fn shown_address(&self) -> String {
        let url = self.active_tab().map_or("", |x| x.saved.url.as_str());
        if own_page(url).is_some() { String::new() } else { url.into() }
    }
    /// Shows the whole address, ready to be replaced or copied.
    pub(super) fn focus_address(&self) {
        let Some(p) = self.parts.as_ref().filter(|_| !self.page_full) else { return };
        p.address.set_text(Some(&self.shown_address().as_str().into()));
        p.address.request_focus();
        p.address.select_all(0);
    }
    /// A new tab waits for an address, and any other one shows its page.
    pub(super) fn focus_active(&self) {
        if self.naming {
            return;
        }
        let is_new = self.active_tab().is_some_and(|x| x.saved.url.is_empty());
        match (is_new, self.is_typing()) {
            // What is already typed stays.
            (true, true) => {}
            (true, false) => self.focus_address(),
            _ => self.focus_page(),
        }
    }
    pub(super) fn focus_page(&self) {
        if let Some(v) = self.active_tab().and_then(|x| x.view.as_ref()) {
            v.request_focus();
        }
    }

    /// The user is writing an address.
    pub(super) fn is_typing(&self) -> bool {
        self.parts.as_ref().is_some_and(|p| p.address.has_focus() != 0)
    }
    pub(super) fn typed(&self) -> String {
        self.parts.as_ref().map(|p| CefString::from(&p.address.text()).to_string()).unwrap_or_default()
    }
    /// The clipboard belongs to the engine, which only gives it to its own fields.
    pub(super) fn copy(&self, text: &str) {
        let Some(p) = &self.parts else { return };
        p.address.set_text(Some(&text.into()));
        p.address.select_all(0);
        p.address.execute_command(TextFieldCommands::COPY);
        self.refresh_address();
    }
    pub(super) fn focus_side(&self) {
        if let Some(v) = &self.side.view {
            v.request_focus();
        }
    }
    pub(super) fn lay_out_pages(&mut self) {
        if let Some(p) = &self.parts {
            p.pages.layout();
        }
    }
    pub(super) fn come_forward(&self) {
        if let Some(p) = &self.parts {
            p.window.activate();
        }
    }
    /// Without a choice, it changes to the other one.
    pub(super) fn fill_screen(&self, on: Option<bool>) {
        if let Some(p) = &self.parts {
            p.window.set_fullscreen(on.unwrap_or(p.window.is_fullscreen() == 0) as i32);
        }
    }

    // The end of the window
    pub(super) fn keep_place(&mut self) {
        if let Some(p) = self.parts.as_ref().filter(|p| p.window.is_fullscreen() == 0) {
            let w = &mut self.session.main;
            w.maximized = p.window.is_maximized() != 0;
            if !w.maximized {
                let b = p.window.bounds();
                w.window = Some([b.x, b.y, b.width, b.height]);
            }
        }
    }
    pub(super) fn window_gone(&mut self) {
        engine::put_pages_in(None);
        self.parts = None;
        self.side = Side::default();
        self.tabs.clear();
        self.leave_when_idle();
    }
    pub(super) fn side_gone(&mut self) {
        (self.side.browser, self.side.page) = (None, 0);
        if let (Some(v), Some(p)) = (self.side.view.take(), &self.parts) {
            p.side.remove_child_view(Some(&mut View::from(&v)));
        }
        self.close_when_ready();
    }
    pub(super) fn leave_when_idle(&self) {
        if self.parts.is_none() && engine::is_idle() {
            quit_message_loop();
        }
    }
    /// Closes the window and opens it again.
    pub(super) fn restart(&mut self) {
        self.restarting = true;
        self.close_window();
    }
    pub(super) fn close_window(&mut self) {
        self.save();
        self.closing = true;
        for b in self.tabs.iter().filter_map(|x| x.browser.clone()) {
            if let Some(h) = b.host() {
                h.close_browser(0);
            }
        }
        self.close_when_ready();
    }
    /// The sidebar goes last, as a page can refuse to close.
    pub(super) fn close_when_ready(&self) {
        if !self.closing || self.tabs.iter().any(|x| x.browser.is_some()) {
            return;
        }
        if let Some(h) = self.side.browser.as_ref().and_then(|b| b.host()) {
            h.close_browser(1);
        } else if let Some(p) = &self.parts {
            CAN_CLOSE.set(true);
            p.window.close();
        }
    }

    // Search in the page
    fn finder(&self) -> Option<BrowserHost> {
        self.active_tab()?.browser.as_ref()?.host()
    }
    pub(super) fn open_find(&self) {
        let Some(p) = self.parts.as_ref().filter(|_| !self.page_full) else { return };
        p.find.set_visible(1);
        p.window.layout();
        p.words.request_focus();
        p.words.select_all(0);
        self.find(true, false);
    }
    /// `next` goes on with the same words.
    pub(super) fn find(&self, forward: bool, next: bool) {
        let (Some(p), Some(h)) = (&self.parts, self.finder()) else { return };
        if p.find.is_visible() == 0 {
            return self.open_find();
        }
        let words = CefString::from(&p.words.text());
        if words.to_string().is_empty() {
            h.stop_finding(1);
            p.count.set_text(None);
        } else {
            h.find(Some(&words), forward as i32, 0, next as i32);
        }
    }
    pub(super) fn found(&self, at: i32, count: i32) {
        let Some(p) = &self.parts else { return };
        let text = match count {
            0 => t("no_results"),
            _ => t("find_count").replace("{0}", &at.max(1).to_string()).replace("{1}", &count.to_string()),
        };
        p.count.set_text(Some(&text.as_str().into()));
    }
    pub(super) fn close_find(&self) {
        let Some(p) = self.parts.as_ref().filter(|p| p.find.is_visible() != 0) else { return };
        p.find.set_visible(0);
        p.window.layout();
        if let Some(h) = self.finder() {
            h.stop_finding(1);
        }
        self.focus_page();
    }

    /// Shows what the active page asks for, or that it stopped working.
    pub(super) fn refresh_strip(&self) {
        let (Some(p), Some(x)) = (&self.parts, self.active_tab()) else { return };
        let ask = self.asks.iter().find(|a| a.page == x.page);
        let texts = if x.crashed {
            Some((t("error_crash"), "error_again", "close"))
        } else {
            ask.map(|a| {
                let names: Vec<String> = a.names.iter().map(|n| t(n)).collect();
                let what = t("asks_for").replace("{0}", &names.join(", "));
                (format!("{} \u{2013} {what}", shorten(store::host(&a.origin), 50)), "allow", "block")
            })
        };
        if let Some((about, yes, no)) = &texts {
            p.asked.set_text(Some(&about.as_str().into()));
            for (b, name) in [(&p.yes, yes), (&p.no, no)] {
                b.set_text(Some(&t(name).as_str().into()));
                hint(b, &t(name));
            }
        }
        p.strip.set_visible(texts.is_some() as i32);
        p.window.layout();
    }
}
/// What a button says when the mouse stays over it, and to those who do not see it.
fn hint(b: &LabelButton, text: &str) {
    b.set_tooltip_text(Some(&text.into()));
    b.set_accessible_name(Some(&text.into()));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_all_the_shortcuts() {
        let mut all = shortcuts::list(&Default::default());
        all.extend(FIXED.map(|(k, c)| (k.into(), c)));
        let mut seen = std::collections::HashSet::new();
        for (keys, _) in &all {
            let ([ctrl, alt, shift], code) = read_keys(keys).unwrap_or_else(|| panic!("{keys}"));
            assert_eq!(shortcuts::write(ctrl, alt, shift, code as u32).as_deref(), Some(keys.as_str()));
            assert!(seen.insert(keys), "{keys}");
        }
        assert_eq!(read_keys("Ctrl+Nothing"), None);
    }
    #[test]
    fn shortens_names() {
        assert_eq!(shorten("abcdef", 6), "abcdef");
        assert_eq!(shorten("abc defg", 5), "abc\u{2026}");
    }
}
