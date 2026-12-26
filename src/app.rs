//! Jendela: tab, bilah status, pengaturan, dan tombol pintas.

use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, Context, Event, FontData, FontDefinitions, FontFamily, FontId, Id, Key, Layout,
    Modal, Modifiers, Rect, RichText, Sense, Stroke, Ui, ViewportCommand, vec2,
};

use crate::keys;
use crate::paste::{self, Toast};
use panes::Side;
use crate::session::{Mode, Session, Wake, lock};
use crate::theme::{FONT_DEFAULT, FONT_RANGE, Settings, Store, Theme};
use crate::view::{View, color};

/// Font bawaan, dan font Windows yang ditawarkan jika ada di komputer ini:
/// nama, file biasa, file tebal.
const OWN_FONT: &str = "JetBrains Mono";
const FONTS: [(&str, &str, &str); 5] = [
    ("Consolas", "consola.ttf", "consolab.ttf"),
    ("Cascadia Mono", "CascadiaMono.ttf", ""),
    ("Cascadia Code", "CascadiaCode.ttf", ""),
    ("Lucida Console", "lucon.ttf", ""),
    ("Courier New", "cour.ttf", "courbd.ttf"),
];
static REGULAR: &[u8] = include_bytes!("../fonts/JetBrainsMonoNL-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../fonts/JetBrainsMonoNL-Bold.ttf");

const TITLE_HEIGHT: f32 = 46.0;

const BLINK: f64 = 0.53;

struct Tab {
    session: Session,
    view: View,
    /// Terminal kedua saat layar dibagi dua.
    side: Option<Side>,
    on_side: bool,
    /// Pengguna menutup sisi kedua selagi agent masih bekerja.
    dismissed: bool,
    /// Bagian layar untuk sisi pertama.
    ratio: f32,
}

enum Dialog {
    Paste(Vec<String>),
    CloseTab(u64),
    CloseWindow,
}

pub struct App {
    store: Arc<Mutex<Store>>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    start_dir: PathBuf,
    wake: Wake,
    pub settings_open: bool,
    dialog: Option<Dialog>,
    fonts: Vec<&'static str>,
    /// Yang sedang terpasang di jendela, untuk tahu kapan harus diperbarui.
    applied: Option<(Settings, Theme)>,
    window_title: String,
    last_key: Instant,
    quitting: bool,
    /// Pegangan jendela Windows, untuk mewarnai tepinya.
    pub window: Option<isize>,
    zone: String,
    /// Tampilkan kursor penuh walau jendela tidak aktif (untuk gambar layar).
    pub always_active: bool,
    toast: Option<Toast>,
    /// Tombol V yang sedang ditekan sudah ditangani sebagai huruf atau tempelan.
    v_known: bool,
}

fn windows_font(file: &str) -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let path = root.join("Fonts").join(file);
    (!file.is_empty() && path.is_file()).then_some(path)
}

fn bold_family() -> FontFamily {
    FontFamily::Name("tebal".into())
}

