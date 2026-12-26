//! Menggambar satu terminal dan menangani tetikus di atasnya.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};

use crate::session::{Mode, Session, lock};
use crate::term::{Cell, Color, Line, Style};
use crate::theme::{Rgb, Theme};

const PAD: f32 = 12.0;
const BAR: f32 = 10.0;

pub fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Posisi di layar: nomor baris sejak awal sesi, dan kolom.
type Place = (usize, usize);

/// Keadaan tampilan satu tab.
#[derive(Default)]
pub struct View {
    /// Baris teratas yang terlihat; `None` berarti mengikuti baris terbaru.
    top: Option<Place>,
    selection: Option<(Place, Place)>,
    wheel: f32,
}

pub enum Action {
    Copy(String),
    Paste,
    Clear,
    Settings,
    Split,
}

pub struct Look<'a> {
    pub theme: &'a Theme,
    pub font: FontId,
    pub bold: FontId,
    pub scanline: bool,
    pub glow: bool,
    /// Terminal menerima ketikan (jendela aktif dan tidak ada dialog).
    pub active: bool,
    pub cursor_on: bool,
    /// Layar sedang dibagi dua.
    pub split: bool,
}

/// Baris yang akan digambar: isi terminal ditambah baris yang sedang diketik.
struct Content {
    lines: Vec<Line>,
    dropped: usize,
    cursor: Option<Place>,
    alt: bool,
    mouse: bool,
}

impl Content {
    fn read(session: &Session) -> Content {
        let mode = session.mode();
        let prompt = session.prompt();
        let term = lock(&session.shared.term);
        let g = &term.grid;
        let mut lines = g.lines.clone();
        let mut cursor = g.cursor_visible.then_some((g.row, g.col));
        if matches!(mode, Mode::Idle | Mode::Asking) {
            let last = lines.len() - 1;
            if matches!(mode, Mode::Idle) {
                lines[last].cells = prompt.into();
            }
            let cells = &mut lines[last].cells;
            let typed = crate::term::cells_of(&session.editor.before_cursor(), Style::default());
            let at = cells.len() + typed.len();
            cells.extend(crate::term::cells_of(&session.editor.text(), Style::default()));
            cursor = Some((last, at));
        }
        Content { lines, dropped: g.dropped, cursor, alt: term.in_alt_screen(), mouse: term.wants_mouse() }
    }

    fn text(&self, from: Place, to: Place) -> String {
        let mut out = String::new();
        for i in from.0.max(self.dropped)..=to.0 {
            let Some(line) = self.lines.get(i - self.dropped) else { break };
            let start = if i == from.0 { from.1 } else { 0 };
            let end = if i == to.0 { to.1 } else { usize::MAX };
            let part = line.text(start, end);
            if i == to.0 || line.wrapped {
                out.push_str(&part);
            } else {
                out.push_str(part.trim_end());
                out.push_str("\r\n");
            }
        }
        out.trim_end_matches(' ').to_string()
    }
}

/// Satu putaran roda untuk program layar penuh. Agent AI meminta kode tetikus;
/// program lain seperti `less` hanya mengenal tombol panah.
fn wheel_code(mouse: bool, up: bool, col: usize, row: usize) -> String {
    match (mouse, up) {
        (true, _) => format!("\x1b[<{};{col};{row}M", if up { 64 } else { 65 }),
        (false, true) => "\x1b[A".into(),
        (false, false) => "\x1b[B".into(),
    }
}

fn height_of(line: &Line, cols: usize) -> usize {
    line.cells.len().div_ceil(cols).max(1)
}

fn ordered((a, b): (Place, Place)) -> (Place, Place) {
    if a <= b { (a, b) } else { (b, a) }
}

impl View {
    pub fn to_bottom(&mut self) {
        self.top = None;
    }

