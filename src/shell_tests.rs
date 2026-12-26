//! Tes perintah bawaan, pipe, dan redirect. Setiap tes memakai folder
//! sementara sendiri, yang dihapus setelah tes selesai.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use crate::builtins::{apply_pattern, find, format_date, format_time, matches, parse_date, parse_time, thousands};
use crate::shell::{Host, Shell};
use crate::win::{self, Job};

#[derive(Default)]
struct Fake {
    screen: Mutex<String>,
    answers: Mutex<VecDeque<String>>,
    asked: Mutex<u32>,
    title: Mutex<String>,
    cancel: AtomicBool,
    job: Mutex<Option<Arc<Job>>>,
}

impl Host for Fake {
    fn print(&self, text: &str) {
        self.screen.lock().unwrap().push_str(text);
    }
    fn read_line(&self) -> Option<String> {
        *self.asked.lock().unwrap() += 1;
        self.answers.lock().unwrap().pop_front()
    }
    fn clear(&self) {
        self.screen.lock().unwrap().clear();
    }
    fn set_title(&self, title: &str) {
        *self.title.lock().unwrap() = title.into();
    }
    fn theme(&self, name: Option<&str>) -> Result<String, String> {
        name.map(|n| format!("tema {n}")).ok_or("daftar".into())
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(SeqCst)
    }
    fn set_job(&self, job: Option<Arc<Job>>) {
        *self.job.lock().unwrap() = job;
    }
}

struct Lab {
    tmp: TempDir,
    host: Arc<Fake>,
    sh: Shell,
}

