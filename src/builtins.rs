//! Perintah bawaan, semuanya ditulis sendiri (tidak lewat cmd.exe).

use std::fs::{self, DirEntry, File, Metadata};
use std::io::{self, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::SYSTEMTIME;

use crate::decode::{Decoder, decode_file};
use crate::parser::{Ch, plain, split_words};
use crate::shell::{In, Io, Shell};
use crate::win::{self, explain};

pub enum Stop {
    Message(String),
    /// Berhenti tanpa pesan: dibatalkan, atau penerima pipe sudah selesai.
    Quiet,
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Stop {
        match e.kind() {
            io::ErrorKind::BrokenPipe => Stop::Quiet,
            _ => Stop::Message(format!("Gagal menulis: {}.", explain(&e))),
        }
    }
}

impl From<String> for Stop {
    fn from(m: String) -> Stop {
        Stop::Message(m)
    }
}

type Res = Result<i32, Stop>;

fn stop<T>(m: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Message(m.into()))
}

/// Nama utama, nama lain, cara pakai, keterangan singkat, keterangan tambahan.
struct Info {
    name: &'static str,
    aliases: &'static [&'static str],
    usage: &'static str,
    short: &'static str,
    detail: &'static str,
}

const INFO: &[Info] = &[
    Info { name: "cd", aliases: &["chdir"], usage: "cd [folder]", short: "Pindah folder, atau tampilkan folder aktif.",
        detail: "cd ..          naik satu folder\ncd \\           ke akar drive\nBisa langsung pindah drive, dengan atau tanpa /d. Spasi tidak perlu tanda kutip." },
    Info { name: "dir", aliases: &[], usage: "dir [folder|pola] [/b] [/w] [/s] [/a[:atribut]] [/o[:urutan]]", short: "Tampilkan isi folder.",
        detail: "/b  hanya nama\n/w  beberapa kolom\n/s  termasuk subfolder\n/a  termasuk yang tersembunyi; /ad hanya folder, /a-d hanya file, /ah tersembunyi\n/o  urutkan: n nama, e jenis, s ukuran, d tanggal, g folder dulu; pakai - untuk membalik, misalnya /o-d" },
    Info { name: "cls", aliases: &[], usage: "cls", short: "Bersihkan layar.", detail: "" },
    Info { name: "echo", aliases: &[], usage: "echo [teks | on | off]", short: "Tampilkan teks, atau tampilkan/sembunyikan prompt.",
        detail: "echo.  menampilkan baris kosong\necho off menyembunyikan prompt; echo on menampilkannya lagi." },
    Info { name: "type", aliases: &[], usage: "type file [file ...]", short: "Tampilkan isi file teks.", detail: "Boleh memakai pola, misalnya: type *.txt" },
    Info { name: "copy", aliases: &[], usage: "copy asal [tujuan] [/y]", short: "Salin file.",
        detail: "copy a.txt b.txt      salin dengan nama baru\ncopy *.txt cadangan   salin ke folder\ncopy a.txt+b.txt c    gabungkan\nBertanya sebelum menimpa file, kecuali memakai /y." },
    Info { name: "move", aliases: &[], usage: "move asal [tujuan] [/y]", short: "Pindahkan file atau folder.",
        detail: "Bertanya sebelum menimpa file, kecuali memakai /y." },
    Info { name: "del", aliases: &["erase"], usage: "del file|pola [...] [/s] [/f] [/q]", short: "Hapus file secara permanen.",
        detail: "Selalu meminta konfirmasi, kecuali memakai /q.\n/s  juga di semua subfolder\n/f  hapus juga file hanya-baca\n/a  termasuk file tersembunyi\n/q  tanpa konfirmasi" },
    Info { name: "ren", aliases: &["rename"], usage: "ren nama-lama nama-baru", short: "Ganti nama file atau folder.",
        detail: "Boleh memakai pola, misalnya: ren *.txt *.bak" },
    Info { name: "md", aliases: &["mkdir"], usage: "md folder [...]", short: "Buat folder.", detail: "Folder induk yang belum ada ikut dibuat." },
    Info { name: "rd", aliases: &["rmdir"], usage: "rd folder [...] [/s] [/q]", short: "Hapus folder.",
        detail: "/s  hapus beserta seluruh isinya (meminta konfirmasi)\n/q  tanpa konfirmasi" },
    Info { name: "set", aliases: &[], usage: "set [NAMA[=nilai]]", short: "Lihat atau ubah variabel.",
        detail: "set              semua variabel\nset PRO          variabel yang diawali PRO\nset NAMA=nilai   isi variabel; pakai dengan %NAMA%\nset NAMA=        hapus variabel\nset /p NAMA=teks tanya ke pengguna\nset /a X=2*(3+4) hitung bilangan bulat" },
    Info { name: "path", aliases: &[], usage: "path [folder;folder]", short: "Lihat atau ubah daftar folder program.",
        detail: "Perubahan hanya berlaku di tab ini. path ; mengosongkan daftar." },
    Info { name: "ver", aliases: &[], usage: "ver", short: "Tampilkan versi.", detail: "" },
    Info { name: "date", aliases: &[], usage: "date [/t | hh/bb/tttt]", short: "Lihat atau ubah tanggal.",
        detail: "/t  hanya tampilkan\nMengubah tanggal perlu hak administrator." },
    Info { name: "time", aliases: &[], usage: "time [/t | jj:mm[:dd]]", short: "Lihat atau ubah jam.",
        detail: "/t  hanya tampilkan\nMengubah jam perlu hak administrator." },
    Info { name: "title", aliases: &[], usage: "title teks", short: "Ganti judul tab.", detail: "Tanpa teks, judul kembali otomatis." },
    Info { name: "theme", aliases: &["tema"], usage: "theme [nama]", short: "Lihat atau ganti tema.", detail: "Contoh: theme amber" },
    Info { name: "help", aliases: &[], usage: "help [perintah]", short: "Tampilkan bantuan.", detail: "" },
    Info { name: "exit", aliases: &[], usage: "exit [kode]", short: "Tutup tab ini.", detail: "" },
    Info { name: "rem", aliases: &[], usage: "rem catatan", short: "Catatan; tidak melakukan apa-apa.", detail: "" },
];