    #[cfg(test)]
    pub fn at_bottom(&self) -> bool {
        self.top.is_none()
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn selected_text(&self, session: &Session) -> Option<String> {
        let (a, b) = ordered(self.selection?);
        let text = Content::read(session).text(a, b);
        (!text.is_empty()).then_some(text)
    }

    pub fn select_all(&mut self, session: &Session) {
        let c = Content::read(session);
        let last = c.lines.len() - 1;
        self.selection = Some(((c.dropped, 0), (c.dropped + last, c.lines[last].cells.len())));
    }

    /// Gulung sejumlah halaman; negatif berarti ke atas.
    pub fn page(&mut self, session: &Session, direction: isize) {
        let (cols, rows) = {
            let t = lock(&session.shared.term);
            (t.grid.cols, t.grid.rows)
        };
        let content = Content::read(session);
        self.scroll(&content, cols, rows, direction * (rows as isize - 1).max(1));
    }

    fn top_row(&self, content: &Content, cols: usize, rows: usize) -> (usize, usize) {
        let total: usize = content.lines.iter().map(|l| height_of(l, cols)).sum();
        let last = total.saturating_sub(rows);
        let Some((line, sub)) = self.top else { return (last, total) };
        let before: usize =
            content.lines.iter().take(line.saturating_sub(content.dropped)).map(|l| height_of(l, cols)).sum();
        ((before + sub).min(last), total)
    }

    fn scroll(&mut self, content: &Content, cols: usize, rows: usize, by: isize) {
        let (top, _) = self.top_row(content, cols, rows);
        self.go_to(content, cols, rows, top.saturating_add_signed(by));
    }

    fn go_to(&mut self, content: &Content, cols: usize, rows: usize, row: usize) {
        let total: usize = content.lines.iter().map(|l| height_of(l, cols)).sum();
        if row + rows >= total {
            self.top = None;
            return;
        }
        let mut left = row;
        for (i, l) in content.lines.iter().enumerate() {
            let h = height_of(l, cols);
            if left < h {
                self.top = Some((content.dropped + i, left));
                return;
            }
            left -= h;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, session: &mut Session, look: &Look<'_>) -> Vec<Action> {
        let mut actions = Vec::new();
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, color(look.theme.background));

        let sample = painter.layout_no_wrap("M".repeat(64), look.font.clone(), Color32::WHITE);
        let cell = vec2(sample.size().x / 64.0, sample.size().y.ceil());
        let inner = Rect::from_min_max(area.min + vec2(PAD, PAD), area.max - vec2(PAD + BAR, PAD));
        let cols = ((inner.width() / cell.x).floor() as usize).max(10);
        let rows = ((inner.height() / cell.y).floor() as usize).max(2);
        session.resize(cols, rows);
        let content = Content::read(session);

        self.wheel(ui, session, &content, &response, cell, (cols, rows));
        let (top, total) = self.top_row(&content, cols, rows);
        let map = Map { content: &content, top, cols, rows, cell, origin: inner.min };
        self.mouse(ui, &map, &response);
        self.menu(&response, session, look.split, &mut actions);

        self.draw_text(&painter, &map, look);
        if top + rows >= total || content.cursor.is_some() {
            draw_cursor(&painter, &map, look);
        }
        if look.scanline {
            scanlines(&painter, area);
        }
        self.scroll_bar(ui, &map, area, total, look);
        actions
    }

    fn wheel(&mut self, ui: &Ui, session: &Session, content: &Content, response: &egui::Response, cell: Vec2, (cols, rows): (usize, usize)) {
        if !response.hovered() {
            return;
        }
        self.wheel += ui.input(|i| if i.modifiers.ctrl { 0.0 } else { i.smooth_scroll_delta().y });
        // Program menggulung beberapa baris per putaran roda, jadi kirim satu kode per putaran.
        let unit = if content.mouse { ui.ctx().options(|o| o.input_options.line_scroll_speed) } else { cell.y };
        let steps = (self.wheel / unit).trunc();
        self.wheel -= steps * unit;
        if steps == 0.0 {
            return;
        }
        match session.mode() {
            Mode::Interactive(pty) if content.mouse || content.alt => {
                let at = ui.input(|i| i.pointer.hover_pos()).unwrap_or(response.rect.min) - response.rect.min - vec2(PAD, PAD);
                let col = ((at.x / cell.x) as usize).min(cols - 1) + 1;
                let row = ((at.y / cell.y) as usize).min(rows - 1) + 1;
                let code = wheel_code(content.mouse, steps > 0.0, col, row);
                pty.send(&code.repeat(steps.abs() as usize));
            }
            _ => self.scroll(content, cols, rows, -steps as isize),
        }
    }

    fn mouse(&mut self, ui: &Ui, map: &Map<'_>, response: &egui::Response) {
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let Some(pointer) = response.interact_pointer_pos() else { return };
        let primary = ui.input(|i| i.pointer.primary_down());
        if response.drag_started() && primary {
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
            let at = map.place(from);
            self.selection = Some((at, at));
        }
        if response.dragged() && primary {
            if let Some((_, end)) = &mut self.selection {
                *end = map.place(pointer);
            }
            // Menyeret melewati tepi ikut menggulung layar.
            let bottom = map.origin.y + map.rows as f32 * map.cell.y;
            if pointer.y < map.origin.y || pointer.y > bottom {
                let by = if pointer.y < map.origin.y { -1 } else { 1 };
                self.scroll(map.content, map.cols, map.rows, by);
                ui.ctx().request_repaint();
            }
        }
        if response.triple_clicked() {
            let (line, _) = map.place(pointer);
            let len = map.content.lines[line - map.content.dropped].cells.len();
            self.selection = Some(((line, 0), (line, len)));
        } else if response.double_clicked() {
            self.selection = map.word(map.place(pointer));
        } else if response.clicked() {
            self.selection = None;
        }
    }

    fn menu(&mut self, response: &egui::Response, session: &Session, split: bool, actions: &mut Vec<Action>) {
        response.context_menu(|ui| {
            let selected = self.selection.is_some_and(|(a, b)| a != b);
            if ui.add_enabled(selected, egui::Button::new("Salin")).clicked() {
                actions.extend(self.selected_text(session).map(Action::Copy));
                ui.close();
            }
            if ui.button("Tempel").clicked() {
                actions.push(Action::Paste);
                ui.close();
            }
            if ui.button("Pilih semua").clicked() {
                self.select_all(session);
                ui.close();
            }
            ui.separator();
            if ui.add_enabled(session.is_idle(), egui::Button::new("Bersihkan layar")).clicked() {
                actions.push(Action::Clear);
                ui.close();
            }
            if ui.button(if split { "Tutup sisi kedua" } else { "Bagi layar dua" }).clicked() {
                actions.push(Action::Split);
                ui.close();
            }
            if ui.button("Pengaturan").clicked() {
                actions.push(Action::Settings);
                ui.close();
            }
        });
    }

    fn draw_text(&self, painter: &Painter, map: &Map<'_>, look: &Look<'_>) {
        let picked = self.selection.filter(|(a, b)| a != b).map(ordered);
        map.each_visible(|row, index, from, cells| {
            let y = map.origin.y + row as f32 * map.cell.y;
            let line = map.content.dropped + index;
            if map.content.lines[index].rule {
                let ink = color(look.theme.muted).gamma_multiply(0.35);
                let end = map.origin.x + map.cols as f32 * map.cell.x;
                painter.hline(map.origin.x..=end, y + map.cell.y / 2.0, Stroke::new(1.0, ink));
            }
            // Latar berwarna dan seleksi, digabung untuk kolom yang bersebelahan.
            let mut start = 0;
            let fill = |i: usize| {
                let place = (line, from + i);
                if picked.is_some_and(|(a, b)| a <= place && place < b) {
                    return Some(color(look.theme.selection));
                }
                cells.get(i).and_then(|c| paint_of(c.style, look.theme).1)
            };
            for i in 0..cells.len() {
                if i + 1 == cells.len() || fill(i + 1) != fill(start) {
                    if let Some(c) = fill(start) {
                        let r = Rect::from_min_size(map.at(row, start), vec2((i + 1 - start) as f32 * map.cell.x, map.cell.y));
                        painter.rect_filled(r, 0.0, c);
                    }
                    start = i + 1;
                }
            }
            // Huruf biasa digambar per rangkaian; huruf lain satu per satu
            // supaya kolomnya tetap lurus walau berasal dari font cadangan.
            let mut i = 0;
            while i < cells.len() {
                let first = cells[i];
                let mut end = i + 1;
                if first.c.is_ascii() && first.c != '\0' {
                    while end < cells.len() && cells[end].style == first.style && cells[end].c.is_ascii() && cells[end].c != '\0' {
                        end += 1;
                    }
                }
                let text: String = cells[i..end].iter().map(|c| c.c).filter(|c| *c != '\0').collect();
                if !text.trim().is_empty() {
                    let fg = paint_of(first.style, look.theme).0;
                    let font = if first.style.bold { &look.bold } else { &look.font };
                    write(painter, map.at(row, i), &text, fg, font, look.glow);
                    if first.style.underline {
                        let x = map.origin.x + i as f32 * map.cell.x;
                        let end_x = map.origin.x + end as f32 * map.cell.x;
                        painter.hline(x..=end_x, y + map.cell.y - 1.5, Stroke::new(1.0, fg));
                    }
                }
                i = end;
            }
        });
    }

    fn scroll_bar(&mut self, ui: &Ui, map: &Map<'_>, area: Rect, total: usize, look: &Look<'_>) {
        if total <= map.rows {
            return;
        }
        let track = Rect::from_min_max(pos2(area.max.x - BAR, area.min.y), area.max);
        let response = ui.interact(track, ui.scope_id().with("gulung"), Sense::click_and_drag());
        let height = (track.height() * map.rows as f32 / total as f32).max(28.0);
        let room = track.height() - height;
        let last = (total - map.rows) as f32;
        if let Some(p) = response.interact_pointer_pos() {
            let ratio = ((p.y - track.min.y - height / 2.0) / room.max(1.0)).clamp(0.0, 1.0);
            self.go_to(map.content, map.cols, map.rows, (ratio * last).round() as usize);
        }
        let y = track.min.y + room * map.top as f32 / last;
        let strength = if response.hovered() || response.dragged() { 0.9 } else { 0.4 };
        let handle = Rect::from_min_size(pos2(track.min.x + 2.0, y), vec2(BAR - 4.0, height));
        ui.painter().rect_filled(handle, 2.0, color(look.theme.accent).gamma_multiply(strength));
    }
}

/// Hubungan antara posisi di layar dan isi terminal.
struct Map<'a> {
    content: &'a Content,
    top: usize,
    cols: usize,
    rows: usize,
    cell: Vec2,
    origin: Pos2,
}

