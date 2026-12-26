//! Tes jendela tanpa membuka jendela: tombol dikirim langsung ke aplikasi.

use std::time::{Duration, Instant};

use tempfile::TempDir;

use super::*;
use crate::term::Color;

struct Lab {
    tmp: TempDir,
    ctx: Context,
    app: App,
    copied: Option<String>,
}

impl Lab {
    fn new() -> Lab {
        let tmp = tempfile::Builder::new().prefix("rustcmd jendela ").tempdir().unwrap();
        let ctx = Context::default();
        let store = Store::open(&tmp.path().join("data"), false);
        let work = tmp.path().join("kerja");
        std::fs::create_dir(&work).unwrap();
        let app = App::new(&ctx, store, work);
        let mut l = Lab { tmp, ctx, app, copied: None };
        l.frame(vec![]);
        l.frame(vec![]);
        l
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 640.0))),
            focused: true,
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear(); // tidak ada layar yang menggambarnya
        for c in out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                self.copied = Some(t);
            }
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![Event::ModifiersChanged(modifiers), event(true)]);
        self.frame(vec![event(false), Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
    }

    fn screen(&self) -> String {
        let t = lock(&self.app.tabs[self.app.active].session.shared.term);
        t.grid.lines.iter().map(|l| l.text(0, usize::MAX).trim_end().to_string() + "\n").collect()
    }

    fn wait(&mut self, what: &str, done: impl Fn(&Lab) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(20), "menunggu {what}:\n{}", self.screen());
            std::thread::sleep(Duration::from_millis(10));
            self.frame(vec![]);
        }
    }

    fn idle(&self) -> bool {
        let s = &self.app.tabs[self.app.active].session;
        s.is_idle() && s.queue.is_empty()
    }

    fn command(&mut self, line: &str) {
        self.text(line);
        self.key(Key::Enter, Modifiers::NONE);
        self.wait(line, Lab::idle);
    }

    fn typed(&self) -> String {
        self.app.tabs[self.app.active].session.editor.text()
    }
}

#[test]
fn mengetik_menjalankan_dan_riwayat() {
    let mut l = Lab::new();
    l.command("echo halo dunia");
    assert!(l.screen().contains("\nhalo dunia\n"), "{}", l.screen());
    l.command("md folder_baru");
    assert!(l.tmp.path().join("kerja/folder_baru").is_dir());
    l.key(Key::ArrowUp, Modifiers::NONE);
    l.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(l.typed(), "echo halo dunia");
    l.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(l.typed(), "md folder_baru");
    l.key(Key::Escape, Modifiers::NONE);
    l.text("cd fol");
    l.key(Key::Tab, Modifiers::NONE);
    assert_eq!(l.typed(), "cd folder_baru");
}

