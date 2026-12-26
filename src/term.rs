//! Isi layar terminal: baris berwarna, gulungan ke belakang, dan kode ANSI.
//!
//! Semua keluaran satu tab ada di satu daftar baris. Program interaktif
//! memakai "layar" yang dimulai dari baris `origin`, jadi hasilnya menyambung
//! dengan keluaran sebelumnya.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use unicode_width::UnicodeWidthChar;
use vte::{Params, Parser, Perform};

const MAX_LINES: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Index(u8),
    Rgb(u8, u8, u8),
    // Warna yang mengikuti tema.
    Prompt,
    Branch,
    Accent,
    User,
    Host,
    Muted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub dim: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Style {
    pub fn fg(fg: Color) -> Style {
        Style { fg, ..Default::default() }
    }

    pub fn bold(fg: Color) -> Style {
        Style { fg, bold: true, ..Default::default() }
    }
}

/// `'\0'` mengisi kolom kedua dari huruf lebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub c: char,
    pub style: Style,
}

const BLANK: Cell = Cell {
    c: ' ',
    style: Style { fg: Color::Default, bg: Color::Default, bold: false, dim: false, underline: false, inverse: false },
};

/// Isi satu baris. Salinannya murah: isinya baru digandakan saat diubah,
/// jadi jendela bisa mengambil seluruh riwayat setiap kali menggambar.
#[derive(Clone, Debug, Default)]
pub struct Row(Arc<Vec<Cell>>);

impl Deref for Row {
    type Target = Vec<Cell>;
    fn deref(&self) -> &Vec<Cell> {
        &self.0
    }
}

impl DerefMut for Row {
    fn deref_mut(&mut self) -> &mut Vec<Cell> {
        Arc::make_mut(&mut self.0)
    }
}

impl From<Vec<Cell>> for Row {
    fn from(cells: Vec<Cell>) -> Row {
        Row(Arc::new(cells))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub cells: Row,
    /// Baris berikutnya adalah sambungan baris ini.
    pub wrapped: bool,
    /// Garis pemisah tipis selebar jendela.
    pub rule: bool,
}

pub fn cells_of(text: &str, style: Style) -> Vec<Cell> {
    let mut out = Vec::new();
    for c in text.chars() {
        match c.width() {
            Some(2) => out.extend([Cell { c, style }, Cell { c: '\0', style }]),
            Some(1) => out.push(Cell { c, style }),
            _ => {}
        }
    }
    out
}

pub struct Term {
    parser: Option<Parser>,
    pub grid: Grid,
}

pub struct Grid {
    pub lines: Vec<Line>,
    /// Jumlah baris lama yang sudah dibuang, agar posisi seleksi tetap benar.
    pub dropped: usize,
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    pub interactive: bool,
    pub cursor_visible: bool,
    pub title: Option<String>,
    pub bracketed_paste: bool,
    /// Program ingin menerima gerakan tetikus, dan memakai format SGR.
    mouse: bool,
    mouse_sgr: bool,
    /// Balasan untuk pertanyaan program, misalnya posisi kursor.
    pub replies: String,
    origin: usize,
    style: Style,
    saved: (usize, usize, Style),
    region: (usize, usize),
    wrap_next: bool,
    main_screen: Option<(Vec<Line>, usize, usize)>,
}

impl Term {
    pub fn new(cols: usize, rows: usize) -> Term {
        Term {
            parser: Some(Parser::new()),
            grid: Grid {
                lines: vec![Line::default()],
                dropped: 0,
                row: 0,
                col: 0,
                rows,
                cols,
                interactive: false,
                cursor_visible: true,
                title: None,
                bracketed_paste: false,
                mouse: false,
                mouse_sgr: false,
                replies: String::new(),
                origin: 0,
                style: Style::default(),
                saved: Default::default(),
                region: (0, rows.saturating_sub(1)),
                wrap_next: false,
                main_screen: None,
            },
        }
    }