/// Cocokkan nama perintah, termasuk bentuk menempel seperti `cd..` dan `dir/w`.
/// Hasilnya nama utama dan bagian yang menempel.
pub fn find(word: &str) -> Option<(&'static str, &str)> {
    let lower = word.to_ascii_lowercase();
    for info in INFO {
        for name in std::iter::once(&info.name).chain(info.aliases) {
            if lower == *name {
                return Some((info.name, ""));
            }
            if let Some(rest) = lower.strip_prefix(name) {
                let glued = match info.name {
                    "cd" => rest.starts_with(['.', '\\', '/']),
                    "echo" => rest.starts_with(['.', ':', '/']),
                    _ => rest.starts_with('/'),
                };
                if glued {
                    return Some((info.name, &word[name.len()..]));
                }
            }
        }
    }
    None
}

pub fn names() -> impl Iterator<Item = &'static str> {
    INFO.iter().map(|i| i.name)
}

/// Seperti CMD, perintah ini tidak menghapus kode galat dari program sebelumnya.
pub fn keeps_errorlevel(name: &str) -> bool {
    matches!(name, "echo" | "set" | "title" | "cls" | "help" | "rem" | "theme" | "path" | "exit")
}

pub fn run(name: &str, sh: &mut Shell, args: &[Ch], io: &mut Io) -> Res {
    let raw = plain(args);
    if raw.trim() == "/?" {
        return help(name, io);
    }
    match name {
        "cd" => cd(sh, &raw, io),
        "dir" => dir(sh, args, io),
        "cls" => {
            if io.screen {
                io.host.clear();
            }
            Ok(0)
        }
        "echo" => echo(sh, &raw, io),
        "type" => type_(sh, args, io),
        "copy" => copy(sh, args, io),
        "move" => move_(sh, args, io),
        "del" => del(sh, args, io),
        "ren" => ren(sh, args, io),
        "md" => md(sh, args),
        "rd" => rd(sh, args, io),
        "set" => set(sh, &raw, io),
        "path" => path(sh, raw.trim(), io),
        "ver" => {
            writeln!(io.out, "RustCMD [Versi {}] di Windows [Versi {}]", env!("CARGO_PKG_VERSION"), win::os_version())?;
            Ok(0)
        }
        "date" => clock(raw.trim(), io, true),
        "time" => clock(raw.trim(), io, false),
        "title" => {
            io.host.set_title(raw.trim());
            Ok(0)
        }
        "theme" => {
            let name = raw.trim().trim_matches('"');
            let text = io.host.theme((!name.is_empty()).then_some(name))?;
            writeln!(io.out, "{text}")?;
            Ok(0)
        }
        "help" => help(raw.trim(), io),
        "exit" => {
            let code = raw.split_whitespace().filter(|w| !w.eq_ignore_ascii_case("/b")).next();
            let code = code.map_or(Ok(sh.errorlevel), str::parse);
            sh.exit = Some(code.map_err(|_| "Kode keluar harus berupa angka.".to_string())?);
            Ok(sh.exit.unwrap_or(0))
        }
        _ => Ok(0),
    }
}

// ---- bantuan untuk argumen, pola, dan format ----

struct Args {
    switches: Vec<String>,
    paths: Vec<String>,
}

impl Args {
    /// `allowed`: huruf awal opsi yang dikenal, misalnya "sqfa".
    fn read(text: &[Ch], allowed: &str) -> Result<Args, Stop> {
        let mut a = Args { switches: Vec::new(), paths: Vec::new() };
        for w in split_words(text) {
            if !w.quoted && w.text.starts_with('/') {
                for s in w.text.split('/').filter(|s| !s.is_empty()) {
                    let s = s.to_lowercase();
                    let first = s.trim_start_matches('-').chars().next().unwrap_or('-');
                    let long_ok = matches!(first, 'a' | 'o' | 't') || s.trim_start_matches('-').len() == 1;
                    if !allowed.contains(first) || !long_ok {
                        return stop(format!("Opsi tidak dikenal: /{s}"));
                    }
                    a.switches.push(s);
                }
            } else if !w.text.is_empty() {
                a.paths.push(w.text);
            }
        }
        Ok(a)
    }

    fn has(&self, s: &str) -> bool {
        self.switches.iter().any(|x| x == s)
    }

    /// Isi opsi seperti `/a:-d` atau `/o-d`.
    fn value(&self, first: char) -> Option<&str> {
        self.switches.iter().rev().find_map(|s| s.strip_prefix(first)).map(|v| v.trim_start_matches(':'))
    }
}

fn need(a: &Args, usage: &str) -> Result<(), Stop> {
    if a.paths.is_empty() { stop(format!("Kurang lengkap. Cara pakai: {usage}")) } else { Ok(()) }
}

pub fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?'])
}

/// Cocokkan nama dengan pola `*` dan `?`, tanpa membedakan huruf besar-kecil.
pub fn matches(pattern: &str, name: &str) -> bool {
    if pattern == "*.*" {
        return true;
    }
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut pi, mut ni, mut star) = (0, 0, None);
    while ni < n.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Terapkan pola tujuan pada nama asal: `*.txt` + `*.bak`.
pub fn apply_pattern(name: &str, pattern: &str) -> String {
    fn part(src: &str, pat: &str) -> String {
        let s: Vec<char> = src.chars().collect();
        let mut out = String::new();
        for (i, c) in pat.chars().enumerate() {
            match c {
                '*' => {
                    out.extend(s.iter().skip(i));
                    break;
                }
                '?' => out.extend(s.get(i)),
                c => out.push(c),
            }
        }
        out
    }
    if pattern == "*" {
        return name.to_string();
    }
    let (sb, se) = name.rsplit_once('.').unwrap_or((name, ""));
    match pattern.rsplit_once('.') {
        None => part(name, pattern),
        Some((pb, pe)) => {
            let ext = part(se, pe);
            let base = part(sb, pb);
            if ext.is_empty() { base } else { format!("{base}.{ext}") }
        }
    }
}

const HIDDEN: u32 = 2;
const SYSTEM: u32 = 4;
const READONLY: u32 = 1;

