//! Mencari dan menjalankan program lain (git, python, node, ...).

use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::JoinHandle;

use crate::decode::Decoder;
use crate::shell::{Host, Out, Shell, Streams};
use crate::win::{self, Job, explain};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Console,
    Window,
    Batch,
    Document,
}

pub struct Launch {
    pub path: PathBuf,
    /// Argumen persis seperti yang diketik, termasuk tanda kutipnya.
    pub tail: String,
    pub kind: Kind,
}

/// Ada di disk? Alias Microsoft Store tidak terbaca oleh `is_file`.
fn is_program_file(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir()) && !p.is_dir()
}

fn extension(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn runnable(p: &Path) -> bool {
    matches!(extension(p).as_str(), "exe" | "com" | "bat" | "cmd")
}

/// Cari di folder aktif, lalu di PATH, sama seperti CMD.
pub fn find(shell: &Shell, name: &str) -> Option<PathBuf> {
    let try_at = |base: PathBuf| -> Option<PathBuf> {
        if runnable(&base) && is_program_file(&base) {
            return Some(base);
        }
        ["com", "exe", "bat", "cmd"].iter().find_map(|ext| {
            let mut s = base.clone().into_os_string();
            s.push(format!(".{ext}"));
            let p = PathBuf::from(s);
            is_program_file(&p).then_some(p)
        })
    };
    let here = shell.resolve(name);
    if let Some(p) = try_at(here.clone()) {
        return Some(p);
    }
    if !name.contains(['\\', '/', ':']) {
        let path = shell.var("PATH").unwrap_or_default();
        for dir in path.split(';').map(|d| d.trim().trim_matches('"')).filter(|d| !d.is_empty()) {
            if let Some(p) = try_at(Path::new(dir).join(name)) {
                return Some(p);
            }
        }
    }
    // Dokumen: dibuka dengan program bawaannya.
    (here.extension().is_some() && here.is_file()).then_some(here)
}

/// Program berjendela (bukan konsol) dikenali dari kepala file EXE.
fn has_window(path: &Path) -> bool {
    let read = || -> Option<u16> {
        let mut head = Vec::new();
        std::fs::File::open(path).ok()?.take(4096).read_to_end(&mut head).ok()?;
        let at = u32::from_le_bytes(head.get(0x3c..0x40)?.try_into().ok()?) as usize;
        (head.get(at..at + 4)? == b"PE\0\0").then_some(())?;
        Some(u16::from_le_bytes(head.get(at + 92..at + 94)?.try_into().ok()?))
    };
    read() == Some(2)
}

impl Launch {
    pub fn new(path: PathBuf, tail: String) -> Launch {
        let kind = match extension(&path).as_str() {
            "bat" | "cmd" => Kind::Batch,
            "exe" | "com" if has_window(&path) => Kind::Window,
            "exe" | "com" => Kind::Console,
            _ => Kind::Document,
        };
        Launch { path, tail: tail.trim_end().to_string(), kind }
    }

    /// Tidak ditunggu: program berjendela dan dokumen.
    pub fn is_detached(&self) -> bool {
        matches!(self.kind, Kind::Window | Kind::Document)
    }

    /// File .bat dan .cmd hanya bisa dibaca oleh cmd.exe milik Windows.
    pub fn program(&self, shell: &Shell) -> PathBuf {
        if self.kind != Kind::Batch {
            return self.path.clone();
        }
        let root = shell.var("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&root).join(r"System32\cmd.exe")
    }

    pub fn arguments(&self) -> String {
        match self.kind {
            Kind::Batch => format!("/d /s /c \"\"{}\"{}\"", self.path.display(), self.tail),
            _ => self.tail.trim_start().to_string(),
        }
    }

    pub fn open(&self, shell: &Shell) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {}.", self.path.display(), explain(&e));
        if self.kind == Kind::Document {
            return win::open_document(&self.path, self.tail.trim(), &shell.cwd).map_err(fail);
        }
        let mut c = self.command(shell);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.spawn().map(drop).map_err(fail)
    }

    fn command(&self, shell: &Shell) -> Command {
        let mut c = Command::new(self.program(shell));
        let args = self.arguments();
        if !args.is_empty() {
            c.raw_arg(args);
        }
        c.env_clear().envs(shell.vars()).current_dir(&shell.cwd);
        c
    }

    /// Jalankan dengan masukan/keluaran yang sudah diarahkan.
    pub fn spawn(&self, shell: &Shell, s: Streams, job: &Job) -> Result<Running, String> {
        if self.kind == Kind::Document {
            return Err(format!("{} bukan program.", self.path.display()));
        }
        let mut c = self.command(shell);
        c.creation_flags(CREATE_NO_WINDOW);
        // Tanpa ini Python menahan keluarannya sampai selesai.
        for (k, v) in [("PYTHONUNBUFFERED", "1"), ("PYTHONIOENCODING", "utf-8")] {
            if shell.var(k).is_none() {
                c.env(k, v);
            }
        }
        c.stdin(s.input.stdio());
        let stdio = |o: Out| match o {
            Out::Screen(h) => (Stdio::piped(), Some(h)),
            Out::File(f) => (f.into(), None),
            Out::Pipe(p) => (p.into(), None),
        };
        let (out, out_host) = stdio(s.out);
        let (err, err_host) = stdio(s.err);
        c.stdout(out).stderr(err);
        let spawned = c.spawn();
        drop(c); // tutup ujung pipe milik kita
        let mut child = spawned.map_err(|e| format!("{}: {}.", self.path.display(), explain(&e)))?;
        let _ = job.add(child.as_raw_handle() as _);
        let mut readers = Vec::new();
        if let (Some(r), Some(h)) = (child.stdout.take(), out_host) {
            readers.push(forward(r, h));
        }
        if let (Some(r), Some(h)) = (child.stderr.take(), err_host) {
            readers.push(forward(r, h));
        }
        if shell.host.cancelled() {
            job.kill(); // Ctrl+C ditekan tepat sebelum program mulai
        }
        Ok(Running { child, readers })
    }
}

fn forward(mut from: impl Read + Send + 'static, host: Arc<dyn Host>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut decoder = Decoder::default();
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n @ 1..) = from.read(&mut buf) {
            host.print(&decoder.push(&buf[..n]));
        }
        host.print(&decoder.finish());
    })
}

pub struct Running {
    child: Child,
    readers: Vec<JoinHandle<()>>,
}

impl Running {
    pub fn wait(mut self) -> i32 {
        let code = self.child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
        for r in self.readers {
            let _ = r.join();
        }
        code
    }
}
