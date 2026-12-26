//! Tema bawaan, tema buatan pengguna (TOML), dan pengaturan yang tersimpan.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::win::explain;

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub background: Rgb,
    pub panel: Rgb,
    pub text: Rgb,
    pub prompt: Rgb,
    pub branch: Rgb,
    pub accent: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    /// Nama pengguna dan nama komputer di prompt.
    pub user: Rgb,
    pub host: Rgb,
    /// Teks pelengkap yang tidak menonjol.
    pub muted: Rgb,
    pub ansi: [Rgb; 16],
    pub custom: bool,
}

const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Urutan: latar, panel, teks, prompt, cabang, aksen, kursor, seleksi,
/// pengguna, komputer, redup.
fn make(name: &str, c: [u32; 11], ansi: [u32; 16]) -> Theme {
    let c = c.map(hex);
    Theme {
        name: name.into(),
        background: c[0],
        panel: c[1],
        text: c[2],
        prompt: c[3],
        branch: c[4],
        accent: c[5],
        cursor: c[6],
        selection: c[7],
        user: c[8],
        host: c[9],
        muted: c[10],
        ansi: ansi.map(hex),
        custom: false,
    }
}

pub fn builtin_themes() -> Vec<Theme> {
    vec![
        make(
            "Matrix",
            [0x040B06, 0x08140B, 0x7DE88F, 0x2BFF62, 0xC6FF5E, 0x2BFF62, 0x6BFF90, 0x14592A, 0x2BFF62, 0xC6FF5E, 0x5FA873],
            [
                0x0C1A10, 0xFF6B5E, 0x2BD957, 0xC9E265, 0x35B08A, 0x8FD18A, 0x4FE0B0, 0xA9E8B4,
                0x4C7A57, 0xFF9185, 0x5CFF85, 0xE6FF8A, 0x5FE0B4, 0xB5F5A8, 0x8CFFD6, 0xE4FFE9,
            ],
        ),
        make(
            "Amber CRT",
            [0x120A02, 0x1C1105, 0xFFB84D, 0xFFD27A, 0xFF8A3D, 0xFFA91F, 0xFFC95C, 0x6B4210, 0xFF8A3D, 0xFFD27A, 0xB98242],
            [
                0x241607, 0xFF6A3D, 0xD9A62B, 0xFFC93D, 0xC98A3A, 0xE8874F, 0xE0B469, 0xFFD699,
                0x8F6530, 0xFF8F66, 0xF2C450, 0xFFE07A, 0xFFD08A, 0xFFAE80, 0xFFDDA0, 0xFFF1D6,
            ],
        ),
        make(
            "Cyberpunk",
            [0x0F061C, 0x190A2C, 0xE6DDF8, 0x00F0FF, 0xFCEE0A, 0xFF1078, 0xFF1078, 0x5B1F7A, 0xFF1078, 0xFCEE0A, 0xA566FF],
            [
                0x1E1233, 0xFF4365, 0x1FE5A0, 0xFCEE0A, 0x4B8DFF, 0xFF4FA3, 0x00D9E8, 0xD6CCEC,
                0x7A66A3, 0xFF7089, 0x6BFFC4, 0xFFF76B, 0x7FB0FF, 0xFF8AC4, 0x6BF7FF, 0xFFFFFF,
            ],
        ),
        make(
            "Dracula",
            [0x282A36, 0x21222C, 0xF8F8F2, 0x50FA7B, 0xFF79C6, 0xBD93F9, 0xF8F8F2, 0x44475A, 0xFF79C6, 0xF1FA8C, 0x9AA5D1],
            [
                0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2,
                0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF,
            ],
        ),
        make(
            "Nord",
            [0x2E3440, 0x272C36, 0xD8DEE9, 0x88C0D0, 0xA3BE8C, 0x88C0D0, 0xD8DEE9, 0x4C566A, 0xA3BE8C, 0xEBCB8B, 0xA0ABC0],
            [
                0x3B4252, 0xE0808A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0,
                0x7B88A1, 0xE79AA2, 0xB5CCA1, 0xF0D8A4, 0x9CB8D4, 0xC7A6C1, 0x8FBCBB, 0xECEFF4,
            ],
        ),
        make(
            "CMD Klasik",
            [0x0C0C0C, 0x1A1A1A, 0xCCCCCC, 0xCCCCCC, 0xF9F1A5, 0xCCCCCC, 0xF2F2F2, 0x3A5A8C, 0xCCCCCC, 0xCCCCCC, 0x8A8A8A],
            [
                0x0C0C0C, 0xE74856, 0x13A10E, 0xC19C00, 0x3B78FF, 0xB4009E, 0x3A96DD, 0xCCCCCC,
                0x767676, 0xE74856, 0x16C60C, 0xF9F1A5, 0x6A9BFF, 0xD65BC6, 0x61D6D6, 0xF2F2F2,
            ],
        ),
    ]
}