fn is_hidden(m: &Metadata) -> bool {
    m.file_attributes() & (HIDDEN | SYSTEM) != 0
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

fn split_pattern(full: &Path) -> (PathBuf, String) {
    (full.parent().unwrap_or(full).to_path_buf(), file_name(full))
}

fn entries(dir: &Path) -> Result<Vec<DirEntry>, Stop> {
    let list = fs::read_dir(dir).and_then(|r| r.collect::<io::Result<Vec<_>>>());
    let mut list = list.map_err(|e| format!("{}: {}.", dir.display(), explain(&e)))?;
    list.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    Ok(list)
}

/// Item yang ditunjuk pengguna: satu path, atau semua yang cocok dengan pola.
fn select(sh: &Shell, typed: &str) -> Result<Vec<PathBuf>, Stop> {
    let full = sh.resolve(typed);
    let (dir, pattern) = split_pattern(&full);
    if !has_wildcard(&pattern) {
        return match fs::symlink_metadata(&full) {
            Ok(_) => Ok(vec![full]),
            Err(e) => stop(format!("{typed}: {}.", explain(&e))),
        };
    }
    let mut found = Vec::new();
    for e in entries(&dir)? {
        let shown = e.metadata().is_ok_and(|m| !is_hidden(&m));
        if shown && matches(&pattern, &e.file_name().to_string_lossy()) {
            found.push(e.path());
        }
    }
    if found.is_empty() {
        return stop(format!("Tidak ada file yang cocok dengan {typed}."));
    }
    Ok(found)
}

fn cancelled(io: &Io) -> Result<(), Stop> {
    if io.host.cancelled() { Err(Stop::Quiet) } else { Ok(()) }
}

pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

const DAYS: [&str; 7] = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];

pub fn format_date(t: &SYSTEMTIME) -> String {
    format!("{} {:02}/{:02}/{}", DAYS[t.wDayOfWeek as usize % 7], t.wDay, t.wMonth, t.wYear)
}

