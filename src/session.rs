//! Satu tab: layar, baris ketikan, dan utas yang menjalankan perintah.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::agent;
use crate::editor::Editor;
use crate::program::Launch;
use crate::pty::Pty;
use crate::shell::{Host, Shell};
use crate::term::{Cell, Color, Style, Term, cells_of};
use crate::theme::Store;
use crate::win::{Job, explain};

/// Kode keluar program yang dihentikan dengan Ctrl+C.
const INTERRUPTED: i32 = 0xC000013A_u32 as i32;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub enum Mode {
    Idle,
    Busy,
    /// Perintah bawaan sedang bertanya.
    Asking,
    Interactive(Arc<Pty>),
}

pub struct State {
    pub mode: Mode,
    pub cwd: PathBuf,
    pub branch: Option<String>,
    pub echo_on: bool,
    pub title: Option<String>,
    pub errorlevel: i32,
    pub running: String,
    agent: Option<(&'static str, PathBuf)>,
    job: Option<Arc<Job>>,
    answer: Option<Sender<Option<String>>>,
    last_interrupt: Option<Instant>,
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Shared {
    pub term: Mutex<Term>,
    pub state: Mutex<State>,
    pub closed: AtomicBool,
    cancel: AtomicBool,
    store: Arc<Mutex<Store>>,
    wake: Wake,
}

impl Host for Shared {
    fn print(&self, text: &str) {
        lock(&self.term).write(text);
        (self.wake)();
    }

    fn read_line(&self) -> Option<String> {
        if self.cancelled() {
            return None;
        }
        let (tx, rx) = channel();
        {
            let mut s = lock(&self.state);
            s.answer = Some(tx);
            s.mode = Mode::Asking;
        }
        (self.wake)();
        let answer = rx.recv().ok().flatten();
        lock(&self.state).mode = Mode::Busy;
        answer
    }

    fn clear(&self) {
        lock(&self.term).clear();
        (self.wake)();
    }

    fn set_title(&self, title: &str) {
        lock(&self.state).title = (!title.is_empty()).then(|| title.to_string());
        (self.wake)();
    }

    fn theme(&self, name: Option<&str>) -> Result<String, String> {
        let mut store = lock(&self.store);
        let result = match name {
            Some(n) => store.choose(n),
            None => {
                store.reload();
                Ok(store.list())
            }
        };
        (self.wake)();
        result
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(SeqCst)
    }

    fn set_job(&self, job: Option<Arc<Job>>) {
        lock(&self.state).job = job;
    }

    fn run_interactive(&self, launch: &Launch, shell: &Shell) -> Option<Result<i32, String>> {
        let agent = agent::detect(&launch.path, &launch.tail);
        if let Some(name) = agent {
            lock(&self.state).agent = Some((name, shell.cwd.clone()));
            self.wait_for_split();
        }
        let result = self.run_console(launch, shell);
        lock(&self.state).agent = None;
        Some(result)
    }
}

impl Shared {
    /// Beri jendela waktu membagi layar dulu, supaya agent langsung mulai
    /// dengan ukuran yang benar dan tidak perlu menggambar ulang.
    fn wait_for_split(&self) {
        let size = || {
            let t = lock(&self.term);
            (t.grid.cols, t.grid.rows)
        };
        let before = size();
        let start = Instant::now();
        (self.wake)();
        while size() == before && !self.cancelled() && start.elapsed() < Duration::from_millis(400) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn run_console(&self, launch: &Launch, shell: &Shell) -> Result<i32, String> {
        let (cols, rows) = {
            let mut t = lock(&self.term);
            t.begin_interactive();
            (t.grid.cols, t.grid.rows)
        };
        let (pty, mut output) = match Pty::start(launch, shell, cols, rows) {
            Ok(p) => p,
            Err(e) => {
                lock(&self.term).end_interactive();
                return Err(format!("{}: {}.", launch.path.display(), explain(&e)));
            }
        };
        lock(&self.state).mode = Mode::Interactive(pty.clone());
        if self.cancelled() {
            pty.kill(); // Ctrl+C ditekan tepat sebelum program mulai
        }
        (self.wake)();
        let code = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut buf = [0u8; 32 * 1024];
                while let Ok(n @ 1..) = output.read(&mut buf) {
                    let reply = {
                        let mut t = lock(&self.term);
                        t.write_bytes(&buf[..n]);
                        std::mem::take(&mut t.grid.replies)
                    };
                    if !reply.is_empty() {
                        pty.send(&reply);
                    }
                    (self.wake)();
                }
            });
            let code = pty.wait();
            pty.close();
            code
        });
        lock(&self.term).end_interactive();
        lock(&self.state).mode = Mode::Busy;
        if code == INTERRUPTED {
            self.cancel.store(true, SeqCst); // hentikan juga sisa baris perintahnya
        }
        Ok(code)
    }
}

const BANNER: [&str; 5] = [
    r"    ____             __  ________  _______",
    r"   / __ \__  _______/ /_/ ____/  |/  / __ \",
    r"  / /_/ / / / / ___/ __/ /   / /|_/ / / / /",
    r" / _, _/ /_/ (__  ) /_/ /___/ /  / / /_/ /",
    r"/_/ |_|\__,_/____/\__/\____/_/  /_/_____/",
];