// ---- tema dari file ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    nama: String,
    dasar: Option<String>,
    #[serde(default)]
    warna: Colors,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Colors {
    latar: Option<String>,
    panel: Option<String>,
    teks: Option<String>,
    prompt: Option<String>,
    cabang: Option<String>,
    aksen: Option<String>,
    kursor: Option<String>,
    seleksi: Option<String>,
    pengguna: Option<String>,
    komputer: Option<String>,
    redup: Option<String>,
    ansi: Option<Vec<String>>,
}

pub const EXAMPLE: &str = r##"# Contoh tema untuk RustCMD.
# Salin file ini dengan nama lain, ubah isinya, lalu buka Pengaturan dan pilih
# "Muat ulang tema". Warna ditulis sebagai "#RRGGBB".
# Warna yang tidak ditulis diambil dari tema "dasar".

nama = "Laut Malam"
dasar = "Nord"

[warna]
latar   = "#071A2B"   # latar belakang
panel   = "#0B2438"   # bilah tab dan jendela pengaturan
teks    = "#CFE8F5"   # teks biasa
prompt  = "#4FD1C5"   # folder aktif
cabang  = "#F6AD55"   # branch git
aksen   = "#4FD1C5"   # penanda tab aktif dan judul
kursor  = "#F6AD55"
seleksi = "#1F4E6B"   # latar teks yang dipilih
pengguna = "#F6AD55"  # nama pengguna di prompt
komputer = "#CFE8F5"  # tulisan rustcmd di prompt
redup    = "#7FA6BC"  # teks pelengkap

# Opsional: 16 warna untuk program lain. Urutannya hitam, merah, hijau, kuning,
# biru, ungu, sian, putih, lalu delapan versi terangnya.
# ansi = ["#000000", "#FF5555", ...]
"##;

fn parse_hex(s: &str) -> Result<Rgb, String> {
    let digits = s.trim().trim_start_matches('#');
    match u32::from_str_radix(digits, 16) {
        Ok(v) if digits.len() == 6 => Ok(hex(v)),
        _ => Err(format!("warna \"{s}\" tidak sah; tulis seperti \"#1A2B3C\"")),
    }
}

pub fn parse_theme(text: &str, known: &[Theme]) -> Result<Theme, String> {
    let file: ThemeFile = toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start.min(text.len())].lines().count().max(1));
        let reason = e.message().lines().next().unwrap_or_default().to_string();
        match line {
            Some(n) => format!("baris {n}: {reason}"),
            None => reason,
        }
    })?;
    if file.nama.trim().is_empty() {
        return Err("nama tema belum diisi".into());
    }
    let base = file.dasar.as_deref().unwrap_or("Matrix");
    let mut t = find(known, base).ok_or_else(|| format!("tema dasar \"{base}\" tidak ada"))?.clone();
    t.name = file.nama.trim().to_string();
    t.custom = true;
    let w = file.warna;
    for (value, slot) in [
        (w.latar, &mut t.background),
        (w.panel, &mut t.panel),
        (w.teks, &mut t.text),
        (w.prompt, &mut t.prompt),
        (w.cabang, &mut t.branch),
        (w.aksen, &mut t.accent),
        (w.kursor, &mut t.cursor),
        (w.seleksi, &mut t.selection),
        (w.pengguna, &mut t.user),
        (w.komputer, &mut t.host),
        (w.redup, &mut t.muted),
    ] {
        if let Some(v) = value {
            *slot = parse_hex(&v)?;
        }
    }
    if let Some(list) = w.ansi {
        if list.len() != 16 {
            return Err(format!("ansi harus berisi 16 warna, sekarang {}", list.len()));
        }
        for (slot, v) in t.ansi.iter_mut().zip(&list) {
            *slot = parse_hex(v)?;
        }
    }
    Ok(t)
}