pub fn format_time(t: &SYSTEMTIME) -> String {
    format!("{:02}:{:02}:{:02},{:02}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds / 10)
}

// ---- perintah ----

fn cd(sh: &mut Shell, raw: &str, io: &mut Io) -> Res {
    let mut target = raw.trim();
    if target.len() >= 2 && target[..2].eq_ignore_ascii_case("/d") {
        let rest = &target[2..];
        if rest.is_empty() || rest.starts_with([' ', '\t', '"']) {
            target = rest.trim();
        }
    }
    let target = target.replace('"', "");
    if target.is_empty() {
        writeln!(io.out, "{}", sh.cwd.display())?;
        return Ok(0);
    }
    let mut dir = sh.resolve(&target);
    if has_wildcard(&target) {
        let found = select(sh, &target)?.into_iter().find(|p| p.is_dir());
        dir = found.ok_or_else(|| format!("Folder tidak ditemukan: {target}"))?;
    }
    sh.change_dir(&dir)?;
    Ok(0)
}

fn echo(sh: &mut Shell, raw: &str, io: &mut Io) -> Res {
    let text = raw.strip_prefix([' ', '\t', '.', ':', '/']).unwrap_or(raw).trim_end();
    if raw.trim().is_empty() {
        let state = if sh.echo_on { "aktif" } else { "nonaktif" };
        writeln!(io.out, "ECHO sedang {state}.")?;
    } else if text.eq_ignore_ascii_case("on") {
        sh.echo_on = true;
    } else if text.eq_ignore_ascii_case("off") {
        sh.echo_on = false;
    } else {
        writeln!(io.out, "{text}")?;
    }
    Ok(0)
}

struct Item {
    name: String,
    path: PathBuf,
    dir: bool,
    link: bool,
    size: u64,
    time: u64,
    attrs: u32,
}

struct DirOptions {
    bare: bool,
    wide: bool,
    deep: bool,
    attrs: Option<String>,
    order: String,
}

fn dir(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let mut a = Args::read(args, "bwsaoplnq4c")?;
    if a.paths.is_empty() {
        a.paths.push(".".into());
    }
    let opt = DirOptions {
        bare: a.has("b"),
        wide: a.has("w"),
        deep: a.has("s"),
        attrs: a.value('a').map(String::from),
        order: a.value('o').map_or_else(String::new, |v| if v.is_empty() { "gn".into() } else { v.into() }),
    };
    if let Some(bad) = opt.attrs.iter().flat_map(|s| s.chars()).find(|c| !"-dhsral".contains(*c)) {
        return stop(format!("Atribut tidak dikenal: {bad}"));
    }
    if let Some(bad) = opt.order.chars().find(|c| !"-nesdg".contains(*c)) {
        return stop(format!("Urutan tidak dikenal: {bad}"));
    }
    let mut any = false;
    let mut last_root = None;
    for typed in &a.paths {
        let full = sh.resolve(typed);
        let (folder, pattern) = if full.is_dir() { (full, None) } else {
            let (d, p) = split_pattern(&full);
            (d, Some(p))
        };
        if !folder.is_dir() {
            return stop(format!("Folder tidak ditemukan: {}", folder.display()));
        }
        let root: PathBuf = folder.components().take(2).collect();
        if !opt.bare && last_root.as_ref() != Some(&root) {
            if let Some((name, serial)) = win::volume(&root) {
                let drive = root.display().to_string();
                let drive = drive.trim_end_matches([':', '\\']);
                if name.is_empty() {
                    writeln!(io.out, " Drive {drive} tidak memiliki nama.")?;
                } else {
                    writeln!(io.out, " Nama drive {drive} adalah {name}")?;
                }
                writeln!(io.out, " Nomor seri: {:04X}-{:04X}", serial >> 16, serial & 0xFFFF)?;
            }
            last_root = Some(root);
        }
        let mut total = (0u64, 0u64);
        let hit = list_dir(&folder, pattern.as_deref(), &opt, io, &mut total)?;
        any |= hit;
        if hit && !opt.bare {
            if opt.deep {
                writeln!(io.out, "\n     Jumlah seluruhnya:\n{:>16} file {:>18} byte", total.0, thousands(total.1))?;
            }
            if let Some(free) = win::free_bytes(&folder) {
                writeln!(io.out, "{:>41} byte tersisa", thousands(free))?;
            }
        }
    }
    if !any {
        return stop("File tidak ditemukan.");
    }
    Ok(0)
}

fn list_dir(dir: &Path, pattern: Option<&str>, opt: &DirOptions, io: &mut Io, total: &mut (u64, u64)) -> Result<bool, Stop> {
    cancelled(io)?;
    let all = match entries(dir) {
        Ok(v) => v,
        Err(Stop::Message(m)) if opt.deep => {
            io.complain(&m);
            return Ok(false);
        }
        Err(e) => return Err(e),
    };
    let mut subdirs = Vec::new();
    let mut items = Vec::new();
    for e in all {
        let Ok(m) = e.metadata() else { continue };
        let link = m.file_type().is_symlink();
        let is_dir = m.is_dir() || (link && e.path().is_dir());
        if is_dir && !link {
            subdirs.push(e.path());
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let item = Item { path: e.path(), dir: is_dir, link, size: m.len(), time: m.last_write_time(), attrs: m.file_attributes(), name };
        if pattern.is_none_or(|p| matches(p, &item.name)) && wanted(&item, opt.attrs.as_deref()) {
            items.push(item);
        }
    }
    sort_items(&mut items, &opt.order);
    let mut any = !items.is_empty() || (pattern.is_none() && !opt.bare);
    if any {
        show_items(dir, pattern, &items, opt, io)?;
        let files = items.iter().filter(|i| !i.dir);
        total.0 += files.clone().count() as u64;
        total.1 += files.map(|i| i.size).sum::<u64>();
    }
    if opt.deep {
        for d in subdirs {
            any |= list_dir(&d, pattern, opt, io, total)?;
        }
    }
    Ok(any)
}

fn wanted(item: &Item, attrs: Option<&str>) -> bool {
    let Some(spec) = attrs else {
        return item.attrs & (HIDDEN | SYSTEM) == 0;
    };
    let mut want = true;
    for c in spec.chars() {
        let has = match c {
            '-' => {
                want = false;
                continue;
            }
            'd' => item.dir,
            'h' => item.attrs & HIDDEN != 0,
            's' => item.attrs & SYSTEM != 0,
            'r' => item.attrs & READONLY != 0,
            'a' => item.attrs & 32 != 0,
            _ => item.link,
        };
        if has != want {
            return false;
        }
        want = true;
    }
    true
}

fn sort_items(items: &mut [Item], order: &str) {
    items.sort_by(|a, b| {
        let mut reverse = false;
        for c in order.chars() {
            let ext = |i: &Item| Path::new(&i.name).extension().map(|e| e.to_string_lossy().to_lowercase());
            let o = match c {
                '-' => {
                    reverse = true;
                    continue;
                }
                'n' => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                'e' => ext(a).cmp(&ext(b)),
                's' => a.size.cmp(&b.size),
                'd' => a.time.cmp(&b.time),
                _ => b.dir.cmp(&a.dir),
            };
            let o = if reverse { o.reverse() } else { o };
            reverse = false;
            if o.is_ne() {
                return o;
            }
        }
        std::cmp::Ordering::Equal
    });
}

fn show_items(dir: &Path, pattern: Option<&str>, items: &[Item], opt: &DirOptions, io: &mut Io) -> Result<(), Stop> {
    let color = io.screen;
    let paint = |i: &Item, text: &str| {
        let ext = i.name.rsplit('.').next().unwrap_or_default().to_lowercase();
        match () {
            _ if !color => text.to_string(),
            _ if i.dir => format!("\x1b[94m{text}\x1b[0m"),
            _ if matches!(ext.as_str(), "exe" | "com" | "bat" | "cmd") => format!("\x1b[92m{text}\x1b[0m"),
            _ => text.to_string(),
        }
    };
    if opt.bare {
        for i in items {
            let full = i.path.display().to_string();
            writeln!(io.out, "{}", paint(i, if opt.deep { &full } else { &i.name }))?;
        }
        return Ok(());
    }
    writeln!(io.out, "\n Isi folder {}\n", dir.display())?;
    if opt.wide {
        let shown = |i: &Item| if i.dir { format!("[{}]", i.name) } else { i.name.clone() };
        let width = items.iter().map(|i| shown(i).chars().count()).max().unwrap_or(0) + 2;
        let per_row = (100 / width).max(1);
        for row in items.chunks(per_row) {
            for i in row {
                let text = shown(i);
                let pad = " ".repeat(width - text.chars().count());
                write!(io.out, "{}{pad}", paint(i, &text))?;
            }
            writeln!(io.out)?;
        }
    } else {
        if pattern.is_none() && dir.parent().is_some() && opt.attrs.as_deref().is_none_or(str::is_empty) {
            for (name, d) in [(".", dir), ("..", dir.parent().unwrap_or(dir))] {
                let time = fs::metadata(d).map(|m| m.last_write_time()).unwrap_or(0);
                writeln!(io.out, "{}    <DIR>          {name}", stamp(time))?;
            }
        }
        for i in items {
            let kind = match (i.dir, i.link) {
                (true, true) => "   <TAUTAN>       ".to_string(),
                (true, false) => "   <DIR>          ".to_string(),
                _ => format!("{:>17} ", thousands(i.size)),
            };
            writeln!(io.out, "{} {kind}{}", stamp(i.time), paint(i, &i.name))?;
        }
    }
    let files = items.iter().filter(|i| !i.dir);
    let bytes: u64 = files.clone().map(|i| i.size).sum();
    writeln!(io.out, "{:>16} file {:>18} byte", files.count(), thousands(bytes))?;
    if !opt.deep {
        writeln!(io.out, "{:>16} folder", items.iter().filter(|i| i.dir).count())?;
    }
    Ok(())
}

fn stamp(time: u64) -> String {
    let t = win::local_time(time);
    format!("{:02}/{:02}/{}  {:02}:{:02}", t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute)
}

fn type_(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "")?;
    if a.paths.is_empty() && !matches!(io.input, In::Screen) {
        // `perintah | type`: teruskan masukan apa adanya.
        let mut data = Vec::new();
        match &mut io.input {
            In::File(f) => f.read_to_end(&mut data),
            In::Pipe(p) => p.read_to_end(&mut data),
            In::Screen => Ok(0),
        }?;
        io.out.write_all(&data)?;
        return Ok(0);
    }
    need(&a, "type file")?;
    let mut files = Vec::new();
    for typed in &a.paths {
        if sh.resolve(typed) == Path::new(r"\\.\NUL") {
            return Ok(0);
        }
        files.extend(select(sh, typed)?);
    }
    let many = files.len() > 1;
    for f in files {
        if f.is_dir() {
            if !many {
                return stop(format!("{} adalah folder. Untuk melihat isinya, pakai dir.", file_name(&f)));
            }
            continue;
        }
        if many {
            writeln!(io.err, "\n{}\n", file_name(&f))?;
        }
        show_file(&f, io).map_err(|s| match s {
            Stop::Message(m) => Stop::Message(format!("{}: {m}", file_name(&f))),
            q => q,
        })?;
    }
    Ok(0)
}

fn show_file(path: &Path, io: &mut Io) -> Result<(), Stop> {
    let text = |e: io::Error| Stop::Message(format!("{}.", explain(&e)));
    let mut file = File::open(path).map_err(text)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = file.read(&mut buf).map_err(text)?;
    if io.screen && (buf.starts_with(&[0xFF, 0xFE]) || buf.starts_with(&[0xFE, 0xFF])) {
        let mut all = buf[..n].to_vec();
        file.read_to_end(&mut all).map_err(text)?;
        io.out.write_all(decode_file(&all).as_bytes())?;
        n = 0;
    }
    let mut decoder = Decoder::default();
    let mut skip = if io.screen && buf.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let mut last = b'\n';
    while n > 0 {
        cancelled(io)?;
        last = buf[n - 1];
        if io.screen {
            io.out.write_all(decoder.push(&buf[skip.min(n)..n]).as_bytes())?;
            skip = 0;
        } else {
            io.out.write_all(&buf[..n])?;
        }
        n = file.read(&mut buf).map_err(text)?;
    }
    if io.screen {
        io.out.write_all(decoder.finish().as_bytes())?;
        if last != b'\n' {
            writeln!(io.out)?;
        }
    }
    Ok(())
}

/// Ke mana setiap file harus pergi. Dipakai `copy` dan `move`.
fn destination(sh: &Shell, typed: &str, many: bool) -> Result<(PathBuf, Option<String>, bool), Stop> {
    let full = sh.resolve(typed);
    if full.is_dir() {
        return Ok((full, None, true));
    }
    if typed.ends_with(['\\', '/']) {
        return stop(format!("Folder tujuan tidak ditemukan: {typed}"));
    }
    let (dir, pattern) = split_pattern(&full);
    if !dir.is_dir() && full != Path::new(r"\\.\NUL") {
        return stop(format!("Folder tujuan tidak ditemukan: {}", dir.display()));
    }
    if has_wildcard(&pattern) {
        return Ok((dir, Some(pattern), true));
    }
    if many {
        return stop(format!(
            "Ada beberapa file, jadi tujuannya harus folder yang sudah ada. '{typed}' belum ada; buat dulu dengan md."
        ));
    }
    Ok((full, None, false))
}

fn target_for(src: &Path, dest: &(PathBuf, Option<String>, bool)) -> PathBuf {
    match dest {
        (dir, Some(p), _) => dir.join(apply_pattern(&file_name(src), p)),
        (dir, None, true) => dir.join(file_name(src)),
        (file, None, false) => file.clone(),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Tanya sebelum menimpa. `all` diingat selama satu perintah.
fn may_overwrite(target: &Path, all: &mut bool, io: &mut Io) -> bool {
    if *all || !target.exists() {
        return true;
    }
    loop {
        let q = format!("{} sudah ada. Timpa (Ya/Tidak/Semua)? ", target.display());
        let Some(a) = io.ask(&q) else { return false };
        match a.trim().to_lowercase().as_str() {
            "y" | "ya" | "yes" => return true,
            "t" | "tidak" | "n" | "no" => return false,
            "s" | "semua" | "a" | "all" => {
                *all = true;
                return true;
            }
            _ => {}
        }
    }
}

fn copy(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "yvabdnlz")?;
    need(&a, "copy asal tujuan")?;
    if a.paths.len() > 2 {
        return stop("Terlalu banyak nama. Pakai tanda kutip untuk nama yang mengandung spasi.");
    }
    let from = &a.paths[0];
    let to = a.paths.get(1).map_or(".", |s| s.as_str());
    let mut all = a.has("y") && !a.has("-y");

    if sh.resolve(from) == Path::new(r"\\.\NUL") {
        let target = sh.resolve(to);
        if target.is_dir() {
            return stop("Tulis nama file tujuannya.");
        }
        if may_overwrite(&target, &mut all, io) {
            File::create(&target).map_err(|e| format!("{to}: {}.", explain(&e)))?;
            writeln!(io.out, "{:>9} file disalin.", 1)?;
        }
        return Ok(0);
    }
    if from.contains('+') && !sh.resolve(from).exists() {
        return join_files(sh, from, a.paths.get(1), &mut all, io);
    }

    let mut files = Vec::new();
    let mut picked = select(sh, from)?;
    if let [only] = &picked[..]
        && only.is_dir()
    {
        picked = entries(only)?.iter().map(DirEntry::path).collect();
        picked.retain(|p| fs::metadata(p).is_ok_and(|m| !is_hidden(&m)));
    }
    files.extend(picked.into_iter().filter(|p| p.is_file()));
    let dest = destination(sh, to, files.len() > 1)?;
    let show = files.len() > 1;
    let (mut done, mut failed) = (0, false);
    for f in &files {
        cancelled(io)?;
        let target = target_for(f, &dest);
        if same_file(f, &target) {
            io.complain(&format!("{}: file tidak bisa disalin ke dirinya sendiri.", file_name(f)));
            failed = true;
            continue;
        }
        if !may_overwrite(&target, &mut all, io) {
            continue;
        }
        if show {
            writeln!(io.out, "{}", file_name(f))?;
        }
        match fs::copy(f, &target) {
            Ok(_) => done += 1,
            Err(e) => {
                io.complain(&format!("{}: {}.", file_name(f), explain(&e)));
                failed = true;
            }
        }
    }
    writeln!(io.out, "{done:>9} file disalin.")?;
    Ok(failed as i32)
}

fn join_files(sh: &Shell, from: &str, to: Option<&String>, all: &mut bool, io: &mut Io) -> Res {
    let Some(to) = to else {
        return stop("Tulis nama file tujuan untuk hasil gabungan.");
    };
    let mut data = Vec::new();
    for name in from.split('+').filter(|s| !s.is_empty()) {
        for f in select(sh, name)? {
            data.extend(fs::read(&f).map_err(|e| format!("{name}: {}.", explain(&e)))?);
        }
    }
    let target = sh.resolve(to);
    if target.is_dir() {
        return stop("Tujuan gabungan harus nama file, bukan folder.");
    }
    if may_overwrite(&target, all, io) {
        fs::write(&target, data).map_err(|e| format!("{to}: {}.", explain(&e)))?;
        writeln!(io.out, "{:>9} file disalin.", 1)?;
    }
    Ok(0)
}

fn move_(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "y")?;
    need(&a, "move asal tujuan")?;
    if a.paths.len() > 2 {
        return stop("Terlalu banyak nama. Pakai tanda kutip untuk nama yang mengandung spasi.");
    }
    let to = a.paths.get(1).map_or(".", |s| s.as_str());
    let mut all = a.has("y") && !a.has("-y");
    let items = select(sh, &a.paths[0])?;
    // Ganti nama yang hanya berbeda huruf besar-kecil bukan "pindah ke dalam dirinya".
    let dest = match &items[..] {
        [one] if same_file(one, &sh.resolve(to)) => (sh.resolve(to), None, false),
        _ => destination(sh, to, items.len() > 1)?,
    };
    let (mut done, mut failed) = (0, false);
    for f in &items {
        cancelled(io)?;
        let target = target_for(f, &dest);
        let same = same_file(f, &target);
        let problem = if same && file_name(f) == file_name(&target) {
            Some("asal dan tujuan sama".to_string())
        } else if in_use(sh, f) {
            Some("folder ini sedang dibuka di tab ini".to_string())
        } else if !same && target.is_dir() {
            Some(format!("folder {} sudah ada", target.display()))
        } else if !same && f.is_dir() && target.exists() {
            Some(format!("{} sudah ada", target.display()))
        } else if !same && !may_overwrite(&target, &mut all, io) {
            continue;
        } else {
            win::move_file(f, &target, !same).err().map(|e| match e.raw_os_error() {
                Some(5) if f.is_dir() && f.components().next() != target.components().next() => {
                    "folder tidak bisa dipindahkan ke drive lain".into()
                }
                _ => explain(&e),
            })
        };
        match problem {
            None => done += 1,
            Some(m) => {
                io.complain(&format!("{}: {m}.", file_name(f)));
                failed = true;
            }
        }
    }
    writeln!(io.out, "{done:>9} item dipindahkan.")?;
    Ok(failed as i32)
}

fn del(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "sqfpa")?;
    need(&a, "del file")?;
    let hidden = a.value('a').is_some();
    let mut files: Vec<PathBuf> = Vec::new();
    for typed in &a.paths {
        let full = sh.resolve(typed);
        let (folder, pattern) = if full.is_dir() { (full.clone(), "*".to_string()) } else { split_pattern(&full) };
        let before = files.len();
        if a.has("s") || has_wildcard(&pattern) {
            collect(&folder, &pattern, a.has("s"), hidden, &mut files, io)?;
        } else if fs::symlink_metadata(&full).is_ok() {
            files.push(full);
        }
        if files.len() == before {
            io.complain(&format!("Tidak ada file untuk dihapus: {typed}"));
        }
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Ok(1);
    }
    if !a.has("q") {
        if a.has("p") {
            files.retain(|f| io.confirm(&format!("Hapus permanen {}", f.display())));
        } else {
            let question = if let [one] = &files[..] {
                format!("Hapus permanen {}", one.display())
            } else {
                for f in files.iter().take(5) {
                    writeln!(io.out, "  {}", f.display())?;
                }
                if files.len() > 5 {
                    writeln!(io.out, "  ... dan {} file lain", files.len() - 5)?;
                }
                format!("Hapus permanen {} file ini", files.len())
            };
            if !io.confirm(&question) {
                writeln!(io.out, "Dibatalkan. Tidak ada yang dihapus.")?;
                return Ok(1);
            }
        }
    }
    let (mut done, mut failed) = (0, false);
    for f in &files {
        cancelled(io)?;
        match remove_file(f, a.has("f")) {
            Ok(()) => done += 1,
            Err(e) => {
                failed = true;
                let locked = fs::metadata(f).is_ok_and(|m| m.permissions().readonly());
                let hint = if locked { "file hanya-baca; pakai /f untuk menghapusnya".into() } else { explain(&e) };
                io.complain(&format!("{}: {hint}.", f.display()));
            }
        }
    }
    writeln!(io.out, "{done:>9} file dihapus.")?;
    Ok(failed as i32)
}