    pub fn write(&mut self, text: &str) {
        self.write_bytes(text.as_bytes());
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let mut parser = self.parser.take().unwrap_or_default();
        parser.advance(&mut self.grid, bytes);
        self.parser = Some(parser);
        self.grid.trim();
    }

    pub fn clear(&mut self) {
        let g = &mut self.grid;
        g.dropped += g.lines.len();
        g.lines = vec![Line::default()];
        (g.row, g.col, g.origin) = (0, 0, 0);
        g.wrap_next = false;
    }

    /// Tambahkan baris jadi di akhir (untuk sambutan awal).
    pub fn push_line(&mut self, cells: Vec<Cell>, rule: bool) {
        let g = &mut self.grid;
        let last = g.lines.len() - 1;
        g.lines[last] = Line { cells: cells.into(), rule, ..Default::default() };
        g.lines.push(Line::default());
        g.row = last + 1;
    }

    /// Pastikan kursor ada di awal baris yang masih kosong.
    pub fn fresh_line(&mut self) {
        let g = &mut self.grid;
        g.row = g.lines.len() - 1;
        if !g.lines[g.row].cells.is_empty() {
            g.lines.push(Line::default());
            g.row += 1;
        }
        g.col = 0;
        g.wrap_next = false;
        g.style = Style::default();
    }

    /// Ganti baris terakhir dengan prompt dan perintahnya, lalu pindah baris.
    pub fn commit(&mut self, cells: Vec<Cell>) {
        let g = &mut self.grid;
        let last = g.lines.len() - 1;
        g.lines[last] = Line { cells: cells.into(), ..Default::default() };
        g.lines.push(Line::default());
        g.row = g.lines.len() - 1;
        g.col = 0;
        g.origin = g.row;
        g.trim();
    }

    pub fn begin_interactive(&mut self) {
        self.fresh_line();
        self.parser = Some(Parser::new());
        let g = &mut self.grid;
        g.origin = g.row;
        g.interactive = true;
        g.region = (0, g.rows - 1);
    }

    pub fn end_interactive(&mut self) {
        self.parser = Some(Parser::new());
        let g = &mut self.grid;
        g.leave_alt_screen();
        g.interactive = false;
        g.cursor_visible = true;
        g.bracketed_paste = false;
        (g.mouse, g.mouse_sgr) = (false, false);
        g.title = None;
        g.style = Style::default();
        while g.lines.len() > g.origin + 1 && g.lines.last().is_some_and(Line::is_blank) {
            g.lines.pop();
        }
        if g.lines.last().is_some_and(Line::is_blank) {
            g.lines.last_mut().unwrap().cells.clear();
        }
        self.fresh_line();
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let g = &mut self.grid;
        if g.interactive && g.row >= g.origin + rows {
            g.origin = g.row + 1 - rows;
        }
        g.cols = cols;
        g.rows = rows;
        g.region = (0, rows - 1);
        g.wrap_next = false;
        if g.main_screen.is_some() {
            g.lines.truncate(g.origin + rows);
            g.fill_to(g.origin + rows - 1);
        }
    }

    pub fn in_alt_screen(&self) -> bool {
        self.grid.main_screen.is_some()
    }

    /// Roda tetikus harus dikirim ke program, bukan menggulung riwayat kita.
    pub fn wants_mouse(&self) -> bool {
        self.grid.mouse && self.grid.mouse_sgr
    }
}

impl Line {
    pub fn is_blank(&self) -> bool {
        self.cells.iter().all(|c| c.c == ' ' && c.style.bg == Color::Default && !c.style.inverse)
    }

    /// Teks dari kolom `from` sampai sebelum `to`.
    pub fn text(&self, from: usize, to: usize) -> String {
        let to = to.min(self.cells.len());
        self.cells[from.min(to)..to].iter().map(|c| c.c).filter(|&c| c != '\0').collect()
    }
}

impl Grid {
    fn trim(&mut self) {
        // Program interaktif mengandalkan `origin`, jadi layarnya tidak ikut dibuang.
        if self.lines.len() > MAX_LINES + 1000 {
            let n = (self.lines.len() - MAX_LINES).min(if self.interactive { self.origin } else { self.row });
            self.lines.drain(..n);
            self.dropped += n;
            self.row -= n;
            self.origin = self.origin.saturating_sub(n);
        }
    }