fn welcome(term: &mut Term) {
    let styled = |parts: &[(&str, Style)]| -> Vec<Cell> {
        parts.iter().flat_map(|(text, style)| cells_of(text, *style)).collect()
    };
    let (accent, muted, host) = (Style::fg(Color::Accent), Style::fg(Color::Muted), Style::fg(Color::Host));
    let key = Style::bold(Color::Accent);
    for line in BANNER {
        term.push_line(styled(&[(line, accent)]), false);
    }
    let version = format!("{:>41}", concat!("v", env!("CARGO_PKG_VERSION"), " ID"));
    term.push_line(styled(&[(&version, accent)]), false);
    term.push_line(styled(&[("Selamat datang di ", host), ("RustCMD.", Style::bold(Color::Host))]), false);
    let hint = [
        ("Ketik ", muted),
        ("help", key),
        (" untuk daftar perintah, atau tekan ", muted),
        ("Tab", key),
        (" untuk melengkapi nama file.", muted),
    ];
    term.push_line(styled(&hint), false);
    term.push_line(Vec::new(), true);
}

pub struct Session {
    pub id: u64,
    pub shared: Arc<Shared>,
    pub editor: Editor,
    /// Baris hasil tempel yang menunggu giliran.
    pub queue: Vec<String>,
    /// Pernah dipakai menjalankan perintah.
    pub used: bool,
    lines: Sender<String>,
    user: String,
}