/// Kumpulkan file yang cocok. Tautan folder tidak pernah diikuti.
fn collect(dir: &Path, pattern: &str, deep: bool, hidden: bool, out: &mut Vec<PathBuf>, io: &Io) -> Result<(), Stop> {
    cancelled(io)?;
    for e in entries(dir)? {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            if deep && let Err(Stop::Quiet) = collect(&e.path(), pattern, deep, hidden, out, io) {
                return Err(Stop::Quiet);
            }
        } else if (hidden || !is_hidden(&m)) && matches(pattern, &e.file_name().to_string_lossy()) && !e.path().is_dir() {
            out.push(e.path());
        }
    }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)]
fn remove_file(f: &Path, force: bool) -> io::Result<()> {
    let m = fs::symlink_metadata(f)?;
    let mut p = m.permissions();
    if p.readonly() {
        if !force {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        p.set_readonly(false);
        fs::set_permissions(f, p)?;
    }
    fs::remove_file(f)
}

fn ren(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "")?;
    let [from, to] = &a.paths[..] else {
        return stop("Cara pakai: ren nama-lama nama-baru (pakai tanda kutip jika ada spasi)");
    };
    if to.contains(['\\', '/', ':']) {
        return stop("Nama baru tidak boleh berisi folder. Untuk memindahkan, pakai move.");
    }
    let mut failed = false;
    for f in select(sh, from)? {
        cancelled(io)?;
        let new = if has_wildcard(to) { apply_pattern(&file_name(&f), to) } else { to.clone() };
        let target = f.with_file_name(&new);
        let result = if in_use(sh, &f) {
            Err("folder ini sedang dibuka di tab ini".to_string())
        } else {
            // Tanpa izin menimpa: Windows menolak jika nama baru sudah dipakai.
            win::move_file(&f, &target, false).map_err(|e| explain(&e))
        };
        if let Err(m) = result {
            io.complain(&format!("{} -> {new}: {m}.", file_name(&f)));
            failed = true;
        }
    }
    Ok(failed as i32)
}