fn install_fonts(ctx: &Context, name: &str) {
    let mut defs = FontDefinitions::default();
    let load = |file: &str| windows_font(file).and_then(|p| std::fs::read(p).ok()).map(FontData::from_owned);
    let chosen = FONTS.iter().find(|f| f.0 == name);
    let regular = chosen.and_then(|f| load(f.1));
    let bold = match (chosen, &regular) {
        (Some(f), Some(r)) => load(f.2).unwrap_or_else(|| r.clone()),
        _ => FontData::from_static(BOLD),
    };
    let regular = regular.unwrap_or_else(|| FontData::from_static(REGULAR));
    // Huruf yang tidak ada di font utama dicari di font cadangan.
    let mut spare = vec!["bawaan".to_string()];
    spare.extend(defs.families[&FontFamily::Monospace].iter().cloned());
    if let Some(symbols) = load("seguisym.ttf") {
        defs.font_data.insert("simbol".into(), Arc::new(symbols));
        spare.push("simbol".into());
    }
    defs.font_data.insert("bawaan".into(), Arc::new(FontData::from_static(REGULAR)));
    defs.font_data.insert("biasa".into(), Arc::new(regular));
    defs.font_data.insert("tebal".into(), Arc::new(bold));
    for (family, first) in [
        (FontFamily::Monospace, "biasa"),
        (FontFamily::Proportional, "biasa"),
        (bold_family(), "tebal"),
    ] {
        let list = std::iter::once(first.to_string()).chain(spare.iter().cloned()).collect();
        defs.families.insert(family, list);
    }
    ctx.set_fonts(defs);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

fn install_style(ctx: &Context, t: &Theme) {
    let (panel, text, accent) = (color(t.panel), color(t.text), color(t.accent));
    ctx.global_style_mut(|s| {
        for font in s.text_styles.values_mut() {
            *font = FontId::monospace(13.0);
        }
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(text);
        v.panel_fill = panel;
        v.window_fill = panel;
        v.extreme_bg_color = color(t.background);
        v.window_stroke = Stroke::new(1.0, mix(panel, accent, 0.6));
        v.window_corner_radius = 2.into();
        v.menu_corner_radius = 2.into();
        v.selection.bg_fill = mix(panel, accent, 0.45);
        v.selection.stroke = Stroke::new(1.0, accent);
        v.hyperlink_color = accent;
        let w = &mut v.widgets;
        for (state, fill, line) in [
            (&mut w.noninteractive, 0.0, 0.25),
            (&mut w.inactive, 0.12, 0.30),
            (&mut w.hovered, 0.24, 0.80),
            (&mut w.active, 0.36, 1.00),
            (&mut w.open, 0.24, 0.80),
        ] {
            state.bg_fill = mix(panel, accent, fill);
            state.weak_bg_fill = state.bg_fill;
            state.bg_stroke = Stroke::new(1.0, mix(panel, accent, line));
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = 2.into();
            state.expansion = 0.0;
        }
    });
}

impl App {
    pub fn new(ctx: &Context, store: Store, start_dir: PathBuf) -> App {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        crate::win::accept_ctrl_c();
        let installed = FONTS.iter().filter(|f| windows_font(f.1).is_some()).map(|f| f.0);
        let fonts = std::iter::once(OWN_FONT).chain(installed).collect();
        let waker = ctx.clone();
        let mut app = App {
            store: Arc::new(Mutex::new(store)),
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            start_dir,
            wake: Arc::new(move || waker.request_repaint()),
            settings_open: false,
            dialog: None,
            fonts,
            applied: None,
            window_title: String::new(),
            last_key: Instant::now(),
            quitting: false,
            window: None,
            zone: crate::win::zone(),
            always_active: false,
            toast: None,
            v_known: false,
        };
        app.new_tab();
        app
    }

    pub fn new_tab(&mut self) {
        // Tab baru dibuka di folder yang sama dengan tab aktif.
        let cwd = self.tabs.get(self.active).map(|t| lock(&t.focused_session().shared.state).cwd.clone());
        let cwd = cwd.filter(|d| d.is_dir()).unwrap_or_else(|| self.start_dir.clone());
        let session = Session::new(self.next_id, &cwd, self.store.clone(), self.wake.clone(), None);
        self.next_id += 1;
        let view = View::default();
        self.tabs.push(Tab { session, view, side: None, on_side: false, dismissed: false, ratio: 0.5 });
        self.active = self.tabs.len() - 1;
    }

    /// Jalankan perintah di tab aktif (untuk opsi /k).
    pub fn queue(&mut self, line: &str) {
        self.tabs[self.active].session.queue.push(line.to_string());
    }

    fn close_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active > index || self.active >= self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    fn ask_close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else { return };
        if !tab.is_busy() {
            self.close_tab(index);
        } else {
            self.dialog = Some(Dialog::CloseTab(tab.session.id));
        }
    }

    fn zoom(&mut self, change: Option<f32>) {
        let mut store = lock(&self.store);
        let now = store.settings.ukuran_huruf;
        let new = change.map_or(FONT_DEFAULT, |c| now + c).clamp(*FONT_RANGE.start(), *FONT_RANGE.end());
        if new != now {
            store.settings.ukuran_huruf = new;
            store.save();
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.apply_look(&ctx);
        self.update_sides();
        for i in (0..self.tabs.len()).rev() {
            if self.tabs[i].session.shared.closed.load(SeqCst) {
                self.close_tab(i);
            }
        }
        for t in &mut self.tabs {
            t.session.pump();
            if let Some(s) = &mut t.side {
                s.session.pump();
            }
        }
        if self.tabs.is_empty() {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let busy = self.tabs.iter().any(Tab::is_busy);
        if ctx.input(|i| i.viewport().close_requested()) && busy && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::CloseWindow);
        }

        self.shortcuts(&ctx);
        if self.tabs.is_empty() {
            ctx.request_repaint();
            return;
        }
        self.tab_bar(ui);
        if self.tabs.is_empty() {
            ctx.request_repaint(); // tab terakhir baru saja ditutup
            return;
        }
        self.status_bar(ui);
        self.terminal(ui);
        self.settings_window(&ctx);
        self.dialogs(&ctx);
        if self.toast.as_ref().is_some_and(|t| !t.show(&ctx)) {
            self.toast = None;
        }
        self.window_edge(&ctx);
        if !self.tabs.is_empty() {
            self.update_title(&ctx);
        }
    }

    fn apply_look(&mut self, ctx: &Context) {
        let (settings, theme) = {
            let store = lock(&self.store);
            (store.settings.clone(), store.current().clone())
        };
        let old = self.applied.take();
        if old.as_ref().is_none_or(|(s, _)| s.huruf != settings.huruf) {
            install_fonts(ctx, &settings.huruf);
        }
        if old.as_ref().is_none_or(|(_, t)| *t != theme) {
            install_style(ctx, &theme);
            if let Some(hwnd) = self.window {
                crate::win::style_window(hwnd, theme.accent);
            }
        }
        self.applied = Some((settings, theme));
    }

    fn look(&self) -> (Settings, Theme) {
        self.applied.clone().unwrap_or_else(|| {
            let s = lock(&self.store);
            (s.settings.clone(), s.current().clone())
        })
    }

    fn update_title(&mut self, ctx: &Context) {
        let title = format!("{} - RustCMD", self.tabs[self.active].focused_session().title());
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    // ---- papan ketik ----

    fn shortcuts(&mut self, ctx: &Context) {
        const CTRL: Modifiers = Modifiers::CTRL;
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(CTRL, Key::Plus) || hit(CTRL, Key::Equals) {
            self.zoom(Some(1.0));
        }
        if hit(CTRL, Key::Minus) {
            self.zoom(Some(-1.0));
        }
        if hit(CTRL, Key::Num0) {
            self.zoom(None);
        }
        let wheel = ctx.input(|i| i.zoom_delta());
        if wheel != 1.0 {
            self.zoom(Some(if wheel > 1.0 { 1.0 } else { -1.0 }));
        }
        if hit(CTRL, Key::Comma) {
            self.settings_open = !self.settings_open;
        }
        if self.dialog.is_some() {
            return;
        }
        if hit(CTRL | Modifiers::SHIFT, Key::D) {
            self.toggle_side();
        }
        let tab = &mut self.tabs[self.active];
        if tab.side.is_some() {
            if hit(CTRL | Modifiers::SHIFT, Key::ArrowLeft) {
                tab.on_side = false;
            }
            if hit(CTRL | Modifiers::SHIFT, Key::ArrowRight) {
                tab.on_side = true;
            }
        }
        if hit(CTRL, Key::T) {
            self.new_tab();
        }
        if hit(CTRL, Key::W) {
            if self.tabs[self.active].on_side {
                self.toggle_side();
            } else {
                self.ask_close_tab(self.active);
            }
        }
        let n = self.tabs.len().max(1);
        if hit(CTRL | Modifiers::SHIFT, Key::Tab) {
            self.active = (self.active + n - 1) % n;
        } else if hit(CTRL, Key::Tab) {
            self.active = (self.active + 1) % n;
        }
    }

    fn typing(&mut self, ui: &Ui) {
        let themes: Vec<String> = lock(&self.store).themes.iter().map(|t| t.name.clone()).collect();
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.paste_files(&dropped);
        }
        for event in ui.input(|i| i.events.clone()) {
            // File yang disalin di Explorer bukan teks dan bukan gambar, jadi Ctrl+V
            // hanya terlihat sebagai tombol V yang dilepas tanpa pernah ditekan.
            match &event {
                Event::Paste(_) | Event::PasteImage(_) => self.v_known = true,
                Event::Key { key: Key::V, pressed: true, .. } => self.v_known = true,
                Event::Key { key: Key::V, pressed: false, .. } => {
                    if !std::mem::take(&mut self.v_known) {
                        self.paste_files(&crate::win::clipboard_files());
                    }
                }
                _ => {}
            }
            let (s, view) = self.tabs[self.active].focused();
            let mode = s.mode();
            match event {
                Event::PasteImage(image) => self.paste_image(ui.ctx(), &image),
                Event::Copy => match view.selected_text(s) {
                    Some(text) => {
                        ui.ctx().copy_text(text);
                        view.clear_selection();
                    }
                    None => {
                        view.to_bottom();
                        s.interrupt();
                    }
                },
                Event::Cut => {
                    if let Mode::Interactive(p) = mode {
                        p.send("\x18"); // Ctrl+X untuk program seperti nano
                    }
                }
                Event::Paste(text) => self.paste(&text),
                Event::Text(text) => {
                    view.to_bottom();
                    view.clear_selection();
                    match mode {
                        Mode::Interactive(p) => p.send(&text),
                        _ => s.editor.insert(&text),
                    }
                }
                Event::Key { key, pressed: true, modifiers: m, .. } => {
                    if m.shift && matches!(key, Key::PageUp | Key::PageDown) || (matches!(key, Key::PageUp | Key::PageDown) && !matches!(mode, Mode::Interactive(_))) {
                        view.page(s, if key == Key::PageUp { -1 } else { 1 });
                    } else if let Mode::Interactive(p) = mode {
                        if let Some(code) = keys::encode(key, m) {
                            view.to_bottom();
                            p.send(&code);
                        }
                    } else {
                        edit(s, view, key, m, &themes);
                    }
                }
                _ => continue,
            }
            self.last_key = Instant::now();
        }
    }

    fn paste(&mut self, text: &str) {
        let (session, view) = self.tabs[self.active].focused();
        view.to_bottom();
        let clean = text.replace("\r\n", "\n");
        if let Mode::Interactive(p) = session.mode() {
            let body = clean.replace('\n', "\r").replace('\x1b', "");
            let bracketed = lock(&session.shared.term).grid.bracketed_paste;
            p.send(&if bracketed { format!("\x1b[200~{body}\x1b[201~") } else { body });
            return;
        }
        let lines: Vec<String> = clean.trim_end_matches('\n').lines().map(String::from).collect();
        match &lines[..] {
            [] => {}
            [one] => session.editor.insert(one),
            _ => self.dialog = Some(Dialog::Paste(lines)),
        }
    }

    /// Gambar dari papan klip: simpan sebagai file, lalu ketikkan alamatnya.
    fn paste_image(&mut self, ctx: &Context, image: &egui::ColorImage) {
        match paste::save_pasted(image) {
            Ok(file) => {
                self.paste_files(&[file]);
                self.toast = Some(Toast::picture(ctx, image));
            }
            Err(e) => self.toast = Some(Toast::message(format!("Gambar tidak bisa ditempel: {e}"))),
        }
    }

    fn paste_files(&mut self, files: &[PathBuf]) {
        if !files.is_empty() {
            self.paste(&paste::typed(files));
        }
    }

    // ---- bagian jendela ----

    fn settings_window(&mut self, ctx: &Context) {
        if !self.settings_open {
            return;
        }
        let store = self.store.clone();
        let mut store = lock(&store);
        let (before, now) = (store.settings.clone(), store.current().clone());
        let mut open = true;
        let quiet = mix(color(now.panel), color(now.text), 0.72);
        let head = |ui: &mut Ui, text: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(text).size(12.0).color(color(now.accent)));
        };
        egui::Window::new("Pengaturan")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(Align2::RIGHT_TOP, vec2(-16.0, 48.0))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                let tall = (ctx.content_rect().height() - 150.0).max(120.0);
                egui::ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
                    head(ui, "TEMA");
                    let mut pick = None;
                    egui::Grid::new("tema").num_columns(2).spacing(vec2(10.0, 10.0)).show(ui, |ui| {
                        for (i, t) in store.themes.iter().enumerate() {
                            if theme_card(ui, t, t.name == now.name, color(now.accent)).clicked() {
                                pick = Some(t.name.clone());
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                    if let Some(name) = pick {
                        store.settings.tema = name;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Buka folder tema").clicked() {
                            let dir = store.theme_dir();
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = crate::win::open_document(&dir, "", &dir);
                        }
                        if ui.button("Muat ulang tema").clicked() {
                            store.reload();
                        }
                    });
                    let hint = "Untuk membuat tema sendiri, salin contoh di folder tema lalu ubah warnanya.";
                    ui.label(RichText::new(hint).size(12.0).color(quiet));
                    for p in &store.problems {
                        ui.label(RichText::new(p).size(12.0).color(color(now.ansi[9])));
                    }

                    head(ui, "HURUF");
                    let s = &mut store.settings;
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("huruf").selected_text(s.huruf.clone()).width(170.0).show_ui(ui, |ui| {
                            for f in &self.fonts {
                                ui.selectable_value(&mut s.huruf, f.to_string(), *f);
                            }
                        });
                        ui.add_space(8.0);
                        if ui.button("-").on_hover_text("Perkecil (Ctrl -)").clicked() {
                            s.ukuran_huruf -= 1.0;
                        }
                        ui.label(format!("{} pt", s.ukuran_huruf));
                        if ui.button("+").on_hover_text("Perbesar (Ctrl +)").clicked() {
                            s.ukuran_huruf += 1.0;
                        }
                        s.ukuran_huruf = s.ukuran_huruf.clamp(*FONT_RANGE.start(), *FONT_RANGE.end());
                    });

                    head(ui, "EFEK LAYAR");
                    ui.checkbox(&mut s.scanline, "Garis layar tabung (scanline)");
                    ui.checkbox(&mut s.glow, "Cahaya di sekitar huruf (glow)");

                    head(ui, "AGENT AI");
                    ui.checkbox(&mut s.bagi_layar, "Bagi layar otomatis saat agent AI bekerja");
                    ui.add_space(4.0);
                });
            });
        if store.settings != before {
            store.save();
        }
        drop(store);
        let escape = self.dialog.is_none() && ctx.input(|i| i.key_pressed(Key::Escape));
        if !open || escape {
            self.settings_open = false;
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = &self.dialog else { return };
        let (title, body, yes) = match dialog {
            Dialog::Paste(lines) => {
                let mut body = lines.iter().take(6).cloned().collect::<Vec<_>>().join("\n");
                if lines.len() > 6 {
                    body.push_str(&format!("\n... dan {} baris lagi", lines.len() - 6));
                }
                (format!("Tempel dan jalankan {} baris?", lines.len()), body, "Jalankan semua")
            }
            Dialog::CloseTab(id) if self.tabs.iter().any(|t| t.session.id == *id) => {
                ("Tutup tab ini?".into(), "Program di tab ini masih berjalan dan akan dihentikan.".into(), "Tutup tab")
            }
            Dialog::CloseTab(_) => {
                ("Tutup sisi ini?".into(), "Program di sisi ini masih berjalan dan akan dihentikan.".into(), "Tutup sisi")
            }
            Dialog::CloseWindow => ("Tutup RustCMD?".into(), "Masih ada program yang berjalan. Semuanya akan dihentikan.".into(), "Tutup"),
        };
        let mut answer = None;
        let shown = Modal::new(Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(title).size(15.0).strong());
            ui.add_space(4.0);
            ui.add(egui::Label::new(body).wrap());
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
                if ui.button("Batal").clicked() {
                    answer = Some(false);
                }
            });
        });
        if shown.should_close() {
            answer = Some(false);
        } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
            answer = Some(true);
        }
        let Some(yes) = answer else { return };
        let Some(dialog) = self.dialog.take() else { return };
        ctx.request_repaint();
        if !yes {
            return;
        }
        match dialog {
            Dialog::Paste(lines) => {
                let (s, _) = self.tabs[self.active].focused();
                let mut lines = lines.into_iter();
                if let Some(first) = lines.next() {
                    // Baris pertama melanjutkan yang sudah diketik.
                    s.editor.insert(&first);
                    let joined = s.editor.text();
                    s.editor.clear();
                    s.queue.push(joined);
                }
                s.queue.extend(lines);
            }
            Dialog::CloseTab(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.session.id == id) {
                    self.close_tab(i);
                }
                for t in &mut self.tabs {
                    if t.side.as_ref().is_some_and(|s| s.session.id == id) {
                        t.close_side();
                    }
                }
            }
            Dialog::CloseWindow => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