fn slug(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Cari menurut nama lengkap, atau awalan yang hanya cocok dengan satu tema.
fn find<'a>(themes: &'a [Theme], name: &str) -> Option<&'a Theme> {
    let want = slug(name);
    if want.is_empty() {
        return None;
    }
    if let Some(t) = themes.iter().find(|t| slug(&t.name) == want) {
        return Some(t);
    }
    let mut near = themes.iter().filter(|t| slug(&t.name).starts_with(&want));
    match (near.next(), near.next()) {
        (Some(t), None) => Some(t),
        _ => None,
    }
}

// ---- pengaturan ----

pub const FONT_DEFAULT: f32 = 14.0;
pub const FONT_RANGE: std::ops::RangeInclusive<f32> = 8.0..=40.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tema: String,
    pub huruf: String,
    pub ukuran_huruf: f32,
    pub scanline: bool,
    pub glow: bool,
    /// Bagi layar otomatis saat agent AI bekerja.
    pub bagi_layar: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tema: "Cyberpunk".into(),
            huruf: "JetBrains Mono".into(),
            ukuran_huruf: FONT_DEFAULT,
            scanline: true,
            glow: true,
            bagi_layar: true,
        }
    }
}

pub struct Store {
    dir: PathBuf,
    /// Jangan menulis apa pun ke disk (dipakai saat mengambil gambar layar).
    read_only: bool,
    pub settings: Settings,
    pub themes: Vec<Theme>,
    /// Masalah yang perlu diketahui pengguna, misalnya file tema yang salah.
    pub problems: Vec<String>,
}

impl Store {
    pub fn default_dir() -> PathBuf {
        let from = |k: &str| std::env::var_os(k).map(PathBuf::from);
        from("RUSTCMD_DATA")
            .or_else(|| from("APPDATA").map(|d| d.join("RustCMD")))
            .unwrap_or_else(|| std::env::temp_dir().join("RustCMD"))
    }

    pub fn open(dir: &Path, read_only: bool) -> Store {
        let text = fs::read_to_string(dir.join("pengaturan.toml")).unwrap_or_default();
        let mut settings: Settings = toml::from_str(&text).unwrap_or_default();
        settings.ukuran_huruf = if settings.ukuran_huruf.is_finite() {
            settings.ukuran_huruf.clamp(*FONT_RANGE.start(), *FONT_RANGE.end())
        } else {
            FONT_DEFAULT
        };
        let mut store = Store { dir: dir.into(), read_only, settings, themes: Vec::new(), problems: Vec::new() };
        store.reload();
        store
    }

    pub fn theme_dir(&self) -> PathBuf {
        self.dir.join("tema")
    }

