//! Layar terbagi dua: sisi kedua muncul sendiri saat agent AI bekerja.

use std::sync::atomic::Ordering::SeqCst;

use eframe::egui::{
    self, Align2, CentralPanel, CursorIcon, EventFilter, FontId, Frame, Id, Rect, Sense, Stroke, Ui, UiBuilder,
    ViewportCommand, pos2, vec2,
};

use super::{App, BLINK, Tab, bold_family, mix};
use crate::session::{Session, lock};
use crate::theme::Theme;
use crate::view::{Action, Look, View, color};

const HEAD: f32 = 26.0;
const DIVIDER: f32 = 6.0;
/// Lebih sempit dari ini, layar dibagi atas-bawah supaya barisnya tetap cukup panjang.
const SIDE_BY_SIDE: f32 = 820.0;

pub(super) struct Side {
    pub session: Session,
    pub view: View,
    /// Dibuka otomatis karena agent AI, jadi boleh ditutup otomatis.
    auto: bool,
}

impl Tab {
    /// Sisi yang menerima ketikan.
    pub fn focused(&mut self) -> (&mut Session, &mut View) {
        match &mut self.side {
            Some(s) if self.on_side => (&mut s.session, &mut s.view),
            _ => (&mut self.session, &mut self.view),
        }
    }

    pub fn focused_session(&self) -> &Session {
        match &self.side {
            Some(s) if self.on_side => &s.session,
            _ => &self.session,
        }
    }

    pub fn is_busy(&self) -> bool {
        !self.session.is_idle() || self.side.as_ref().is_some_and(|s| !s.session.is_idle())
    }

    pub fn close_side(&mut self) {
        self.side = None;
        self.on_side = false;
        // Jangan dibuka lagi selama agent yang sama masih bekerja.
        self.dismissed = self.session.agent().is_some();
    }
}

impl App {
    /// Buka atau tutup sisi kedua sesuai keadaan setiap tab.
    pub(super) fn update_sides(&mut self) {
        let wanted = lock(&self.store).settings.bagi_layar;
        for i in 0..self.tabs.len() {
            let tab = &mut self.tabs[i];
            if tab.side.as_ref().is_some_and(|s| s.session.shared.closed.load(SeqCst)) {
                tab.close_side();
            }
            if tab.session.shared.closed.load(SeqCst)
                && let Some(side) = tab.side.take()
            {
                // `exit` di sisi utama: sisi kedua mengisi tab ini.
                (tab.session, tab.view, tab.on_side) = (side.session, side.view, false);
            }
            let agent = tab.session.agent();
            match &tab.side {
                None if agent.is_some() && wanted && !tab.dismissed => {
                    self.open_side(i, true);
                }
                // Agent selesai: tutup lagi, kecuali sisi itu sudah dipakai.
                Some(s) if agent.is_none() && s.auto && !s.session.used && s.session.editor.text().is_empty() => {
                    tab.side = None;
                    tab.on_side = false;
                }
                _ => {}
            }
            if agent.is_none() {
                self.tabs[i].dismissed = false;
            }
        }
    }

    fn open_side(&mut self, index: usize, auto: bool) {
        let id = self.next_id;
        self.next_id += 1;
        let tab = &mut self.tabs[index];
        let (greeting, cwd) = match tab.session.agent() {
            Some((name, cwd)) => (format!("Terminal kedua. Agent {name} bekerja di sisi sebelah."), cwd),
            None => ("Terminal kedua.".to_string(), lock(&tab.session.shared.state).cwd.clone()),
        };
        let session = Session::new(id, &cwd, self.store.clone(), self.wake.clone(), Some(&greeting));
        tab.side = Some(Side { session, view: View::default(), auto });
        tab.on_side = !auto;
    }

    /// Bagi layar, atau tutup sisi kedua.
    pub(super) fn toggle_side(&mut self) {
        match &self.tabs[self.active].side {
            None => self.open_side(self.active, false),
            Some(s) if s.session.is_idle() => self.tabs[self.active].close_side(),
            Some(s) => self.dialog = Some(super::Dialog::CloseTab(s.session.id)),
        }
    }