fn edit(s: &mut Session, view: &mut View, key: Key, m: Modifiers, themes: &[String]) {
    let asking = matches!(s.mode(), Mode::Asking);
    let e = &mut s.editor;
    match key {
        Key::Enter => s.enter(),
        Key::Backspace => e.backspace(m.ctrl),
        Key::Delete => e.delete(m.ctrl),
        Key::ArrowLeft => e.left(m.ctrl),
        Key::ArrowRight => e.right(m.ctrl),
        Key::Home => e.home(),
        Key::End => e.end(),
        Key::ArrowUp if !asking => e.older(),
        Key::ArrowDown if !asking => e.newer(),
        Key::Escape => e.clear(),
        Key::Tab if !asking && !m.ctrl => {
            let cwd = lock(&s.shared.state).cwd.clone();
            e.complete(&cwd, themes, m.shift);
        }
        Key::A if m.ctrl && !m.alt => {
            view.select_all(s);
            return;
        }
        _ => return,
    }
    view.to_bottom();
    view.clear_selection();
}

/// Contoh kecil sebuah tema: nama, prompt, dan palet warnanya.
fn theme_card(ui: &mut Ui, t: &Theme, chosen: bool, accent: Color32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(220.0, 58.0), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 2.0, color(t.background));
    let stroke = match (chosen, r.hovered()) {
        (true, _) => Stroke::new(2.0, accent),
        (_, true) => Stroke::new(1.0, accent),
        _ => Stroke::new(1.0, mix(color(t.background), color(t.text), 0.3)),
    };
    p.rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
    let at = rect.min + vec2(12.0, 10.0);
    p.text(at, Align2::LEFT_TOP, &t.name, FontId::monospace(13.0), color(t.text));
    if chosen {
        p.text(rect.right_top() + vec2(-10.0, 10.0), Align2::RIGHT_TOP, "dipakai", FontId::monospace(12.0), color(t.accent));
    }
    let mut x = at.x;
    for c in [t.prompt, t.branch, t.ansi[1], t.ansi[2], t.ansi[3], t.ansi[12], t.ansi[5], t.ansi[6]] {
        let dot = Rect::from_min_size(egui::pos2(x, rect.max.y - 20.0), vec2(16.0, 8.0));
        p.rect_filled(dot, 1.0, color(c));
        x += 20.0;
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[path = "bars.rs"]
mod bars;
#[path = "panes.rs"]
mod panes;

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
