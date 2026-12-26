//! Bilah atas (tombol jendela, tab, tema, pengaturan), bilah status,
//! dan tepi jendela.

use eframe::egui::{
    self, Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Id, LayerId, Layout, Margin, Order, Panel, Pos2,
    Rect, ResizeDirection, RichText, Sense, Stroke, StrokeKind, Ui, ViewportCommand, pos2, vec2,
};

use super::{App, TITLE_HEIGHT, mix};
use crate::session::{Mode, lock};
use crate::theme::Theme;
use crate::view::color;
use crate::win;

const EDGE: f32 = 5.0;

struct Ink {
    panel: Color32,
    text: Color32,
    accent: Color32,
    prompt: Color32,
    host: Color32,
    line: Color32,
}

impl Ink {
    fn of(t: &Theme) -> Ink {
        let (panel, accent) = (color(t.panel), color(t.accent));
        Ink {
            panel,
            accent,
            text: color(t.text),
            prompt: color(t.prompt),
            host: color(t.host),
            line: mix(panel, accent, 0.5),
        }
    }
}

fn maximized(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

impl App {
    pub(super) fn tab_bar(&mut self, ui: &mut Ui) {
        let (_, theme) = self.look();
        let ink = Ink::of(&theme);
        let mut close = None;
        Panel::top("tab").frame(Frame::new().fill(ink.panel)).exact_size(TITLE_HEIGHT).show_separator_line(false).show(ui, |ui| {
            let bar = ui.max_rect();
            // Ruang kosong di bilah ini memindahkan jendela.
            let r = ui.interact(bar, Id::unique("bilah"), Sense::click_and_drag());
            let inside = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| p.y > bar.min.y + EDGE);
            if r.drag_started_by(egui::PointerButton::Primary) && inside {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if r.double_clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized(ui.ctx())));
            }
            ui.painter().hline(bar.x_range(), bar.max.y - 0.5, Stroke::new(1.0, ink.line));
            window_buttons(ui, bar);

            ui.spacing_mut().item_spacing.x = 8.0;
            let area = Rect::from_min_max(pos2(bar.min.x + 92.0, bar.min.y), pos2(bar.max.x - 12.0, bar.max.y));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(Layout::right_to_left(Align::Center)), |ui| {
                self.settings_button(ui, &ink);
                self.theme_menu(ui, &ink);
                let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                let c = if r.hovered() { ink.accent } else { ink.host };
                for d in [vec2(5.5, 0.0), vec2(0.0, 5.5)] {
                    ui.painter().line_segment([rect.center() - d, rect.center() + d], Stroke::new(1.6, c));
                }
                if r.on_hover_text("Tab baru (Ctrl+T)").clicked() {
                    self.new_tab();
                }
                let room = ui.available_rect_before_wrap();
                close = self.tabs_row(ui, room, &theme, &ink);
            });
        });
        if let Some(i) = close {
            self.ask_close_tab(i);
        }
    }

    fn tabs_row(&mut self, ui: &mut Ui, room: Rect, theme: &Theme, ink: &Ink) -> Option<usize> {
        let mut close = None;
        let gap = 4.0;
        let width = (room.width() / self.tabs.len() as f32 - gap).clamp(30.0, 190.0);
        for i in 0..self.tabs.len() {
            let min = pos2(room.min.x + i as f32 * (width + gap), room.min.y + 9.0);
            let rect = Rect::from_min_max(min, pos2(min.x + width, room.max.y - 9.0));
            if rect.min.x > room.max.x {
                break;
            }
            let on = i == self.active;
            let session = &self.tabs[i].session;
            let r = ui.interact(rect, Id::unique(("tab", session.id)), Sense::click());
            let strength = if on { 0.16 } else if r.hovered() { 0.10 } else { 0.0 };
            let round = egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 };
            ui.painter().rect_filled(rect, round, mix(ink.panel, ink.text, strength));
            if on {
                let line = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 2.0), rect.max);
                ui.painter().rect_filled(line, 0.0, ink.accent);
            }
            let mut x = rect.min.x + 12.0;
            if self.tabs[i].is_busy() {
                ui.painter().circle_filled(pos2(x + 3.0, rect.center().y), 3.0, color(theme.ansi[10]));
                x += 13.0;
            }
            let title = session.title();
            let show_close = width >= 60.0;
            let end = rect.max.x - if show_close { 26.0 } else { 4.0 };
            let clip = Rect::from_min_max(pos2(x, rect.min.y), pos2(end, rect.max.y));
            let tint = if on { ink.prompt } else { mix(ink.panel, ink.text, 0.72) };
            ui.painter().with_clip_rect(clip).text(pos2(x, rect.center().y), Align2::LEFT_CENTER, &title, FontId::monospace(13.0), tint);
            if show_close {
                let spot = Rect::from_center_size(pos2(rect.max.x - 15.0, rect.center().y), vec2(20.0, 20.0));
                let b = ui.interact(spot, Id::unique(("tutup", session.id)), Sense::click()).on_hover_text("Tutup tab (Ctrl+W)");
                let tint = if b.hovered() { color(theme.ansi[9]) } else { tint };
                for d in [vec2(3.0, 3.0), vec2(3.0, -3.0)] {
                    ui.painter().line_segment([spot.center() - d, spot.center() + d], Stroke::new(1.4, tint));
                }
                if b.clicked() {
                    close = Some(i);
                }
            }
            if r.clicked() {
                self.active = i;
            }
            if r.middle_clicked() {
                close = Some(i);
            }
            r.on_hover_text(title);
        }
        close
    }

    fn settings_button(&mut self, ui: &mut Ui, ink: &Ink) {
        let label = ui.painter().layout_no_wrap("Pengaturan".into(), FontId::monospace(13.0), ink.accent);
        let (rect, r) = ui.allocate_exact_size(vec2(label.size().x + 42.0, 28.0), Sense::click());
        let fill = if self.settings_open || r.hovered() { 0.22 } else { 0.0 };
        ui.painter().rect(rect, 5.0, mix(ink.panel, ink.accent, fill), Stroke::new(1.0, ink.line), StrokeKind::Inside);
        // Ikon: tiga penggeser.
        for (i, knob) in [2.0, -3.0, 1.0].into_iter().enumerate() {
            let c = pos2(rect.min.x + 14.0 + i as f32 * 4.5, rect.center().y);
            let line = Stroke::new(1.2, ink.accent);
            ui.painter().vline(c.x, c.y - 6.0..=c.y + 6.0, line);
            ui.painter().hline(c.x - 2.0..=c.x + 2.0, c.y + knob, Stroke::new(2.0, ink.accent));
        }
        ui.painter().galley(pos2(rect.min.x + 31.0, rect.center().y - label.size().y / 2.0), label, ink.accent);
        if r.on_hover_text("Tema, huruf, dan efek (Ctrl+,)").clicked() {
            self.settings_open = !self.settings_open;
        }
    }

    fn theme_menu(&mut self, ui: &mut Ui, ink: &Ink) {
        let mut store = lock(&self.store);
        let now = store.current().name.clone();
        let mut pick = now.clone();
        let widgets = &mut ui.visuals_mut().widgets;
        for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.open, &mut widgets.active] {
            w.bg_stroke = Stroke::new(1.0, ink.line);
            w.corner_radius = 5.into();
        }
        widgets.inactive.weak_bg_fill = ink.panel;
        egui::ComboBox::from_id_salt("pilih-tema")
            .width(130.0)
            .selected_text(RichText::new(&now).size(13.0).color(ink.prompt))
            .show_ui(ui, |ui| {
                for t in &store.themes {
                    ui.selectable_value(&mut pick, t.name.clone(), &t.name);
                }
            });
        if pick != now {
            store.settings.tema = pick;
            store.save();
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        let (settings, theme) = self.look();
        let ink = Ink::of(&theme);
        let (mode, code, running) = {
            let st = lock(&self.tabs[self.active].focused_session().shared.state);
            (st.mode.clone(), st.errorlevel, st.running.clone())
        };
        let (light, state) = match mode {
            Mode::Idle if code != 0 => (theme.ansi[9], format!("SIAP, perintah terakhir gagal (kode {code})")),
            Mode::Idle => (theme.ansi[10], "SIAP".to_string()),
            Mode::Asking => (theme.ansi[11], "MENUNGGU JAWABAN".to_string()),
            _ => (theme.ansi[11], format!("BERJALAN: {running}")),
        };
        let idle = matches!(mode, Mode::Idle);
        let frame = Frame::new().fill(ink.panel).inner_margin(Margin::symmetric(12, 0));
        Panel::bottom("status").frame(frame).exact_size(28.0).show_separator_line(false).show(ui, |ui| {
            let full = ui.max_rect().expand2(vec2(12.0, 0.0));
            ui.painter().hline(full.x_range(), full.min.y + 0.5, Stroke::new(1.0, ink.line));
            let text = |t: &str, c: Color32| egui::Label::new(RichText::new(t).size(12.0).color(c));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = win::now();
                let clock = format!("{:02}.{:02}.{:02} {}", t.wHour, t.wMinute, t.wSecond, self.zone);
                ui.add(text(&clock, ink.host));
                ui.add_space(6.0);
                // Tersusun dari kanan ke kiri.
                let hint: &[(&str, Color32)] = if idle {
                    &[("Tab", ink.accent), ("atau tekan", ink.host), ("help", ink.accent), ("Ketik", ink.host)]
                } else {
                    &[("untuk menghentikan", ink.host), ("Ctrl+C", ink.accent)]
                };
                ui.spacing_mut().item_spacing.x = 7.0;
                for (t, c) in hint {
                    ui.add(text(t, *c));
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, color(light));
                    let rest = format!("Tema: {}  Font: {} ({} pt)", theme.name, settings.huruf, settings.ukuran_huruf);
                    if idle && code == 0 {
                        ui.add(text(&state, ink.host));
                        ui.add_space(4.0);
                        ui.add(text(&rest, ink.host).truncate());
                    } else {
                        ui.add(text(&state, ink.host).truncate());
                    }
                });
            });
        });
        // Jam berdetik walau tidak ada yang diketik.
        let ms = win::now().wMilliseconds as f32;
        ui.ctx().request_repaint_after_secs((1000.0 - ms) / 1000.0 + 0.01);
    }

    /// Garis tepi berwarna tema, dan mengubah ukuran dengan menarik tepinya.
    pub(super) fn window_edge(&mut self, ctx: &Context) {
        if maximized(ctx) {
            return;
        }
        let (_, theme) = self.look();
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("tepi")));
        let line = Stroke::new(1.0, color(theme.accent).gamma_multiply(0.55));
        painter.rect_stroke(rect, 8.0, line, StrokeKind::Inside);

        let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let Some((direction, cursor)) = edge_at(rect, p) else { return };
        if ctx.input(|i| i.pointer.any_down() && !i.pointer.primary_pressed()) {
            return; // sedang menyeret sesuatu yang lain
        }
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