    pub(super) fn terminal(&mut self, ui: &mut Ui) {
        let (settings, theme) = self.look();
        let id = Id::unique("terminal");
        let free = self.dialog.is_none() && !self.settings_open;
        let window_focused = ui.input(|i| i.focused);
        let mut actions = Vec::new();
        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            let area = ui.max_rect();
            // Wadah fokus: tombol Tab, panah, dan Esc harus sampai ke terminal.
            ui.interact(area, id, Sense::focusable_noninteractive());
            let menu_open = egui::Popup::is_any_open(ui.ctx());
            if free && !menu_open {
                ui.memory_mut(|m| {
                    m.request_focus(id);
                    let all = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
                    m.set_focus_lock_filter(id, all);
                });
                self.typing(ui);
            }
            let since = self.last_key.elapsed().as_secs_f64();
            let active = (window_focused && free) || self.always_active;
            let tab = &mut self.tabs[self.active];
            let mut look = Look {
                theme: &theme,
                font: FontId::monospace(settings.ukuran_huruf),
                bold: FontId::new(settings.ukuran_huruf, bold_family()),
                scanline: settings.scanline,
                glow: settings.glow,
                active,
                cursor_on: self.always_active || (since / BLINK) as u64 % 2 == 0,
                split: tab.side.is_some(),
            };
            if tab.side.is_none() {
                let salt = tab.session.id;
                ui.scope_builder(UiBuilder::new().id_salt(salt).max_rect(area), |ui| {
                    actions = tab.view.show(ui, &mut tab.session, &look);
                });
            } else {
                let (first, second) = divide(ui, area, &mut tab.ratio, &theme);
                if free
                    && !menu_open
                    && let Some(p) = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten())
                {
                    if first.contains(p) {
                        tab.on_side = false;
                    } else if second.contains(p) {
                        tab.on_side = true;
                    }
                }
                let agent = tab.session.agent().map(|(name, _)| format!("Agent AI: {name}"));
                let on_side = tab.on_side;
                look.active = active && !on_side;
                let body = heading(ui, first, &agent.unwrap_or_else(|| "Terminal utama".into()), !on_side, &theme, None);
                let mut close = false;
                ui.scope_builder(UiBuilder::new().id_salt(tab.session.id).max_rect(body), |ui| {
                    actions = tab.view.show(ui, &mut tab.session, &look);
                });
                if let Some(s) = &mut tab.side {
                    look.active = active && on_side;
                    let body = heading(ui, second, "Terminal kedua", on_side, &theme, Some(&mut close));
                    ui.scope_builder(UiBuilder::new().id_salt(s.session.id).max_rect(body), |ui| {
                        actions.extend(s.view.show(ui, &mut s.session, &look));
                    });
                }
                if close {
                    self.toggle_side();
                }
            }
            if active {
                ui.ctx().request_repaint_after_secs((BLINK - since % BLINK) as f32 + 0.005);
            }
        });
        for a in actions {
            match a {
                Action::Copy(text) => ui.ctx().copy_text(text),
                Action::Paste => self.request_paste(ui.ctx()),
                Action::Clear => lock(&self.tabs[self.active].focused_session().shared.term).clear(),
                Action::Settings => self.settings_open = true,
                Action::Split => self.toggle_side(),
            }
        }
    }

    fn request_paste(&mut self, ctx: &egui::Context) {
        let files = crate::win::clipboard_files();
        if files.is_empty() {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
        } else {
            self.paste_files(&files);
        }
    }
}

/// Bagi dua area; garis di tengahnya bisa diseret.
fn divide(ui: &mut Ui, area: Rect, ratio: &mut f32, theme: &Theme) -> (Rect, Rect) {
    let wide = area.width() >= SIDE_BY_SIDE;
    let split = |ratio: f32| {
        if wide {
            let x = area.min.x + (area.width() - DIVIDER) * ratio;
            Rect::from_min_max(pos2(x, area.min.y), pos2(x + DIVIDER, area.max.y))
        } else {
            let y = area.min.y + (area.height() - DIVIDER) * ratio;
            Rect::from_min_max(pos2(area.min.x, y), pos2(area.max.x, y + DIVIDER))
        }
    };
    let r = ui.interact(split(*ratio), Id::unique("pembatas"), Sense::click_and_drag());
    if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
        let at = if wide { (p.x - area.min.x) / area.width() } else { (p.y - area.min.y) / area.height() };
        *ratio = at.clamp(0.25, 0.75);
    }
    if r.double_clicked() {
        *ratio = 0.5;
    }
    let bar = split(*ratio);
    let (panel, accent) = (color(theme.panel), color(theme.accent));
    let hot = r.hovered() || r.dragged();
    ui.painter().rect_filled(bar, 0.0, mix(panel, accent, if hot { 0.7 } else { 0.25 }));
    if hot {
        ui.ctx().set_cursor_icon(if wide { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
    }
    if wide {
        (Rect::from_min_max(area.min, pos2(bar.min.x, area.max.y)), Rect::from_min_max(pos2(bar.max.x, area.min.y), area.max))
    } else {
        (Rect::from_min_max(area.min, pos2(area.max.x, bar.min.y)), Rect::from_min_max(pos2(area.min.x, bar.max.y), area.max))
    }
}

/// Judul sebuah sisi; mengembalikan sisa ruang untuk terminalnya.
fn heading(ui: &mut Ui, area: Rect, title: &str, on: bool, theme: &Theme, close: Option<&mut bool>) -> Rect {
    let (panel, text, accent) = (color(theme.panel), color(theme.text), color(theme.accent));
    let bar = Rect::from_min_size(area.min, vec2(area.width(), HEAD));
    ui.painter().rect_filled(bar, 0.0, mix(panel, accent, if on { 0.14 } else { 0.0 }));
    let line = if on { Stroke::new(2.0, accent) } else { Stroke::new(1.0, mix(panel, accent, 0.4)) };
    ui.painter().hline(bar.x_range(), bar.max.y - 1.0, line);
    let ink = if on { color(theme.prompt) } else { mix(panel, text, 0.72) };
    let clip = Rect::from_min_max(bar.min, bar.max - vec2(30.0, 0.0));
    let at = pos2(bar.min.x + 12.0, bar.center().y - 1.0);
    ui.painter().with_clip_rect(clip).text(at, Align2::LEFT_CENTER, title, FontId::monospace(12.0), ink);
    if let Some(close) = close {
        let spot = Rect::from_center_size(pos2(bar.max.x - 16.0, bar.center().y - 1.0), vec2(20.0, 20.0));
        let b = ui.interact(spot, Id::unique("tutup-sisi"), Sense::click()).on_hover_text("Tutup sisi ini");
        let ink = if b.hovered() { color(theme.ansi[9]) } else { ink };
        for d in [vec2(3.0, 3.0), vec2(3.0, -3.0)] {
            ui.painter().line_segment([spot.center() - d, spot.center() + d], Stroke::new(1.4, ink));
        }
        *close = b.clicked();
    }
    Rect::from_min_max(pos2(area.min.x, bar.max.y), area.max)
}