impl Map<'_> {
    fn at(&self, row: usize, col: usize) -> Pos2 {
        self.origin + vec2(col as f32 * self.cell.x, row as f32 * self.cell.y)
    }

    /// Panggil `f(baris layar, indeks baris, kolom awal, sel)` untuk yang terlihat.
    fn each_visible(&self, mut f: impl FnMut(usize, usize, usize, &[Cell])) {
        let mut at = 0;
        for (i, line) in self.content.lines.iter().enumerate() {
            let h = height_of(line, self.cols);
            if at + h > self.top {
                for sub in 0..h {
                    let row = at + sub;
                    if row >= self.top + self.rows {
                        return;
                    }
                    if row >= self.top {
                        let from = (sub * self.cols).min(line.cells.len());
                        let to = (from + self.cols).min(line.cells.len());
                        f(row - self.top, i, from, &line.cells[from..to]);
                    }
                }
            }
            at += h;
        }
    }

    fn place(&self, p: Pos2) -> Place {
        let row = ((p.y - self.origin.y) / self.cell.y).floor().clamp(0.0, self.rows as f32 - 1.0) as usize;
        let col = ((p.x - self.origin.x) / self.cell.x).round().clamp(0.0, self.cols as f32) as usize;
        let last = self.content.lines.len() - 1;
        let mut found = (last, self.content.lines[last].cells.len());
        self.each_visible(|r, i, from, cells| {
            if r == row {
                found = (i, from + col.min(cells.len()));
            }
        });
        (self.content.dropped + found.0, found.1)
    }

    fn word(&self, (line, col): Place) -> Option<(Place, Place)> {
        let cells = &self.content.lines[line - self.content.dropped].cells;
        let part = |c: &Cell| !c.c.is_whitespace() && !"\"'<>|()[]{},;".contains(c.c);
        let col = col.min(cells.len().checked_sub(1)?);
        if !part(&cells[col]) {
            return None;
        }
        let from = cells[..col].iter().rposition(|c| !part(c)).map_or(0, |i| i + 1);
        let to = cells[col..].iter().position(|c| !part(c)).map_or(cells.len(), |i| col + i);
        Some(((line, from), (line, to)))
    }

    fn cursor(&self) -> Option<(usize, usize)> {
        let (line, col) = self.content.cursor?;
        let before: usize = self.content.lines.iter().take(line).map(|l| height_of(l, self.cols)).sum();
        let row = (before + col / self.cols).checked_sub(self.top)?;
        // Tepat di akhir baris yang penuh, kursor muncul di awal baris berikutnya.
        (row < self.rows).then_some((row, col % self.cols))
    }
}