    /// Baca ulang folder tema. Folder dan contohnya dibuat jika belum ada.
    pub fn reload(&mut self) {
        self.problems.clear();
        let dir = self.theme_dir();
        if !dir.exists() && !self.read_only {
            let made = fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join("laut-malam.toml"), EXAMPLE));
            if let Err(e) = made {
                self.problems.push(format!("Folder tema tidak bisa dibuat: {}.", explain(&e)));
            }
        }
        let mut themes = builtin_themes();
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .map(|r| r.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        files.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")));
        files.sort();
        for f in files {
            let shown = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let theme = fs::read_to_string(&f)
                .map_err(|e| explain(&e))
                .and_then(|text| parse_theme(text.trim_start_matches('\u{feff}'), &themes));
            match theme {
                Ok(t) if themes.iter().any(|o| slug(&o.name) == slug(&t.name)) => {
                    self.problems.push(format!("{shown}: nama \"{}\" sudah dipakai tema lain.", t.name));
                }
                Ok(t) => themes.push(t),
                Err(m) => self.problems.push(format!("{shown}: {m}.")),
            }
        }
        self.themes = themes;
    }

    pub fn current(&self) -> &Theme {
        find(&self.themes, &self.settings.tema).unwrap_or(&self.themes[0])
    }

    /// Prompt singkat ala CMD, tanpa nama pengguna.
    pub fn classic_prompt(&self) -> bool {
        self.current().name == "CMD Klasik"
    }

    pub fn choose(&mut self, name: &str) -> Result<String, String> {
        if find(&self.themes, name).is_none() {
            self.reload(); // mungkin file temanya baru saja dibuat
        }
        let Some(t) = find(&self.themes, name) else {
            return Err(format!("Tema '{name}' tidak ditemukan.\n{}", self.list()));
        };
        self.settings.tema = t.name.clone();
        self.save();
        Ok(format!("Tema sekarang: {}", self.settings.tema))
    }

    pub fn list(&self) -> String {
        let now = &self.current().name;
        let mut out = String::from("Tema yang tersedia:");
        for t in &self.themes {
            let mark = if t.name == *now { '*' } else { ' ' };
            let own = if t.custom { "  (buatan sendiri)" } else { "" };
            out.push_str(&format!("\n {mark} {}{own}", t.name));
        }
        for p in &self.problems {
            out.push_str(&format!("\n ! {p}"));
        }
        out.push_str("\n\nPakai: theme <nama>");
        out
    }

    pub fn save(&mut self) {
        if self.read_only {
            return;
        }
        // Tulis ke file sementara dulu supaya pengaturan lama tidak rusak di tengah jalan.
        let file = self.dir.join("pengaturan.toml");
        let temp = self.dir.join(format!("pengaturan.{}.tmp", std::process::id()));
        let text = toml::to_string(&self.settings).unwrap_or_default();
        let done = fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(&temp, text))
            .and_then(|()| fs::rename(&temp, &file));
        if let Err(e) = done {
            self.problems.push(format!("Pengaturan tidak tersimpan: {}.", explain(&e)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enam_tema_bawaan() {
        let names: Vec<_> = builtin_themes().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["Matrix", "Amber CRT", "Cyberpunk", "Dracula", "Nord", "CMD Klasik"]);
    }

    #[test]
    fn teks_tema_bawaan_mudah_dibaca() {
        let light = |c: Rgb| {
            let f = |v: u8| {
                let v = v as f64 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        for t in builtin_themes() {
            let checks = [
                ("teks", t.text),
                ("prompt", t.prompt),
                ("cabang", t.branch),
                ("pengguna", t.user),
                ("komputer", t.host),
                ("redup", t.muted),
                ("galat", t.ansi[1]),
                ("folder", t.ansi[12]),
            ];
            for (what, c) in checks {
                let (a, b) = (light(c), light(t.background));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{} {what}: {ratio:.1}", t.name);
            }
        }
    }

    #[test]
    fn contoh_tema_sah() {
        let t = parse_theme(EXAMPLE, &builtin_themes()).unwrap();
        assert_eq!((t.name.as_str(), t.background), ("Laut Malam", [0x07, 0x1A, 0x2B]));
        assert!(t.custom);
    }

    #[test]
    fn tema_salah_diberi_alasan() {
        let known = builtin_themes();
        for bad in ["", "nama = ", "nama = \"A\"\ndasar = \"zzz\"", "nama = \"A\"\n[warna]\nlatar = \"merah\"", "nama = \"A\"\n[warna]\nansi = [\"#000000\"]", "nama = \"A\"\n[warna]\nsalahketik = \"#000000\""] {
            assert!(!parse_theme(bad, &known).unwrap_err().is_empty(), "{bad}");
        }
    }

    #[test]
    fn pilihan_tersimpan_dan_tema_sendiri_terbaca() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = Store::open(tmp.path(), false);
        assert_eq!(s.current().name, "Cyberpunk");
        s.choose("cmd-klasik").unwrap();
        s.settings.ukuran_huruf = 20.0;
        s.save();
        assert!(s.choose("tidak ada").is_err());

        fs::write(s.theme_dir().join("saya.toml"), "nama = \"Punyaku\"\n[warna]\nlatar = \"#010203\"").unwrap();
        fs::write(s.theme_dir().join("rusak.toml"), "nama = 5").unwrap();
        let mut s = Store::open(tmp.path(), false);
        assert_eq!((s.current().name.as_str(), s.settings.ukuran_huruf), ("CMD Klasik", 20.0));
        assert_eq!(s.problems.len(), 1);
        s.choose("punya").unwrap();
        assert_eq!(s.current().background, [1, 2, 3]);
    }

    #[test]
    fn mode_baca_saja_tidak_menulis() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = Store::open(tmp.path(), true);
        s.choose("nord").unwrap();
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
    }
}