fn md(sh: &Shell, args: &[Ch]) -> Res {
    let a = Args::read(args, "")?;
    need(&a, "md folder")?;
    for typed in &a.paths {
        let p = sh.resolve(typed);
        if p.exists() {
            return stop(format!("{typed} sudah ada."));
        }
        fs::create_dir_all(&p).map_err(|e| format!("{typed}: {}.", explain(&e)))?;
    }
    Ok(0)
}

/// Folder aktif, atau salah satu induknya.
fn in_use(sh: &Shell, dir: &Path) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    low(&sh.cwd).starts_with(low(dir))
}

fn rd(sh: &Shell, args: &[Ch], io: &mut Io) -> Res {
    let a = Args::read(args, "sq")?;
    need(&a, "rd folder")?;
    let mut code = 0;
    for typed in &a.paths {
        if has_wildcard(typed) {
            return stop("rd tidak menerima pola * atau ?. Tulis nama foldernya.");
        }
        let p = sh.resolve(typed);
        let Ok(m) = fs::symlink_metadata(&p) else {
            io.complain(&format!("Folder tidak ditemukan: {typed}"));
            code = 1;
            continue;
        };
        if !p.is_dir() {
            io.complain(&format!("{typed} adalah file. Untuk menghapus file, pakai del."));
            code = 1;
            continue;
        }
        if p.parent().is_none() {
            return stop("Akar drive tidak bisa dihapus.");
        }
        if in_use(sh, &p) {
            return stop(format!("{typed} sedang dibuka di tab ini. Pindah folder dulu dengan cd."));
        }
        let result = if !a.has("s") || m.file_type().is_symlink() {
            fs::remove_dir(&p)
        } else {
            if !a.has("q") && !io.confirm(&format!("Hapus permanen {} beserta seluruh isinya", p.display())) {
                writeln!(io.out, "Dibatalkan. Tidak ada yang dihapus.")?;
                code = 1;
                continue;
            }
            remove_tree(&p, io)
        };
        if let Err(e) = result {
            cancelled(io)?;
            let hint = if e.raw_os_error() == Some(145) && !a.has("s") { " Pakai /s untuk menghapus beserta isinya." } else { "" };
            io.complain(&format!("{typed}: {}.{hint}", explain(&e)));
            code = 1;
        }
    }
    Ok(code)
}