/// Warna huruf dan latar sebuah gaya menurut tema.
fn paint_of(s: Style, t: &Theme) -> (Color32, Option<Color32>) {
    let pick = |c: Color, bold: bool| match c {
        Color::Default => None,
        Color::Index(i @ 0..=7) if bold => Some(color(t.ansi[i as usize + 8])),
        Color::Index(i @ 0..=15) => Some(color(t.ansi[i as usize])),
        Color::Index(i @ 16..=231) => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Some(Color32::from_rgb(level(i / 36), level(i / 6 % 6), level(i % 6)))
        }
        Color::Index(i) => Some(Color32::from_gray(8 + (i - 232) * 10)),
        Color::Rgb(r, g, b) => Some(Color32::from_rgb(r, g, b)),
        Color::Prompt => Some(color(t.prompt)),
        Color::Branch => Some(color(t.branch)),
        Color::Accent => Some(color(t.accent)),
        Color::User => Some(color(t.user)),
        Color::Host => Some(color(t.host)),
        Color::Muted => Some(color(t.muted)),
    };
    let mut fg = pick(s.fg, s.bold).unwrap_or(color(t.text));
    let mut bg = pick(s.bg, false);
    if s.inverse {
        let old = fg;
        fg = bg.unwrap_or(color(t.background));
        bg = Some(old);
    }
    if s.dim {
        fg = fg.gamma_multiply(0.65);
    }
    (fg, bg)
}