impl Lab {
    fn new() -> Lab {
        let tmp = tempfile::Builder::new().prefix("rustcmd uji ").tempdir().unwrap();
        let host = Arc::new(Fake::default());
        let sh = Shell::new(host.clone(), tmp.path().to_path_buf());
        assert!(sh.cwd.starts_with(win::true_case(&std::env::temp_dir())), "tes harus di folder sementara");
        Lab { tmp, host, sh }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn file(&self, name: &str, text: &str) -> &Lab {
        let p = self.path(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
        self
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn has(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    fn answer(&self, a: &str) {
        self.host.answers.lock().unwrap().push_back(a.into());
    }

    fn asked(&self) -> u32 {
        std::mem::take(&mut self.host.asked.lock().unwrap())
    }

    /// Jalankan satu baris; hasilnya kode dan teks tanpa warna.
    fn run(&mut self, line: &str) -> (i32, String) {
        self.host.screen.lock().unwrap().clear();
        let code = self.sh.run_line(line);
        let raw = self.host.screen.lock().unwrap().clone();
        let mut out = String::new();
        let mut rest = raw.as_str();
        while let Some(i) = rest.find("\x1b[") {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            rest = &rest[rest.find('m').unwrap() + 1..];
        }
        (code, (out + rest).replace("\r\n", "\n"))
    }

    fn ok(&mut self, line: &str) -> String {
        let (code, out) = self.run(line);
        assert_eq!(code, 0, "{line}: {out}");
        out
    }

    fn fails(&mut self, line: &str) -> String {
        let (code, out) = self.run(line);
        assert_ne!(code, 0, "{line}: {out}");
        out
    }
}

// ---- cd, md, path dengan spasi ----

#[test]
fn cd_dan_md() {
    let mut l = Lab::new();
    let home = l.sh.cwd.clone();
    l.ok("md satu\\dua \"folder saya\"");
    assert!(l.has("satu/dua") && l.has("folder saya"));
    l.fails("md satu");
    l.ok("cd SATU\\dua");
    assert_eq!(l.sh.cwd, home.join("satu").join("dua"));
    l.ok("cd..");
    assert_eq!(l.sh.cwd, home.join("satu"));
    l.ok("cd ..\\folder saya"); // tanpa tanda kutip, seperti CMD
    assert_eq!(l.sh.cwd, home.join("folder saya"));
    assert_eq!(l.ok("cd").trim(), home.join("folder saya").display().to_string());
    l.fails("cd tidak-ada");
    l.ok("cd ../satu/dua");
    assert_eq!(l.sh.cwd, home.join("satu").join("dua"));
    l.ok("cd \\");
    assert!(l.sh.cwd.parent().is_none());
    l.ok(&format!("cd /d \"{}\"", home.display()));
    assert_eq!(l.sh.cwd, home);
    l.file("a.txt", "");
    assert!(l.fails("cd a.txt").contains("bukan folder"));
    // Kembali ke folder terakhir di drive yang sama.
    let letter = home.to_string_lossy()[..2].to_string();
    l.ok(&letter);
    assert_eq!(l.sh.cwd, home);
}

#[test]
fn nama_perintah_menempel() {
    assert_eq!(find("cd.."), Some(("cd", "..")));
    assert_eq!(find("CD\\"), Some(("cd", "\\")));
    assert_eq!(find("dir/w"), Some(("dir", "/w")));
    assert_eq!(find("echo."), Some(("echo", ".")));
    assert_eq!(find("mkdir"), Some(("md", "")));
    assert_eq!(find("cdrom"), None);
    assert_eq!(find("typed"), None);
    assert_eq!(find("path.py"), None);
}

// ---- dir ----

#[test]
fn dir_dan_opsinya() {
    let mut l = Lab::new();
    l.file("b.txt", "12345").file("a.log", "x").file("sub/c.txt", "1");
    let out = l.ok("dir");
    assert!(out.contains("<DIR>          sub") && out.contains("b.txt"));
    assert!(out.contains("2 file") && out.contains("6 byte"), "{out}");
    assert_eq!(l.ok("dir /b"), "a.log\nb.txt\nsub\n");
    assert_eq!(l.ok("dir /b *.txt"), "b.txt\n");
    assert_eq!(l.ok("dir /b /ad"), "sub\n");
    assert_eq!(l.ok("dir /b/a-d/o-s"), "b.txt\na.log\n");
    let deep = l.ok("dir /s /b *.txt");
    assert!(deep.contains("sub\\c.txt") && deep.lines().count() == 2, "{deep}");
    assert!(l.ok("dir /w").contains("[sub]"));
    l.fails("dir *.tidakada");
    l.fails("dir /z");
    l.fails("dir tidak\\ada");
}

// ---- echo, set, variabel ----

#[test]
fn echo_dan_variabel() {
    let mut l = Lab::new();
    assert_eq!(l.ok("echo Halo   \"dunia\""), "Halo   \"dunia\"\n");
    assert_eq!(l.ok("echo."), "\n");
    assert!(l.ok("echo").contains("aktif"));
    l.ok("set SAPA=Halo semua");
    assert_eq!(l.ok("echo %sapa%!"), "Halo semua!\n");
    l.ok("set \"KUTIP=a & b\"");
    assert_eq!(l.ok("echo %KUTIP%"), "a & b\n");
    assert_eq!(l.ok("set SAP"), "SAPA=Halo semua\n");
    assert_eq!(l.ok("set X=1 && echo %X%"), "1\n");
    l.ok("set SAPA=");
    assert_eq!(l.ok("echo %SAPA%"), "%SAPA%\n");
    l.fails("set SAPA");
    assert_eq!(l.ok("echo %CD%").trim(), l.sh.cwd.display().to_string());
    l.answer("Budi");
    l.ok("set /p NAMA=Siapa? ");
    assert_eq!(l.ok("echo %NAMA%"), "Budi\n");
    assert_eq!(l.ok("echo off & echo x"), "x\n");
    assert!(!l.sh.echo_on);
}

#[test]
fn hitungan() {
    let mut l = Lab::new();
    assert_eq!(l.ok("set /a 2+3*4"), "14\n");
    assert_eq!(l.ok("set /a N=(2+3)*4"), "20\n");
    assert_eq!(l.ok("set /a N+=1, N%2"), "1\n");
    assert_eq!(l.ok("echo %N%"), "21\n");
    assert_eq!(l.ok("set /a -7/2"), "-3\n");
    assert!(l.fails("set /a 1/0").contains("nol"));
    l.fails("set /a 1+");
    l.fails("set /a (1");
}

#[test]
fn path_hanya_di_sesi_ini() {
    let mut l = Lab::new();
    l.ok("path C:\\satu;C:\\dua");
    assert_eq!(l.ok("path"), "PATH=C:\\satu;C:\\dua\n");
    l.ok("path ;");
    assert_eq!(l.ok("path"), "PATH kosong.\n");
    assert!(std::env::var("PATH").is_ok_and(|p| !p.is_empty()));
}

// ---- type, copy, move, ren ----

#[test]
fn type_menampilkan_isi() {
    let mut l = Lab::new();
    l.file("a b.txt", "isi satu\n").file("c.txt", "isi dua");
    assert_eq!(l.ok("type \"a b.txt\""), "isi satu\n");
    assert_eq!(l.ok("type c.txt"), "isi dua\n");
    let both = l.ok("type *.txt");
    assert!(both.contains("isi satu") && both.contains("isi dua"));
    assert!(l.fails("type kosong.txt").contains("tidak ditemukan"));
    fs::write(l.path("lebar.txt"), [0xFF, 0xFE, b'O', 0, b'K', 0]).unwrap();
    assert!(l.ok("type lebar.txt").starts_with("OK"));
}

#[test]
fn copy_bertanya_sebelum_menimpa() {
    let mut l = Lab::new();
    l.file("a.txt", "baru").file("b.txt", "lama").file("folder/x", "");
    l.ok("copy a.txt c.txt");
    assert_eq!(l.read("c.txt"), "baru");
    assert_eq!(l.asked(), 0);
    l.answer("t");
    l.ok("copy a.txt b.txt");
    assert_eq!((l.read("b.txt").as_str(), l.asked()), ("lama", 1));
    l.answer("ya");
    l.ok("copy a.txt b.txt");
    assert_eq!((l.read("b.txt").as_str(), l.asked()), ("baru", 1));
    l.ok("copy /y a.txt b.txt");
    assert_eq!(l.asked(), 0);
    l.ok("copy *.txt folder");
    assert!(l.has("folder/a.txt") && l.has("folder/b.txt") && l.has("folder/c.txt"));
    l.ok("copy *.txt *.bak");
    assert_eq!(l.read("a.bak"), "baru");
    // "Semua" cukup dijawab sekali.
    l.answer("s");
    l.ok("copy *.txt folder");
    assert_eq!(l.asked(), 1);
}

#[test]
fn copy_menolak_yang_merusak() {
    let mut l = Lab::new();
    l.file("a.txt", "penting").file("b.txt", "juga");
    assert!(l.fails("copy /y a.txt A.TXT").contains("dirinya sendiri"));
    assert!(l.fails("copy /y a.txt").contains("dirinya sendiri"));
    assert_eq!(l.read("a.txt"), "penting");
    assert!(l.fails("copy *.txt belumada").contains("folder"));
    assert!(!l.has("belumada"));
    l.fails("copy a.txt tidak\\ada\\x.txt");
    l.fails("copy a.txt b.txt c.txt");
}

#[test]
fn copy_gabung_dan_nul() {
    let mut l = Lab::new();
    l.file("a.txt", "1").file("b.txt", "2");
    l.ok("copy a.txt+b.txt c.txt");
    assert_eq!(l.read("c.txt"), "12");
    l.ok("copy nul kosong.txt");
    assert_eq!(l.read("kosong.txt"), "");
    l.ok("type nul > juga.txt");
    assert_eq!(l.read("juga.txt"), "");
}

#[test]
fn move_file_dan_folder() {
    let mut l = Lab::new();
    l.file("a.txt", "1").file("b.txt", "2").file("asal/isi.txt", "3").file("tujuan/x", "");
    l.ok("move a.txt tujuan");
    assert!(!l.has("a.txt") && l.has("tujuan/a.txt"));
    l.ok("move asal tujuan");
    assert_eq!(l.read("tujuan/asal/isi.txt"), "3");
    l.file("a.txt", "baru");
    l.answer("t");
    l.ok("move a.txt b.txt");
    assert_eq!((l.read("a.txt").as_str(), l.read("b.txt").as_str()), ("baru", "2"));
    l.ok("move /y a.txt b.txt");
    assert_eq!(l.read("b.txt"), "baru");
    l.ok("move b.txt B.TXT");
    assert_eq!(win::true_case(&l.path("b.txt")).file_name().unwrap(), "B.TXT");
    l.file("c.txt", "");
    l.fails("move *.txt belumada");
    assert!(l.has("b.txt") && l.has("c.txt"));
    l.fails("move tujuan tujuan\\asal");
    assert!(l.has("tujuan/a.txt"));
}

#[test]
fn ren_tidak_pernah_menimpa() {
    let mut l = Lab::new();
    l.file("a.txt", "a").file("b.txt", "b");
    assert!(l.fails("ren a.txt b.txt").contains("sudah dipakai"));
    assert_eq!((l.read("a.txt").as_str(), l.read("b.txt").as_str()), ("a", "b"));
    l.ok("ren a.txt \"nama baru.txt\"");
    assert!(l.has("nama baru.txt"));
    l.ok("ren *.txt *.md");
    assert!(l.has("nama baru.md") && l.has("b.md"));
    l.fails("ren b.md sub\\b.md");
}

#[test]
fn pola_nama() {
    assert!(matches("*.txt", "A.TXT") && matches("a?c*", "abcd") && matches("*.*", "tanpa"));
    assert!(!matches("*.txt", "a.txtx") && !matches("a?", "a") && matches("*a*b", "xaxbab"));
    assert_eq!(apply_pattern("lap.2024.txt", "*.bak"), "lap.2024.bak");
    assert_eq!(apply_pattern("foto1.jpg", "gbr?1.*"), "gbro1.jpg");
    assert_eq!(apply_pattern("a.txt", "*"), "a.txt");
}

// ---- del dan rd: konfirmasi ----

#[test]
fn del_selalu_bertanya_kecuali_q() {
    let mut l = Lab::new();
    l.file("a.txt", "").file("b.txt", "").file("c.log", "");
    l.answer("t");
    l.fails("del a.txt");
    assert!(l.has("a.txt") && l.asked() == 1);
    // Tanpa jawaban sama sekali berarti tidak.
    l.fails("del *.txt");
    assert!(l.has("a.txt") && l.has("b.txt") && l.asked() == 1);
    // Jawaban yang tidak jelas ditanyakan lagi.
    l.answer("hmm");
    l.answer("y");
    l.ok("del a.txt");
    assert!(!l.has("a.txt") && l.asked() == 2);
    l.ok("del /q *.txt");
    assert!(!l.has("b.txt") && l.has("c.log") && l.asked() == 0);
    l.fails("del /q tidakada.txt");
}

#[test]
fn del_subfolder_dan_folder() {
    let mut l = Lab::new();
    l.file("a.tmp", "").file("sub/b.tmp", "").file("sub/c.txt", "").file("lain/d.tmp", "");
    l.answer("y");
    l.ok("del /s *.tmp");
    assert!(!l.has("a.tmp") && !l.has("sub/b.tmp") && !l.has("lain/d.tmp") && l.has("sub/c.txt"));
    // `del folder` hanya menghapus file di dalamnya, bukan foldernya.
    l.answer("y");
    l.ok("del sub");
    assert!(l.has("sub") && !l.has("sub/c.txt"));
}

#[test]
fn del_file_hanya_baca() {
    let mut l = Lab::new();
    l.file("a.txt", "");
    let mut p = fs::metadata(l.path("a.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(l.path("a.txt"), p).unwrap();
    assert!(l.fails("del /q a.txt").contains("/f"));
    assert!(l.has("a.txt"));
    l.ok("del /q /f a.txt");
    assert!(!l.has("a.txt"));
}

#[test]
fn rd_selalu_bertanya_kecuali_q() {
    let mut l = Lab::new();
    l.file("isi/dalam/a.txt", "");
    fs::create_dir(l.path("kosong")).unwrap();
    l.ok("rd kosong");
    assert!(!l.has("kosong"));
    assert!(l.fails("rd isi").contains("/s"));
    l.answer("t");
    l.fails("rd /s isi");
    l.fails("rd /s isi");
    assert!(l.has("isi/dalam/a.txt") && l.asked() == 2);
    l.answer("y");
    l.ok("rd /s isi");
    assert!(!l.has("isi") && l.asked() == 1);
    l.file("isi/dalam/a.txt", "");
    let mut p = fs::metadata(l.path("isi/dalam/a.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(l.path("isi/dalam/a.txt"), p).unwrap();
    l.ok("rd /s /q isi");
    assert!(!l.has("isi") && l.asked() == 0);
}

#[test]
fn rd_menolak_yang_berbahaya() {
    let mut l = Lab::new();
    l.file("isi/a.txt", "");
    l.ok("cd isi");
    l.fails("rd /s /q .");
    l.fails("rd /s /q ..");
    l.ok("cd ..");
    l.fails("rd /s /q isi\\a.txt");
    l.fails("rd /s /q *");
    assert!(l.has("isi/a.txt"));
}

#[test]
fn rd_tidak_mengikuti_tautan() {
    let mut l = Lab::new();
    l.file("asli/penting.txt", "x").file("buang/a.txt", "");
    // Junction tidak perlu hak administrator.
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(l.path("buang").join("tautan"))
        .arg(l.path("asli"))
        .output()
        .unwrap();
    assert!(made.status.success());
    l.ok("del /s /q buang\\*.txt");
    assert!(l.has("asli/penting.txt"));
    l.ok("rd /s /q buang");
    assert!(!l.has("buang") && l.has("asli/penting.txt"));
}

#[test]
fn jawaban_lewat_pipe() {
    let mut l = Lab::new();
    l.file("a.txt", "").file("b.txt", "");
    l.ok("echo t| del a.txt || echo batal");
    assert!(l.has("a.txt"));
    l.ok("echo y| del a.txt");
    assert!(!l.has("a.txt") && l.has("b.txt") && l.asked() == 0);
}

// ---- pipe, redirect, dan operator ----

#[test]
fn redirect_file() {
    let mut l = Lab::new();
    assert_eq!(l.ok("echo satu > \"hasil saya.txt\""), "");
    l.ok("echo dua >> \"hasil saya.txt\"");
    assert_eq!(l.read("hasil saya.txt"), "satu\ndua\n");
    assert_eq!(l.ok("type < \"hasil saya.txt\""), "satu\ndua\n");
    assert_eq!(l.ok("sort /r < \"hasil saya.txt\""), "satu\ndua\n");
    l.ok("set F=dari var.txt");
    l.ok("echo x > \"%F%\"");
    assert_eq!(l.read("dari var.txt"), "x\n");
    l.fails("type tidakada 2> galat.txt");
    assert!(l.read("galat.txt").contains("tidak ditemukan"));
    l.fails("type tidakada > semua.txt 2>&1");
    assert!(l.read("semua.txt").contains("tidak ditemukan"));
    assert_eq!(l.ok("echo hilang > nul"), "");
    l.fails("type < tidakada.txt");
    l.fails("echo x > tidak\\ada.txt");
}

#[test]
fn pipa_bawaan_dan_program() {
    let mut l = Lab::new();
    l.file("b.txt", "").file("a.txt", "").file("c.log", "");
    assert_eq!(l.ok("dir /b | findstr txt"), "a.txt\nb.txt\n");
    assert_eq!(l.ok("dir /b | findstr txt | sort /r"), "b.txt\na.txt\n");
    assert_eq!(l.ok("echo halo | findstr halo > hasil.txt & type hasil.txt").trim(), "halo");
    // Seperti CMD: cd di dalam pipe tidak memindahkan sesi ini.
    l.ok("md sub");
    let before = l.sh.cwd.clone();
    l.ok("cd sub | sort");
    assert_eq!(l.sh.cwd, before);
    // Penerima yang berhenti lebih dulu tidak membuat macet.
    l.file("besar.txt", &"baris panjang\n".repeat(200_000));
    l.ok("type besar.txt | cmd /c exit 0");
}

#[test]
fn dan_atau_lalu() {
    let mut l = Lab::new();
    assert_eq!(l.ok("echo a && echo b"), "a\nb\n");
    assert_eq!(l.ok("echo a || echo b"), "a\n");
    assert!(l.ok("type tidakada || echo gagal").ends_with("gagal\n"));
    let (_, out) = l.run("type tidakada && echo berhasil");
    assert!(!out.contains("berhasil"));
    assert_eq!(l.ok("echo a & echo b & echo c"), "a\nb\nc\n");
    assert!(l.fails("echo a |").contains("Sintaks"));
}

// ---- program lain ----

#[test]
fn kode_keluar_dan_argumen() {
    let mut l = Lab::new();
    assert_eq!(l.run("cmd /c exit 3").0, 3);
    assert_eq!(l.ok("echo %ERRORLEVEL%"), "3\n");
    assert_eq!(l.ok("cmd /c \"exit 1\" || echo gagal"), "gagal\n");
    let (code, out) = l.run("perintahngawur 1 2");
    assert_eq!(code, 9009);
    assert!(out.contains("tidak dikenali"));
    l.ok("set WARISAN=sampai");
    l.file("lihat.cmd", "@echo %WARISAN%-%~1\n");
    assert_eq!(l.ok("lihat \"dua kata\""), "sampai-dua kata\n");
    l.file("alat saya/uji.bat", "@cd\n");
    assert_eq!(l.ok("\"alat saya\\uji.bat\"").trim(), l.sh.cwd.display().to_string());
}

#[test]
fn ctrl_c_menghentikan_program_dan_sisanya() {
    let mut l = Lab::new();
    let host = l.host.clone();
    let stopper = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if host.screen.lock().unwrap().contains("127.0.0.1") {
                break;
            }
        }
        host.cancel.store(true, SeqCst);
        host.job.lock().unwrap().as_ref().unwrap().kill();
    });
    let start = std::time::Instant::now();
    let (code, out) = l.run("ping -n 30 127.0.0.1 & echo lanjut");
    stopper.join().unwrap();
    assert_ne!(code, 0);
    assert!(start.elapsed().as_secs() < 12 && !out.contains("lanjut"), "{out}");
}

// ---- lain-lain ----

#[test]
fn ver_title_theme_help_exit() {
    let mut l = Lab::new();
    assert!(l.ok("ver").starts_with("RustCMD [Versi"));
    l.ok("title Judul Saya");
    assert_eq!(*l.host.title.lock().unwrap(), "Judul Saya");
    assert_eq!(l.ok("theme cmd klasik"), "tema cmd klasik\n");
    let all = l.ok("help");
    for name in ["cd", "dir", "cls", "echo", "type", "copy", "move", "del", "ren", "md", "rd", "set", "path", "ver", "date", "time", "title", "theme", "help", "exit"] {
        assert!(all.lines().any(|x| x.trim_start().starts_with(&format!("{name} "))), "{name}");
        assert!(!l.ok(&format!("help {name}")).is_empty());
        assert!(!l.ok(&format!("{name} /?")).is_empty());
    }
    l.fails("help ngawur");
    l.run("echo x");
    l.host.print("sisa");
    assert_eq!(l.ok("cls"), "");
    assert_eq!(l.run("exit 7 & echo tidak"), (7, String::new()));
    assert_eq!(l.sh.exit, Some(7));
}

#[test]
fn tanggal_dan_jam() {
    let mut l = Lab::new();
    assert_eq!(l.ok("date /t").trim(), format_date(&win::now()));
    assert_eq!(l.ok("time /t").trim().len(), format_time(&win::now()).len());
    // Enter kosong tidak mengubah apa pun.
    l.answer("");
    assert!(l.ok("date").contains("sekarang"));
    let t = parse_date("29/02/2024", win::now()).unwrap();
    assert_eq!((t.wDay, t.wMonth, t.wYear), (29, 2, 2024));
    assert_eq!(parse_date("2025-12-31", win::now()).map(|t| t.wDay), Some(31));
    for bad in ["29/02/2023", "32/01/2024", "1/13/2024", "abc", "1/2"] {
        assert!(parse_date(bad, win::now()).is_none(), "{bad}");
    }
    assert_eq!(parse_time("23:59", win::now()).map(|t| (t.wHour, t.wMinute, t.wSecond)), Some((23, 59, 0)));
    assert!(parse_time("24:00", win::now()).is_none());
    assert_eq!(thousands(1234567), "1.234.567");
}

#[test]
fn path_dan_nama_khusus() {
    let l = Lab::new();
    assert_eq!(l.sh.resolve("nul"), Path::new(r"\\.\NUL"));
    assert_eq!(l.sh.resolve("a/b/../c"), l.sh.cwd.join("a").join("c"));
    assert_eq!(l.sh.resolve("a\\"), l.sh.cwd.join("a"));
    assert_eq!(l.sh.resolve("C:\\"), Path::new("C:\\"));
}