#[test]
fn tab_ukuran_huruf_dan_tema() {
    let mut l = Lab::new();
    l.key(Key::T, Modifiers::CTRL);
    assert_eq!((l.app.tabs.len(), l.app.active), (2, 1));
    l.key(Key::Tab, Modifiers::CTRL);
    assert_eq!(l.app.active, 0);
    l.key(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(l.app.active, 1);
    l.command("exit");
    l.wait("tab tertutup", |l| l.app.tabs.len() == 1);

    let size = |l: &Lab| lock(&l.app.store).settings.ukuran_huruf;
    l.key(Key::Plus, Modifiers::CTRL);
    l.key(Key::Equals, Modifiers::CTRL);
    assert_eq!(size(&l), FONT_DEFAULT + 2.0);
    l.key(Key::Minus, Modifiers::CTRL);
    assert_eq!(size(&l), FONT_DEFAULT + 1.0);
    l.key(Key::Num0, Modifiers::CTRL);
    assert_eq!(size(&l), FONT_DEFAULT);

    l.command("theme amber");
    l.frame(vec![]);
    assert_eq!(l.app.look().1.name, "Amber CRT");
    let again = Store::open(&l.tmp.path().join("data"), false);
    assert_eq!(again.current().name, "Amber CRT");
}

#[test]
fn salin_dan_tempel() {
    let mut l = Lab::new();
    l.frame(vec![Event::Paste("echo tempel".into())]);
    assert_eq!(l.typed(), "echo tempel");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("echo", Lab::idle);
    l.key(Key::A, Modifiers::CTRL);
    l.frame(vec![Event::Copy]);
    l.frame(vec![]);
    assert!(l.copied.as_ref().is_some_and(|c| c.contains("\r\ntempel\r\n")), "{:?}", l.copied);
    // Beberapa baris baru dijalankan setelah disetujui.
    l.frame(vec![Event::Paste("echo satu\r\necho dua\r\n".into())]);
    l.frame(vec![]);
    assert!(matches!(l.app.dialog, Some(Dialog::Paste(_))) && l.typed().is_empty());
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("dua baris", |l| l.idle() && l.screen().contains("\ndua\n"));
    assert!(l.screen().contains("\nsatu\n"));
}

#[test]
fn seret_tetikus_memilih_teks() {
    let mut l = Lab::new();
    l.command("cls");
    let at = |x: f32, y: f32| egui::pos2(x, TITLE_HEIGHT + 12.0 + y);
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    l.frame(vec![Event::PointerMoved(at(13.0, 6.0))]);
    l.frame(vec![button(at(13.0, 6.0), true)]);
    l.frame(vec![Event::PointerMoved(at(120.0, 6.0))]);
    l.frame(vec![Event::PointerMoved(at(500.0, 6.0))]);
    l.frame(vec![button(at(500.0, 6.0), false)]);
    l.frame(vec![Event::Copy]);
    l.frame(vec![]);
    assert!(l.copied.as_ref().is_some_and(|c| c.contains("@rustcmd:")), "{:?}", l.copied);
}

#[test]
fn konfirmasi_hapus_di_layar() {
    let mut l = Lab::new();
    let file = l.tmp.path().join("kerja").join("a.txt");
    std::fs::write(&file, "").unwrap();
    l.text("del a.txt");
    l.key(Key::Enter, Modifiers::NONE);
    let asking = |l: &Lab| matches!(l.app.tabs[0].session.mode(), Mode::Asking);
    l.wait("pertanyaan", asking);
    l.frame(vec![Event::Copy]); // Ctrl+C membatalkan
    l.wait("batal", Lab::idle);
    assert!(file.exists());
    l.text("del a.txt");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("pertanyaan", asking);
    l.command("y");
    assert!(!file.exists());
}

#[test]
fn program_interaktif_dan_ctrl_c() {
    let mut l = Lab::new();
    // Program di konsol semu: keluaran langsung tampil, masukan sampai.
    l.text("cmd /q /d /k prompt siap$g");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("konsol", |l| l.screen().contains("siap>"));
    l.text("echo dari-dalam");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("jawaban", |l| l.screen().contains("\ndari-dalam"));
    l.text("exit 5");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("selesai", Lab::idle);
    assert_eq!(lock(&l.app.tabs[0].session.shared.state).errorlevel, 5);

    l.text("ping -n 60 127.0.0.1 & echo lanjut");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("ping", |l| l.screen().matches("127.0.0.1").count() >= 3);
    let start = Instant::now();
    l.frame(vec![Event::Copy]);
    l.wait("berhenti", Lab::idle);
    assert!(start.elapsed() < Duration::from_secs(8));
    assert!(!l.screen().contains("\nlanjut"), "{}", l.screen());
    // Keluaran lama tetap ada setelah program selesai.
    assert!(l.screen().contains("dari-dalam"));
    l.command("echo masih bisa");
    assert!(l.screen().contains("\nmasih bisa\n"));
}

/// Agent palsu: menunggu satu baris masukan, menampilkannya, lalu selesai.
fn fake_agent(l: &Lab) {
    let script = "@echo off\r\necho agent-mulai\r\nset /p X=\r\necho dapat:%X%\r\n";
    std::fs::write(l.tmp.path().join("kerja").join("claude.cmd"), script).unwrap();
}

#[test]
fn layar_dibagi_selama_agent_bekerja() {
    let mut l = Lab::new();
    fake_agent(&l);
    let full = lock(&l.app.tabs[0].session.shared.term).grid.cols;
    l.text("claude");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent", |l| l.screen().contains("agent-mulai"));
    assert!(l.app.tabs[0].side.is_some() && !l.app.tabs[0].on_side);
    l.frame(vec![]);
    let half = lock(&l.app.tabs[0].session.shared.term).grid.cols;
    assert!(half < full / 2 + 2, "{half} dari {full}");
    // Ketikan masih masuk ke agent; setelah selesai layar kembali utuh.
    l.text("halo");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent selesai", |l| l.idle() && l.app.tabs[0].side.is_none());
    assert!(l.screen().contains("dapat:halo"));
    l.frame(vec![]);
    assert_eq!(lock(&l.app.tabs[0].session.shared.term).grid.cols, full);
}

#[test]
fn sisi_kedua_bisa_dipakai_dan_tidak_hilang() {
    let mut l = Lab::new();
    fake_agent(&l);
    l.text("claude");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent", |l| l.screen().contains("agent-mulai"));
    let shift = Modifiers::CTRL | Modifiers::SHIFT;
    l.key(Key::ArrowRight, shift);
    assert!(l.app.tabs[0].on_side);
    l.text("echo di-kanan");
    l.key(Key::Enter, Modifiers::NONE);
    let right = |l: &Lab| -> String {
        let t = lock(&l.app.tabs[0].side.as_ref().unwrap().session.shared.term);
        t.grid.lines.iter().map(|x| x.text(0, usize::MAX) + "\n").collect()
    };
    l.wait("sisi kanan", |l| right(l).contains("\ndi-kanan\n"));
    assert!(right(&l).contains("Agent claude"));
    assert!(!l.screen().contains("di-kanan"));
    l.key(Key::ArrowLeft, shift);
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent selesai", Lab::idle);
    l.frame(vec![]);
    assert!(l.app.tabs[0].side.is_some(), "sisi yang sudah dipakai tidak boleh hilang sendiri");
    l.key(Key::D, shift);
    assert!(l.app.tabs[0].side.is_none());
}

#[test]
fn sisi_kedua_ditutup_atau_dimatikan() {
    let mut l = Lab::new();
    fake_agent(&l);
    l.text("claude");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent", |l| l.screen().contains("agent-mulai"));
    // Ditutup pengguna: tidak muncul lagi selama agent yang sama bekerja.
    l.key(Key::D, Modifiers::CTRL | Modifiers::SHIFT);
    l.frame(vec![]);
    assert!(l.app.tabs[0].side.is_none());
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent selesai", Lab::idle);
    lock(&l.app.store).settings.bagi_layar = false;
    l.command("cls");
    l.text("claude");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent", |l| l.screen().contains("agent-mulai"));
    assert!(l.app.tabs[0].side.is_none());
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent selesai", Lab::idle);
}

#[test]
fn tempel_gambar() {
    let mut l = Lab::new();
    let image = egui::ColorImage::filled([40, 30], Color32::RED);
    l.text("echo ");
    l.frame(vec![Event::PasteImage(Arc::new(image))]);
    let typed = l.typed();
    let file = PathBuf::from(typed.strip_prefix("echo ").unwrap().trim_matches('"'));
    assert!(typed.ends_with(".png") || typed.ends_with(".png\""), "{typed}");
    assert!(std::fs::read(&file).unwrap().starts_with(b"\x89PNG"));
    assert!(l.app.toast.is_some());
    std::fs::remove_file(file).unwrap(); // dibuat tes ini, di folder sementara

    // Ke program yang sedang berjalan, alamatnya dikirim sebagai ketikan.
    l.key(Key::Escape, Modifiers::NONE);
    fake_agent(&l);
    l.text("claude");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent", |l| l.screen().contains("agent-mulai"));
    l.app.paste_files(&[PathBuf::from(r"C:\x\gambar.png")]);
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("agent selesai", Lab::idle);
    assert!(l.screen().contains(r"dapat:C:\x\gambar.png"), "{}", l.screen());
}

#[test]
fn riwayat_panjang_tetap_ringan() {
    let mut l = Lab::new();
    let long = l.tmp.path().join("kerja").join("panjang.txt");
    std::fs::write(&long, "kolom yang cukup panjang untuk satu baris penuh di layar ini\n".repeat(15_000)).unwrap();
    l.command("type panjang.txt");
    let start = Instant::now();
    for _ in 0..50 {
        l.frame(vec![]);
    }
    let each = start.elapsed() / 50;
    assert!(each < Duration::from_millis(16), "satu gambar butuh {each:?}");
    // Page Up menggulung ke atas, mengetik kembali ke bawah.
    l.key(Key::PageUp, Modifiers::NONE);
    l.frame(vec![]);
    assert!(!l.app.tabs[0].view.at_bottom());
    l.text("x");
    assert!(l.app.tabs[0].view.at_bottom());
}

#[test]
fn prompt_menampilkan_folder_dan_branch() {
    let mut l = Lab::new();
    let git = l.tmp.path().join("kerja").join(".git");
    std::fs::create_dir(&git).unwrap();
    std::fs::write(git.join("HEAD"), "ref: refs/heads/utama\n").unwrap();
    l.command("cd .");
    let prompt = l.app.tabs[0].session.prompt();
    let text: String = prompt.iter().map(|c| c.c).collect();
    assert!(text.ends_with("\\kerja (utama)$ "), "{text}");
    assert!(prompt.iter().any(|c| c.style.fg == Color::Branch));
    l.command("theme cmd klasik");
    let text: String = l.app.tabs[0].session.prompt().iter().map(|c| c.c).collect();
    assert!(text.ends_with("\\kerja (utama)>") && !text.contains('@'), "{text}");
}

#[test]
fn menutup_tab_yang_sibuk_bertanya_dulu() {
    let mut l = Lab::new();
    l.key(Key::T, Modifiers::CTRL);
    l.text("ping -n 60 127.0.0.1");
    l.key(Key::Enter, Modifiers::NONE);
    l.wait("ping", |l| !l.idle());
    l.key(Key::W, Modifiers::CTRL);
    assert!(l.app.tabs.len() == 2 && matches!(l.app.dialog, Some(Dialog::CloseTab(_))));
    l.key(Key::Enter, Modifiers::NONE);
    assert_eq!(l.app.tabs.len(), 1);
}