/// Hapus folder dan isinya. Tautan dihapus tautannya saja, bukan isinya.
fn remove_tree(dir: &Path, io: &Io) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        if io.host.cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            remove_tree(&e.path(), io)?;
        } else if t.is_symlink() && fs::remove_dir(e.path()).is_ok() {
        } else {
            remove_file(&e.path(), true)?;
        }
    }
    fs::remove_dir(dir)
}

fn set(sh: &mut Shell, raw: &str, io: &mut Io) -> Res {
    let text = raw.trim_start();
    let flag = text.get(..2).map(str::to_lowercase);
    if flag.as_deref() == Some("/a") {
        let value = Math::eval(&text[2..].replace('"', ""), sh)?;
        writeln!(io.out, "{value}")?;
        return Ok(0);
    }
    if flag.as_deref() == Some("/p") {
        let body = unquote(text[2..].trim_start());
        let Some((name, question)) = body.split_once('=') else {
            return stop("Cara pakai: set /p NAMA=pertanyaan");
        };
        let question = question.trim_matches('"').to_string();
        return Ok(match io.ask(&question) {
            Some(v) if !v.trim().is_empty() => {
                sh.set_var(name.trim(), v.trim_end_matches(['\r', '\n']));
                0
            }
            _ => 1,
        });
    }
    let body = unquote(text.trim_end());
    if body.is_empty() {
        for (k, v) in sh.vars() {
            writeln!(io.out, "{k}={v}")?;
        }
        return Ok(0);
    }
    if let Some((name, value)) = body.split_once('=') {
        let name = name.trim();
        if name.is_empty() {
            return stop("Nama variabel belum ditulis.");
        }
        sh.set_var(name, value);
        return Ok(0);
    }
    let prefix = body.to_uppercase();
    let mut any = false;
    for (k, v) in sh.vars().filter(|(k, _)| k.to_uppercase().starts_with(&prefix)) {
        writeln!(io.out, "{k}={v}")?;
        any = true;
    }
    if any { Ok(0) } else { stop(format!("Variabel {body} belum diisi.")) }
}

/// `set "A=B C"`: buang tanda kutip terluar saja.
fn unquote(s: &str) -> &str {
    match s.strip_prefix('"') {
        Some(rest) => rest.rsplit_once('"').map_or(rest, |(a, _)| a),
        None => s,
    }
}

/// Penghitung kecil untuk `set /a`.
struct Math<'a> {
    chars: Vec<char>,
    pos: usize,
    sh: &'a mut Shell,
}

impl Math<'_> {
    fn eval(text: &str, sh: &mut Shell) -> Result<i32, Stop> {
        let mut result = 0;
        for part in text.split(',') {
            let mut m = Math { chars: part.chars().filter(|c| !c.is_whitespace()).collect(), pos: 0, sh };
            result = m.assign()?;
            if m.pos < m.chars.len() {
                return stop(format!("Hitungan tidak dipahami di dekat '{}'.", m.chars[m.pos]));
            }
        }
        Ok(result)
    }

    fn name(&mut self) -> String {
        let start = self.pos;
        while self.chars.get(self.pos).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn assign(&mut self) -> Result<i32, Stop> {
        let start = self.pos;
        let name = self.name();
        let is_name = name.chars().next().is_some_and(|c| !c.is_ascii_digit());
        if is_name {
            let op = self.chars.get(self.pos).copied();
            if op == Some('=') {
                self.pos += 1;
                let v = self.assign()?;
                self.sh.set_var(&name, &v.to_string());
                return Ok(v);
            }
            if let Some(op @ ('+' | '-' | '*' | '/' | '%')) = op
                && self.chars.get(self.pos + 1) == Some(&'=')
            {
                self.pos += 2;
                let right = self.assign()?;
                let v = Self::apply(self.value_of(&name), op, right)?;
                self.sh.set_var(&name, &v.to_string());
                return Ok(v);
            }
        }
        self.pos = start;
        self.sum()
    }

    fn value_of(&self, name: &str) -> i32 {
        self.sh.lookup(name).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
    }

    fn apply(a: i32, op: char, b: i32) -> Result<i32, Stop> {
        Ok(match op {
            '+' => a.wrapping_add(b),
            '-' => a.wrapping_sub(b),
            '*' => a.wrapping_mul(b),
            _ if b == 0 => return stop("Tidak bisa membagi dengan nol."),
            '/' => a.wrapping_div(b),
            _ => a.wrapping_rem(b),
        })
    }

    fn sum(&mut self) -> Result<i32, Stop> {
        let mut v = self.product()?;
        while let Some(op @ ('+' | '-')) = self.chars.get(self.pos).copied() {
            self.pos += 1;
            v = Self::apply(v, op, self.product()?)?;
        }
        Ok(v)
    }

    fn product(&mut self) -> Result<i32, Stop> {
        let mut v = self.atom()?;
        while let Some(op @ ('*' | '/' | '%')) = self.chars.get(self.pos).copied() {
            self.pos += 1;
            v = Self::apply(v, op, self.atom()?)?;
        }
        Ok(v)
    }

    fn atom(&mut self) -> Result<i32, Stop> {
        match self.chars.get(self.pos).copied() {
            Some('(') => {
                self.pos += 1;
                let v = self.sum()?;
                if self.chars.get(self.pos) != Some(&')') {
                    return stop("Tanda kurung tutup belum ditulis.");
                }
                self.pos += 1;
                Ok(v)
            }
            Some(op @ ('-' | '+')) => {
                self.pos += 1;
                let v = self.atom()?;
                Ok(if op == '-' { v.wrapping_neg() } else { v })
            }
            _ => {
                let name = self.name();
                match name.chars().next() {
                    None => stop("Hitungan belum lengkap."),
                    Some(c) if c.is_ascii_digit() => {
                        name.parse().or_else(|_| stop(format!("Angka tidak sah: {name}")))
                    }
                    Some(_) => Ok(self.value_of(&name)),
                }
            }
        }
    }
}