fn edge_at(rect: Rect, p: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    let (w, e) = (p.x < rect.min.x + EDGE, p.x > rect.max.x - EDGE);
    let (n, s) = (p.y < rect.min.y + EDGE, p.y > rect.max.y - EDGE);
    Some(match (n, s, w, e) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
        (_, true, true, _) => (ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (ResizeDirection::North, CursorIcon::ResizeNorth),
        (_, true, ..) => (ResizeDirection::South, CursorIcon::ResizeSouth),
        (_, _, true, _) => (ResizeDirection::West, CursorIcon::ResizeWest),
        (_, _, _, true) => (ResizeDirection::East, CursorIcon::ResizeEast),
        _ => return None,
    })
}

/// Tiga tombol bulat: tutup, kecilkan, besarkan.
fn window_buttons(ui: &mut Ui, bar: Rect) {
    let big = maximized(ui.ctx());
    let buttons = [
        ("Tutup", Color32::from_rgb(0xEF, 0x44, 0x44)),
        ("Kecilkan", Color32::from_rgb(0xEA, 0xB3, 0x08)),
        (if big { "Kembalikan ukuran" } else { "Besarkan" }, Color32::from_rgb(0x22, 0xC5, 0x5E)),
    ];
    let group = Rect::from_min_size(bar.min, vec2(84.0, bar.height()));
    let show = ui.rect_contains_pointer(group);
    for (i, (name, fill)) in buttons.into_iter().enumerate() {
        let c = pos2(bar.min.x + 20.0 + i as f32 * 22.0, bar.center().y);
        let r = ui.interact(Rect::from_center_size(c, vec2(22.0, 26.0)), Id::unique(("jendela", i)), Sense::click());
        ui.painter().circle_filled(c, 7.0, if r.hovered() { mix(fill, Color32::WHITE, 0.25) } else { fill });
        if show {
            let s = Stroke::new(1.4, Color32::from_black_alpha(170));
            let p = ui.painter();
            match i {
                0 => {
                    p.line_segment([c - vec2(2.6, 2.6), c + vec2(2.6, 2.6)], s);
                    p.line_segment([c - vec2(2.6, -2.6), c + vec2(2.6, -2.6)], s);
                }
                1 => {
                    p.line_segment([c - vec2(3.4, 0.0), c + vec2(3.4, 0.0)], s);
                }
                _ => {
                    p.rect_stroke(Rect::from_center_size(c, vec2(6.0, 6.0)), 0.0, s, StrokeKind::Middle);
                }
            }
        }
        if r.on_hover_text(name).clicked() {
            ui.ctx().send_viewport_cmd(match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Minimized(true),
                _ => ViewportCommand::Maximized(!big),
            });
        }
    }
}