    fn fill_to(&mut self, row: usize) {
        while self.lines.len() <= row {
            self.lines.push(Line::default());
        }
    }

    fn blank(&self) -> Cell {
        Cell { c: ' ', style: Style { bg: self.style.bg, ..Default::default() } }
    }

    fn line(&mut self) -> &mut Line {
        self.fill_to(self.row);
        &mut self.lines[self.row]
    }

    fn screen_row(&self) -> usize {
        self.row.saturating_sub(self.origin)
    }

    fn move_to(&mut self, row: usize, col: usize) {
        // Keluaran lewat pipe tidak punya layar, jadi boleh lebih panjang dari jendela.
        let floor = self.rows.saturating_sub(1);
        let last = if self.interactive { floor } else { floor.max(self.screen_row()) };
        self.row = self.origin + row.min(last);
        self.col = col.min(self.cols.saturating_sub(1));
        self.wrap_next = false;
        self.fill_to(self.row);
    }

    fn line_feed(&mut self) {
        self.wrap_next = false;
        if !self.interactive {
            self.row += 1;
            self.fill_to(self.row);
            return;
        }
        let at = self.screen_row();
        if at == self.region.1 {
            self.scroll_up(1);
        } else if at + 1 < self.rows {
            self.row += 1;
            self.fill_to(self.row);
        }
    }

    fn scroll_up(&mut self, n: usize) {
        let (top, bottom) = self.region;
        for _ in 0..n.min(self.rows) {
            self.fill_to(self.origin + bottom);
            if top == 0 && bottom + 1 == self.rows && self.main_screen.is_none() {
                // Seluruh layar bergeser: baris teratas masuk ke riwayat.
                let on_screen = self.screen_row();
                self.origin += 1;
                self.row = self.origin + on_screen;
                self.fill_to(self.origin + bottom);
            } else {
                self.lines.remove(self.origin + top);
                self.lines.insert(self.origin + bottom, Line::default());
            }
        }
    }

    fn scroll_down(&mut self, top: usize, n: usize) {
        let bottom = self.region.1;
        if top > bottom {
            return;
        }
        for _ in 0..n.min(self.rows) {
            self.fill_to(self.origin + bottom);
            self.lines.remove(self.origin + bottom);
            self.lines.insert(self.origin + top, Line::default());
        }
    }

    fn put(&mut self, c: char) {
        let Some(width) = c.width().filter(|w| *w > 0) else {
            return;
        };
        if self.interactive && (self.wrap_next || self.col + width > self.cols) {
            self.line().wrapped = true;
            self.line_feed();
            self.col = 0;
        }
        let (col, style) = (self.col, self.style);
        let line = &mut self.line().cells;
        if line.len() < col + width {
            line.resize(col + width, BLANK);
        }
        line[col] = Cell { c, style };
        if width == 2 {
            line[col + 1] = Cell { c: '\0', style };
        }
        self.col += width;
        if self.interactive && self.col >= self.cols {
            self.col = self.cols - 1;
            self.wrap_next = true;
        }
    }