fn path(sh: &mut Shell, raw: &str, io: &mut Io) -> Res {
    let value = raw.trim_start_matches('=').trim();
    if raw.is_empty() {
        match sh.var("PATH") {
            Some(p) => writeln!(io.out, "PATH={p}")?,
            None => writeln!(io.out, "PATH kosong.")?,
        }
    } else {
        sh.set_var("PATH", if value == ";" { "" } else { value });
    }
    Ok(0)
}

fn clock(raw: &str, io: &mut Io, date: bool) -> Res {
    let now = win::now();
    let (what, shown, form) = if date {
        ("Tanggal", format_date(&now), "hh/bb/tttt")
    } else {
        ("Jam", format_time(&now), "jj:mm:dd")
    };
    if raw.eq_ignore_ascii_case("/t") {
        writeln!(io.out, "{shown}")?;
        return Ok(0);
    }
    let mut typed = raw.to_string();
    if typed.is_empty() {
        writeln!(io.out, "{what} sekarang: {shown}")?;
        if !io.screen {
            return Ok(0);
        }
        typed = io.ask(&format!("{what} baru ({form}), atau Enter jika tidak diubah: ")).unwrap_or_default();
        if typed.trim().is_empty() {
            return Ok(0);
        }
    }
    let new = if date { parse_date(typed.trim(), now) } else { parse_time(typed.trim(), now) };
    let Some(new) = new else {
        return stop(format!("{what} tidak sah. Contoh bentuknya: {form}"));
    };
    win::set_now(&new).map_err(|e| format!("{what} tidak diubah: {}.", explain(&e)))?;
    Ok(0)
}

pub fn parse_date(s: &str, mut t: SYSTEMTIME) -> Option<SYSTEMTIME> {
    let n: Vec<u16> = s.split(['/', '-', '.']).map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [a, m, c] = n[..] else { return None };
    let (d, y) = if a > 31 { (c, a) } else { (a, c) };
    let y = if y < 100 { y + 2000 } else { y };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 => 28 + leap as u16,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=last).contains(&d) || !(1980..=2099).contains(&y) {
        return None;
    }
    (t.wDay, t.wMonth, t.wYear) = (d, m, y);
    Some(t)
}

pub fn parse_time(s: &str, mut t: SYSTEMTIME) -> Option<SYSTEMTIME> {
    let s = s.split(',').next()?;
    let n: Vec<u16> = s.split([':', '.']).map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let (h, m, d) = match n[..] {
        [h, m] => (h, m, 0),
        [h, m, d] => (h, m, d),
        _ => return None,
    };
    if h > 23 || m > 59 || d > 59 {
        return None;
    }
    (t.wHour, t.wMinute, t.wSecond, t.wMilliseconds) = (h, m, d, 0);
    Some(t)
}

fn help(topic: &str, io: &mut Io) -> Res {
    let (title, dim, end) = if io.screen { ("\x1b[93m", "\x1b[96m", "\x1b[0m") } else { ("", "", "") };
    if !topic.is_empty() {
        let Some((name, _)) = find(topic) else {
            return stop(format!("Tidak ada bantuan untuk '{topic}'. Ketik help untuk daftar perintah."));
        };
        let i = INFO.iter().find(|i| i.name == name).unwrap_or(&INFO[0]);
        writeln!(io.out, "{}\n\n  {title}{}{end}", i.short, i.usage)?;
        if !i.detail.is_empty() {
            writeln!(io.out)?;
            for line in i.detail.lines() {
                writeln!(io.out, "  {line}")?;
            }
        }
        if !i.aliases.is_empty() {
            writeln!(io.out, "\n  Nama lain: {}", i.aliases.join(", "))?;
        }
        return Ok(0);
    }
    writeln!(io.out, "{title}PERINTAH BAWAAN{end}   (help <perintah> untuk rinciannya)\n")?;
    for i in INFO {
        writeln!(io.out, "  {dim}{:<7}{end} {}", i.name, i.short)?;
    }
    writeln!(io.out, "\n{title}MENGGABUNGKAN PERINTAH{end}\n")?;
    for (k, v) in [
        ("a | b", "Kirim hasil a ke b."),
        ("a > file", "Simpan hasil ke file; >> menambahkan di akhir."),
        ("a < file", "Ambil masukan dari file."),
        ("a && b", "Jalankan b hanya jika a berhasil."),
        ("a || b", "Jalankan b hanya jika a gagal."),
        ("a & b", "Jalankan a, lalu b."),
        ("%NAMA%", "Isi sebuah variabel."),
    ] {
        writeln!(io.out, "  {dim}{k:<10}{end} {v}")?;
    }
    writeln!(io.out, "\n{title}TOMBOL{end}\n")?;
    for (k, v) in [
        ("Panah atas/bawah", "Riwayat perintah."),
        ("Tab", "Lengkapi nama file atau folder; tekan lagi untuk pilihan lain."),
        ("Ctrl+C", "Salin teks terpilih, atau hentikan program. Dua kali cepat: paksa berhenti."),
        ("Ctrl+V", "Tempel teks, gambar, atau file. Gambar disimpan dan alamatnya diketikkan."),
        ("Ctrl+Shift+D", "Bagi layar dua; otomatis saat agent AI bekerja. Klik untuk pindah sisi."),
        ("Ctrl+ dan Ctrl-", "Perbesar atau perkecil huruf; Ctrl+0 mengembalikannya."),
        ("Ctrl+T, Ctrl+W", "Buka atau tutup tab; Ctrl+Tab pindah tab."),
        ("Ctrl+,", "Pengaturan."),
    ] {
        writeln!(io.out, "  {dim}{k:<17}{end} {v}")?;
    }
    Ok(0)
}
