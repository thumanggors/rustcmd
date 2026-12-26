#![windows_subsystem = "windows"]

mod agent;
mod app;
mod builtins;
mod decode;
mod editor;
mod icon;
mod keys;
mod parser;
mod paste;
mod program;
mod pty;
mod session;
mod shell;
mod term;
mod theme;
mod view;
mod win;

#[cfg(test)]
mod shell_tests;

use std::path::{Path, PathBuf};

use eframe::egui::{self, IconData, ScreenshotCallback, ViewportBuilder, ViewportCommand, WindowLevel};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use app::App;
use theme::Store;

#[derive(Default)]
struct Options {
    /// Simpan gambar jendela ke file ini, lalu keluar.
    screenshot: Option<PathBuf>,
    commands: Vec<String>,
    settings: bool,
    /// Folder awal, dari menu klik kanan Explorer.
    folder: Option<PathBuf>,
}

fn options() -> Options {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.to_lowercase().as_str() {
            "--screenshot" => o.screenshot = args.next().map(PathBuf::from),
            "--pengaturan" => o.settings = true,
            "/d" => o.folder = args.next().and_then(|a| folder(&a)),
            // Seperti cmd /k: jalankan perintah, lalu biarkan jendela terbuka.
            "/k" => o.commands.extend(args.next()),
            _ => {}
        }
    }
    o
}

/// Explorer mengirim `C:\folder\.` atau `C:\\.`; rapikan, dan abaikan jika foldernya tidak ada.
fn folder(arg: &str) -> Option<PathBuf> {
    let dir: PathBuf = Path::new(arg).components().collect();
    (dir.is_absolute() && dir.is_dir()).then_some(dir)
}

/// Folder tempat RustCMD dipanggil; jika dibuka lewat klik ganda atau pintasan, folder pengguna.
fn start_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).filter(|p| p.is_dir());
    let own = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let system = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("System32"));
    pick_start(std::env::current_dir().ok(), &[own, system], home)
}

/// Windows membuka program administrator di System32, jadi folder itu, seperti
/// folder RustCMD sendiri, bukan pilihan pengguna.
fn pick_start(cwd: Option<PathBuf>, ignored: &[Option<PathBuf>], home: Option<PathBuf>) -> PathBuf {
    let same = |d: &Path| ignored.iter().flatten().any(|i| i.as_os_str().eq_ignore_ascii_case(d));
    match cwd {
        Some(d) if !same(&d) => d,
        d => home.or(d).unwrap_or_else(|| PathBuf::from(r"C:\")),
    }
}

struct Window {
    app: App,
    screenshot: Option<PathBuf>,
    frames: u32,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.draw(ui);
        if let Some(file) = &self.screenshot {
            let ctx = ui.ctx();
            self.frames += 1;
            if self.frames == 120 {
                let file = file.clone();
                let save = ScreenshotCallback::new(move |image| {
                    let ok = paste::save_png(&file, &image).is_ok();
                    std::process::exit(if ok { 0 } else { 1 });
                });
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(save));
            }
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result {
    let o = options();
    let size = 64;
    let icon = IconData { rgba: icon::rgba(size), width: size, height: size };
    let mut viewport = ViewportBuilder::default()
        .with_title("RustCMD")
        .with_icon(icon)
        .with_decorations(false)
        .with_inner_size([1000.0, 660.0])
        .with_min_inner_size([660.0, 340.0]);
    if o.screenshot.is_some() {
        viewport = viewport.with_active(false).with_window_level(WindowLevel::AlwaysOnBottom);
    }
    let native = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "RustCMD",
        native,
        Box::new(move |cc| {
            let store = Store::open(&Store::default_dir(), o.screenshot.is_some());
            let mut app = App::new(&cc.egui_ctx, store, o.folder.unwrap_or_else(start_dir));
            app.settings_open = o.settings;
            app.always_active = o.screenshot.is_some();
            if let Ok(h) = cc.window_handle()
                && let RawWindowHandle::Win32(h) = h.as_raw()
            {
                app.window =Some(h.hwnd.get());
            }
            for c in &o.commands {
                app.queue(c);
            }
            Ok(Box::new(Window { app, screenshot: o.screenshot, frames: 0 }))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_dari_explorer() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("folder saya & lain");
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(folder(&format!(r"{}\.", dir.display())).unwrap().as_os_str(), dir.as_os_str());
        assert_eq!(folder(r"C:\\.").unwrap().as_os_str(), r"C:\");
        assert_eq!(folder(&format!(r"{}\tidak-ada\.", dir.display())), None);
        assert_eq!(folder("."), None);
    }

    #[test]
    fn folder_awal() {
        let p = |s: &str| Some(PathBuf::from(s));
        let ignored = [p(r"C:\Program Files\RustCMD"), p(r"C:\WINDOWS\System32")];
        let start = |cwd, home| pick_start(cwd, &ignored, home);
        assert_eq!(start(p(r"D:\kerja"), p(r"C:\Users\a")), PathBuf::from(r"D:\kerja"));
        assert_eq!(start(p(r"C:\Windows\system32"), p(r"C:\Users\a")), PathBuf::from(r"C:\Users\a"));
        assert_eq!(start(p(r"C:\Program Files\RustCMD"), p(r"C:\Users\a")), PathBuf::from(r"C:\Users\a"));
        assert_eq!(start(p(r"C:\Windows\System32"), None), PathBuf::from(r"C:\Windows\System32"));
        assert_eq!(start(None, None), PathBuf::from(r"C:\"));
    }
}