    fn erase(&mut self, from: usize, to: usize) {
        let blank = self.blank();
        let cells = &mut self.line().cells;
        if blank == BLANK && to >= cells.len() {
            cells.truncate(from);
            return;
        }
        if cells.len() < to {
            cells.resize(to, BLANK);
        }
        for c in &mut cells[from..to] {
            *c = blank;
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let row = self.row;
        match mode {
            0 => {
                self.erase(self.col, self.cols.max(self.col));
                self.lines.truncate(row + 1);
            }
            1 => {
                for l in &mut self.lines[self.origin..row] {
                    l.cells.clear();
                }
                self.erase(0, self.col + 1);
            }
            2 => {
                self.lines.truncate(self.origin.max(1));
                self.fill_to(row.max(self.origin));
                for l in &mut self.lines[self.origin..] {
                    l.cells.clear();
                }
            }
            _ => {}
        }
        if self.main_screen.is_some() {
            self.fill_to(self.origin + self.rows - 1);
        }
    }

    fn enter_alt_screen(&mut self) {
        if self.main_screen.is_none() && self.interactive {
            self.fill_to(self.origin);
            let screen = self.lines.split_off(self.origin);
            self.main_screen = Some((screen, self.screen_row(), self.col));
            self.fill_to(self.origin + self.rows - 1);
        }
    }

    fn leave_alt_screen(&mut self) {
        if let Some((screen, row, col)) = self.main_screen.take() {
            self.lines.truncate(self.origin);
            self.lines.extend(screen);
            self.region = (0, self.rows - 1);
            self.move_to(row, col);
        }
    }

    fn sgr(&mut self, params: &Params) {
        let flat: Vec<u16> = params.iter().flatten().copied().collect();
        let mut i = 0;
        let s = &mut self.style;
        while i < flat.len().max(1) {
            match flat.get(i).copied().unwrap_or(0) {
                0 => *s = Style::default(),
                1 => s.bold = true,
                2 => s.dim = true,
                4 => s.underline = true,
                7 => s.inverse = true,
                22 => (s.bold, s.dim) = (false, false),
                24 => s.underline = false,
                27 => s.inverse = false,
                n @ 30..=37 => s.fg = Color::Index(n as u8 - 30),
                n @ 40..=47 => s.bg = Color::Index(n as u8 - 40),
                n @ 90..=97 => s.fg = Color::Index(n as u8 - 82),
                n @ 100..=107 => s.bg = Color::Index(n as u8 - 92),
                39 => s.fg = Color::Default,
                49 => s.bg = Color::Default,
                n @ (38 | 48) => {
                    let color = match flat.get(i + 1) {
                        Some(5) => {
                            i += 2;
                            flat.get(i).map(|&c| Color::Index(c as u8))
                        }
                        Some(2) => {
                            i += 4;
                            match flat.get(i - 2..=i) {
                                Some(&[r, g, b]) => Some(Color::Rgb(r as u8, g as u8, b as u8)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some(c) = color {
                        if n == 38 { s.fg = c } else { s.bg = c }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

impl Perform for Grid {
    fn print(&mut self, c: char) {
        self.put(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' | 0x0b | 0x0c => {
                if !self.interactive {
                    self.col = 0; // keluaran lewat pipe sering hanya memakai \n
                }
                self.line_feed();
            }
            b'\r' => {
                self.col = 0;
                self.wrap_next = false;
            }
            0x08 => {
                self.col = self.col.saturating_sub(1);
                self.wrap_next = false;
            }
            b'\t' => {
                let next = (self.col / 8 + 1) * 8;
                if self.interactive {
                    self.col = next.min(self.cols - 1);
                } else {
                    while self.col < next {
                        self.put(' ');
                    }
                }
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, inter: &[u8], _ignore: bool, action: char) {
        let raw = |i: usize| params.iter().nth(i).and_then(|p| p.first()).copied().unwrap_or(0);
        let n = raw(0).max(1) as usize;
        match (inter, action) {
            ([], 'm') => self.sgr(params),
            ([], 'H' | 'f') => self.move_to(n - 1, raw(1).max(1) as usize - 1),
            ([], 'A') => self.move_to(self.screen_row().saturating_sub(n), self.col),
            ([], 'B' | 'e') => self.move_to(self.screen_row() + n, self.col),
            ([], 'C' | 'a') => {
                self.col = (self.col + n).min(self.cols.saturating_sub(1));
                self.wrap_next = false;
            }
            ([], 'D') => {
                self.col = self.col.saturating_sub(n);
                self.wrap_next = false;
            }
            ([], 'E') => self.move_to(self.screen_row() + n, 0),
            ([], 'F') => self.move_to(self.screen_row().saturating_sub(n), 0),
            ([], 'G' | '`') => {
                self.col = (n - 1).min(self.cols.saturating_sub(1));
                self.wrap_next = false;
            }
            ([], 'd') => self.move_to(n - 1, self.col),
            ([], 'J') => self.erase_display(raw(0)),
            ([], 'K') => {
                let end = self.cols.max(self.line().cells.len()).max(self.col);
                match raw(0) {
                    0 => self.erase(self.col, end),
                    1 => self.erase(0, self.col + 1),
                    _ => self.erase(0, end),
                }
            }
            ([], 'X') => {
                let to = (self.col + n).min(self.cols.max(self.col));
                self.erase(self.col, to);
            }
            ([], 'P') => {
                let col = self.col;
                let cells = &mut self.line().cells;
                let to = (col + n).min(cells.len());
                if col < to {
                    cells.drain(col..to);
                }
            }
            ([], '@') => {
                let (col, cols) = (self.col, self.cols);
                let blank = self.blank();
                let cells = &mut self.line().cells;
                if col < cells.len() {
                    cells.splice(col..col, std::iter::repeat_n(blank, n.min(cols)));
                    cells.truncate(cols);
                }
            }
            ([], 'L') if self.interactive => self.scroll_down(self.screen_row(), n),
            ([], 'M') if self.interactive => {
                let (top, bottom) = (self.screen_row(), self.region.1);
                for _ in 0..if top <= bottom { n.min(self.rows) } else { 0 } {
                    self.fill_to(self.origin + bottom);
                    self.lines.remove(self.origin + top);
                    self.lines.insert(self.origin + bottom, Line::default());
                }
            }
            ([], 'S') if self.interactive => self.scroll_up(n),
            ([], 'T') if self.interactive => self.scroll_down(self.region.0, n),
            ([], 'r') => {
                let bottom = if raw(1) == 0 { self.rows } else { (raw(1) as usize).min(self.rows) };
                if n < bottom {
                    self.region = (n - 1, bottom - 1);
                    self.move_to(0, 0);
                }
            }
            ([], 's') => self.saved = (self.screen_row(), self.col, self.style),
            ([], 'u') => {
                let (r, c, _) = self.saved;
                self.move_to(r, c);
            }
            ([], 'n') if self.interactive && raw(0) == 6 => {
                let reply = format!("\x1b[{};{}R", self.screen_row() + 1, self.col + 1);
                self.replies.push_str(&reply);
            }
            ([], 'c') if self.interactive => self.replies.push_str("\x1b[?61;22c"),
            ([b'?'], 'h' | 'l') => {
                let on = action == 'h';
                for p in params.iter().flatten() {
                    match p {
                        25 => self.cursor_visible = on,
                        2004 => self.bracketed_paste = on,
                        1000 | 1002 | 1003 => self.mouse = on,
                        1006 => self.mouse_sgr = on,
                        47 | 1047 | 1049 if on => self.enter_alt_screen(),
                        47 | 1047 | 1049 => self.leave_alt_screen(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, inter: &[u8], _ignore: bool, byte: u8) {
        match (inter, byte) {
            ([], b'7') => self.saved = (self.screen_row(), self.col, self.style),
            ([], b'8') => {
                let (r, c, s) = self.saved;
                self.move_to(r, c);
                self.style = s;
            }
            ([], b'M') if self.interactive => {
                if self.screen_row() == self.region.0 {
                    self.scroll_down(self.region.0, 1);
                } else {
                    self.move_to(self.screen_row().saturating_sub(1), self.col);
                }
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell: bool) {
        if let [b"0" | b"2", text @ ..] = params {
            let title = text.iter().map(|t| String::from_utf8_lossy(t)).collect::<Vec<_>>().join(";");
            self.title = (!title.is_empty()).then_some(title);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(t: &Term) -> Vec<String> {
        t.grid.lines.iter().map(|l| l.text(0, usize::MAX).trim_end().to_string()).collect()
    }

    #[test]
    fn teks_warna_dan_ganti_baris() {
        let mut t = Term::new(80, 25);
        t.write("satu\n\x1b[31mdua\x1b[0m tiga\r\nempat");
        assert_eq!(lines(&t), ["satu", "dua tiga", "empat"]);
        assert_eq!(t.grid.lines[1].cells[0].style.fg, Color::Index(1));
        assert_eq!(t.grid.lines[1].cells[4].style.fg, Color::Default);
    }

    #[test]
    fn kemajuan_dengan_carriage_return() {
        let mut t = Term::new(80, 25);
        t.write("10%\r20%\r100%\n");
        assert_eq!(lines(&t), ["100%", ""]);
    }

    #[test]
    fn layar_interaktif_tidak_menghapus_keluaran_lama() {
        let mut t = Term::new(20, 3);
        t.write("lama\n");
        t.begin_interactive();
        t.write("\x1b[2J\x1b[Ha\r\nb\r\nc\r\nd");
        assert_eq!(lines(&t), ["lama", "a", "b", "c", "d"]);
        // Layar bergeser satu baris: baris pertama layar sekarang "b".
        t.write("\x1b[1;1HX");
        assert_eq!(lines(&t), ["lama", "a", "X", "c", "d"]);
        t.end_interactive();
        assert_eq!(lines(&t), ["lama", "a", "X", "c", "d", ""]);
    }

    #[test]
    fn layar_penuh_mengembalikan_isi() {
        let mut t = Term::new(20, 4);
        t.begin_interactive();
        t.write("isi\r\n\x1b[?1049h\x1b[2J\x1b[Heditor");
        assert!(t.in_alt_screen());
        assert_eq!(lines(&t), ["editor", "", "", ""]);
        t.write("\x1b[?1049l");
        t.end_interactive();
        assert_eq!(lines(&t), ["isi", ""]);
    }

    #[test]
    fn program_meminta_tetikus() {
        let mut t = Term::new(20, 4);
        t.begin_interactive();
        t.write("\x1b[?1049h\x1b[?1000h");
        assert!(!t.wants_mouse()); // format lama tidak didukung
        t.write("\x1b[?1003;1006h");
        assert!(t.wants_mouse());
        t.write("\x1b[?1003l");
        assert!(!t.wants_mouse());
        // Program yang berhenti mendadak tidak meninggalkan mode ini.
        t.write("\x1b[?1000h");
        t.end_interactive();
        assert!(!t.wants_mouse());
    }

    #[test]
    fn baris_panjang_disambung_dan_huruf_lebar() {
        let mut t = Term::new(4, 5);
        t.begin_interactive();
        t.write("abcdef");
        assert_eq!(lines(&t), ["abcd", "ef"]);
        assert!(t.grid.lines[0].wrapped);
        t.write("\r\n漢字");
        assert_eq!(t.grid.lines[2].cells.len(), 4);
    }

    #[test]
    fn menjawab_posisi_kursor() {
        let mut t = Term::new(20, 5);
        t.begin_interactive();
        t.write("ab\x1b[6n");
        assert_eq!(t.grid.replies, "\x1b[1;3R");
    }

    #[test]
    fn kode_aneh_tidak_membuat_macet() {
        let mut t = Term::new(5, 2);
        for on in [false, true] {
            if on {
                t.begin_interactive();
            }
            t.write("\x1b[999;999H\x1b[5L\x1b[9M\x1b[99S\x1b[99T\x1b[2;1r\x1b[1J\x1b[0J\x1b[99X\x1b[99P\x1b[99@\x1bM\x1b[1K\x1b[u\x1b8xyz\x1b[38;2m\x1b[48;5m\x1b[3J");
            t.write("\x1b[?1049h\x1b[2J\x1b[99Bq\x1b[?1049l\t\t\t\x08");
        }
        t.end_interactive();
        assert!(t.grid.row < t.grid.lines.len());
    }

    #[test]
    fn riwayat_dibatasi() {
        let mut t = Term::new(80, 25);
        for i in 0..30_000 {
            t.write(&format!("{i}\n"));
        }
        assert!(t.grid.lines.len() <= MAX_LINES + 1001);
        assert_eq!(lines(&t)[t.grid.lines.len() - 2], "29999");
    }
}