fn write(painter: &Painter, at: Pos2, text: &str, fg: Color32, font: &FontId, glow: bool) {
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER);
    if glow {
        let halo = fg.gamma_multiply(0.075);
        let r = (font.size * 0.1).clamp(1.0, 3.0);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
            painter.galley(at + vec2(dx, dy) * r, galley.clone(), halo);
        }
    }
    painter.galley(at, galley, fg);
}

fn draw_cursor(painter: &Painter, map: &Map<'_>, look: &Look<'_>) {
    let Some((row, col)) = map.cursor() else { return };
    let rect = Rect::from_min_size(map.at(row, col), map.cell);
    let c = color(look.theme.cursor);
    if !look.active {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, c.gamma_multiply(0.7)), StrokeKind::Inside);
        return;
    }
    if !look.cursor_on {
        return;
    }
    if look.glow {
        for grow in [2.0, 4.0] {
            painter.rect_filled(rect.expand(grow), grow, c.gamma_multiply(0.10));
        }
    }
    painter.rect_filled(rect, 0.0, c);
    let under = map.content.cursor.and_then(|(l, col)| map.content.lines.get(l)?.cells.get(col));
    if let Some(cell) = under.filter(|c| !c.c.is_whitespace() && c.c != '\0') {
        painter.text(rect.min, Align2::LEFT_TOP, cell.c, look.font.clone(), color(look.theme.background));
    }
}

fn scanlines(painter: &Painter, area: Rect) {
    let mut mesh = egui::Mesh::default();
    let shade = Color32::from_black_alpha(38);
    let mut y = area.min.y.ceil();
    while y < area.max.y {
        mesh.add_colored_rect(Rect::from_min_max(pos2(area.min.x, y), pos2(area.max.x, y + 1.0)), shade);
        y += 3.0;
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roda_untuk_program_layar_penuh() {
        assert_eq!(wheel_code(true, true, 10, 5), "\x1b[<64;10;5M");
        assert_eq!(wheel_code(true, false, 1, 1), "\x1b[<65;1;1M");
        assert_eq!(wheel_code(false, true, 10, 5), "\x1b[A");
        assert_eq!(wheel_code(false, false, 10, 5), "\x1b[B");
    }
}