impl Session {
    /// `greeting`: sapaan satu baris sebagai ganti banner.
    pub fn new(id: u64, cwd: &Path, store: Arc<Mutex<Store>>, wake: Wake, greeting: Option<&str>) -> Session {
        let mut term = Term::new(100, 30);
        match greeting {
            Some(text) => {
                term.push_line(cells_of(text, Style::fg(Color::Muted)), false);
                term.push_line(Vec::new(), true);
            }
            None => welcome(&mut term),
        }
        let shared = Arc::new(Shared {
            term: Mutex::new(term),
            state: Mutex::new(State {
                mode: Mode::Idle,
                cwd: cwd.to_path_buf(),
                branch: branch(cwd),
                echo_on: true,
                title: None,
                errorlevel: 0,
                running: String::new(),
                agent: None,
                job: None,
                answer: None,
                last_interrupt: None,
            }),
            closed: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            store,
            wake,
        });
        let (tx, rx) = channel();
        let (worker, start) = (shared.clone(), cwd.to_path_buf());
        std::thread::spawn(move || work(&worker, start, &rx));
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "pengguna".into()).to_lowercase();
        Session { id, shared, editor: Editor::default(), queue: Vec::new(), used: false, lines: tx, user }
    }

    /// Agent AI yang sedang bekerja di sesi ini, dan foldernya.
    pub fn agent(&self) -> Option<(&'static str, PathBuf)> {
        lock(&self.shared.state).agent.clone()
    }

    pub fn mode(&self) -> Mode {
        lock(&self.shared.state).mode.clone()
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.mode(), Mode::Idle)
    }

    /// Prompt berwarna: pengguna, folder aktif, lalu branch git.
    /// Tema CMD Klasik memakai bentuk singkat ala CMD.
    pub fn prompt(&self) -> Vec<Cell> {
        let classic = lock(&self.shared.store).classic_prompt();
        let s = lock(&self.shared.state);
        if !s.echo_on {
            return Vec::new();
        }
        let path = s.cwd.display().to_string();
        let mut out = Vec::new();
        if classic {
            out.extend(cells_of(&path, Style::fg(Color::Prompt)));
        } else {
            out.extend(cells_of(&self.user, Style::fg(Color::User)));
            out.extend(cells_of("@", Style::fg(Color::Muted)));
            out.extend(cells_of("rustcmd", Style::bold(Color::Host)));
            out.extend(cells_of(":", Style::fg(Color::Muted)));
            out.extend(cells_of(&path, Style::bold(Color::Prompt)));
        }
        if let Some(b) = &s.branch {
            out.extend(cells_of(&format!(" ({b})"), Style::fg(Color::Branch)));
        }
        out.extend(cells_of(if classic { ">" } else { "$ " }, Style::bold(Color::Prompt)));
        out
    }

    /// Enter ditekan.
    pub fn enter(&mut self) {
        match self.mode() {
            Mode::Idle => {
                let line = self.editor.take(true);
                self.submit(&line);
            }
            Mode::Asking => {
                let line = self.editor.take(false);
                lock(&self.shared.term).write(&format!("{line}\n"));
                if let Some(tx) = lock(&self.shared.state).answer.take() {
                    let _ = tx.send(Some(line));
                }
            }
            _ => {}
        }
    }

    pub fn submit(&mut self, line: &str) {
        let mut cells = self.prompt();
        cells.extend(cells_of(line, Style::default()));
        lock(&self.shared.term).commit(cells);
        if line.trim().is_empty() {
            return;
        }
        self.used = true;
        self.shared.cancel.store(false, SeqCst);
        {
            let mut s = lock(&self.shared.state);
            s.mode = Mode::Busy;
            s.running = line.trim().to_string();
        }
        let _ = self.lines.send(line.to_string());
    }

    /// Jalankan baris hasil tempel berikutnya jika sudah siap.
    pub fn pump(&mut self) {
        if !self.queue.is_empty() && self.is_idle() {
            let line = self.queue.remove(0);
            self.editor.set(&line);
            self.enter();
        }
    }

    /// Ctrl+C. Dua kali dalam waktu singkat menghentikan program dengan paksa.
    pub fn interrupt(&mut self) {
        self.queue.clear();
        match self.mode() {
            Mode::Idle => {
                let mut cells = self.prompt();
                cells.extend(cells_of(&format!("{}^C", self.editor.text()), Style::default()));
                lock(&self.shared.term).commit(cells);
                self.editor.clear();
            }
            Mode::Interactive(pty) => {
                let mut s = lock(&self.shared.state);
                let again = s.last_interrupt.is_some_and(|t| t.elapsed() < Duration::from_millis(1200));
                s.last_interrupt = Some(Instant::now());
                if again { pty.kill() } else { pty.send("\x03") }
            }
            Mode::Busy | Mode::Asking => {
                self.shared.cancel.store(true, SeqCst);
                self.editor.clear();
                lock(&self.shared.term).write("^C\n");
                self.stop();
            }
        }
    }

    fn stop(&self) {
        let mut s = lock(&self.shared.state);
        if let Some(tx) = s.answer.take() {
            let _ = tx.send(None);
        }
        if let Some(job) = &s.job {
            job.kill();
        }
        if let Mode::Interactive(pty) = &s.mode {
            pty.kill();
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let mut t = lock(&self.shared.term);
        if (t.grid.cols, t.grid.rows) == (cols, rows) {
            return;
        }
        t.resize(cols, rows);
        drop(t);
        if let Mode::Interactive(pty) = self.mode() {
            pty.resize(cols, rows);
        }
    }

    pub fn title(&self) -> String {
        let live = lock(&self.shared.term).grid.title.clone();
        let s = lock(&self.shared.state);
        if let Some(t) = &s.title {
            return t.clone();
        }
        if !matches!(s.mode, Mode::Idle) {
            // Judul dari konsol biasanya path panjang; perintahnya lebih jelas.
            return live.filter(|t| !t.contains('\\')).unwrap_or_else(|| s.running.clone());
        }
        s.cwd.file_name().map_or_else(|| s.cwd.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.cancel.store(true, SeqCst);
        self.stop();
    }
}

fn work(shared: &Arc<Shared>, cwd: PathBuf, lines: &Receiver<String>) {
    let mut shell = Shell::new(shared.clone(), cwd);
    while let Ok(line) = lines.recv() {
        let run = std::panic::AssertUnwindSafe(|| shell.run_line(&line));
        if std::panic::catch_unwind(run).is_err() {
            shared.print("\x1b[31mRustCMD mengalami masalah saat menjalankan perintah ini.\x1b[0m\n");
        }
        let git = branch(&shell.cwd);
        {
            let mut t = lock(&shared.term);
            t.fresh_line();
            // Baris kosong sebelum prompt berikutnya, kecuali layar baru dibersihkan.
            if t.grid.lines.len() > 1 {
                t.write("\n");
            }
            let mut s = lock(&shared.state);
            s.cwd = shell.cwd.clone();
            s.branch = git;
            s.echo_on = shell.echo_on;
            s.errorlevel = shell.errorlevel;
            s.running.clear();
            s.job = None;
            s.last_interrupt = None;
            s.mode = Mode::Idle;
        }
        if shell.exit.is_some() {
            shared.closed.store(true, SeqCst);
        }
        (shared.wake)();
    }
}

/// Branch git untuk folder ini, dibaca langsung dari `.git/HEAD`.
pub fn branch(dir: &Path) -> Option<String> {
    let git = dir.ancestors().map(|d| d.join(".git")).find(|p| p.exists())?;
    let real = if git.is_file() {
        // Worktree dan submodule: `.git` berisi alamat folder aslinya.
        let text = std::fs::read_to_string(&git).ok()?;
        git.parent()?.join(text.strip_prefix("gitdir:")?.trim())
    } else {
        git
    };
    let head = std::fs::read_to_string(real.join("HEAD")).ok()?;
    let head = head.trim();
    Some(match head.strip_prefix("ref: refs/heads/") {
        Some(name) => name.to_string(),
        None => head.get(..7)?.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_dari_folder_git() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        let head = tmp.path().join(".git").join("HEAD");
        std::fs::write(&head, "ref: refs/heads/fitur/baru\n").unwrap();
        assert_eq!(branch(&deep).as_deref(), Some("fitur/baru"));
        std::fs::write(&head, "0123456789abcdef\n").unwrap();
        assert_eq!(branch(&deep).as_deref(), Some("0123456"));
    }
}
