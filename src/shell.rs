//! Keadaan satu sesi (folder aktif, variabel) dan cara menjalankan satu baris.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, PipeReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use crate::builtins;
use crate::parser::{self, Ch, Node, RedirKind, Simple, Text};
use crate::program::{self, Launch, Running};
use crate::win::{self, Job, explain};

/// Yang disediakan jendela (atau tes) untuk sebuah sesi.
pub trait Host: Send + Sync {
    /// Tampilkan teks. Boleh berisi kode warna ANSI.
    fn print(&self, text: &str);
    /// Minta satu baris dari pengguna. `None` berarti dibatalkan.
    fn read_line(&self) -> Option<String>;
    fn clear(&self);
    fn set_title(&self, title: &str);
    /// Tanpa nama: daftar tema. Dengan nama: ganti tema.
    fn theme(&self, name: Option<&str>) -> Result<String, String>;
    fn cancelled(&self) -> bool;
    /// Proses yang harus dihentikan saat Ctrl+C.
    fn set_job(&self, job: Option<Arc<Job>>);
    /// Jalankan di konsol interaktif. `None` jika tidak tersedia.
    fn run_interactive(&self, _launch: &Launch, _shell: &Shell) -> Option<Result<i32, String>> {
        None
    }
}

pub enum In {
    Screen,
    File(File),
    Pipe(PipeReader),
}

impl In {
    pub fn stdio(self) -> Stdio {
        match self {
            In::Screen => Stdio::null(),
            In::File(f) => f.into(),
            In::Pipe(p) => p.into(),
        }
    }

    /// Baca satu baris, byte demi byte, supaya sisanya tidak ikut terambil.
    fn line(&mut self) -> Option<String> {
        let r: &mut dyn Read = match self {
            In::Screen => return None,
            In::File(f) => f,
            In::Pipe(p) => p,
        };
        let mut buf = Vec::new();
        let mut b = [0u8];
        while r.read(&mut b).ok()? == 1 {
            if b[0] == b'\n' {
                return Some(crate::decode::decode_file(&buf));
            }
            buf.push(b[0]);
        }
        (!buf.is_empty()).then(|| crate::decode::decode_file(&buf))
    }
}

pub enum Out {
    Screen(Arc<dyn Host>),
    File(File),
    Pipe(PipeWriter),
}

impl Out {
    pub fn try_clone(&self) -> io::Result<Out> {
        Ok(match self {
            Out::Screen(h) => Out::Screen(h.clone()),
            Out::File(f) => Out::File(f.try_clone()?),
            Out::Pipe(p) => Out::Pipe(p.try_clone()?),
        })
    }

    pub fn is_screen(&self) -> bool {
        matches!(self, Out::Screen(_))
    }
}

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Out::Screen(h) => {
                if h.cancelled() {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                h.print(&String::from_utf8_lossy(buf));
                Ok(buf.len())
            }
            Out::File(f) => f.write(buf),
            Out::Pipe(p) => p.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct Streams {
    pub input: In,
    pub out: Out,
    pub err: Out,
}

/// Masukan dan keluaran untuk satu perintah bawaan.
pub struct Io {
    pub host: Arc<dyn Host>,
    pub input: In,
    pub out: BufWriter<Out>,
    pub err: Out,
    pub screen: bool,
}

impl Io {
    /// Ajukan pertanyaan; jawabannya dari pengguna atau dari pipe.
    pub fn ask(&mut self, question: &str) -> Option<String> {
        let _ = self.out.flush();
        self.host.print(question);
        if let In::Screen = self.input {
            return self.host.read_line();
        }
        let answer = self.input.line();
        self.host.print(&format!("{}\n", answer.as_deref().unwrap_or_default().trim()));
        answer
    }

    /// Pertanyaan ya/tidak. Tanpa jawaban yang jelas berarti tidak.
    pub fn confirm(&mut self, question: &str) -> bool {
        loop {
            let Some(a) = self.ask(&format!("{question} (Y/T)? ")) else {
                return false;
            };
            match a.trim().to_lowercase().as_str() {
                "y" | "ya" | "yes" => return true,
                "t" | "tidak" | "n" | "no" => return false,
                _ => {}
            }
        }
    }

    pub fn complain(&mut self, message: &str) {
        let _ = self.out.flush();
        write_error(&mut self.err, message);
    }
}

fn write_error(err: &mut Out, message: &str) {
    let _ = if err.is_screen() {
        write!(err, "\x1b[31m{message}\x1b[0m\n")
    } else {
        writeln!(err, "{message}")
    };
}

#[derive(Clone)]
pub struct Shell {
    pub host: Arc<dyn Host>,
    pub cwd: PathBuf,
    env: BTreeMap<String, (String, String)>,
    drives: BTreeMap<char, PathBuf>,
    pub errorlevel: i32,
    pub echo_on: bool,
    pub exit: Option<i32>,
}

enum Task {
    Nothing,
    Builtin(&'static str, Text),
    Drive(char),
    Program(Launch),
    Missing(String),
}

impl Shell {
    pub fn new(host: Arc<dyn Host>, cwd: PathBuf) -> Shell {
        let mut shell = Shell {
            host,
            cwd: win::true_case(&cwd),
            env: BTreeMap::new(),
            drives: BTreeMap::new(),
            errorlevel: 0,
            echo_on: true,
            exit: None,
        };
        for (k, v) in std::env::vars_os() {
            let k = k.to_string_lossy();
            if !k.is_empty() && !k.starts_with('=') {
                shell.set_var(&k, &v.to_string_lossy());
            }
        }
        shell
    }

    // ---- variabel ----

    pub fn var(&self, name: &str) -> Option<String> {
        self.env.get(&name.to_uppercase()).map(|(_, v)| v.clone())
    }

    /// Variabel biasa, ditambah yang dihitung saat dibaca.
    pub fn lookup(&self, name: &str) -> Option<String> {
        self.var(name).or_else(|| {
            Some(match name.to_uppercase().as_str() {
                "CD" => self.cwd.display().to_string(),
                "DATE" => builtins::format_date(&win::now()),
                "TIME" => builtins::format_time(&win::now()),
                "ERRORLEVEL" => self.errorlevel.to_string(),
                "RANDOM" => {
                    use std::hash::{BuildHasher, RandomState};
                    (RandomState::new().hash_one(0) % 32768).to_string()
                }
                _ => return None,
            })
        })
    }

    pub fn set_var(&mut self, name: &str, value: &str) {
        let key = name.to_uppercase();
        if value.is_empty() {
            self.env.remove(&key);
        } else {
            let shown = self.env.get(&key).map_or(name, |(n, _)| n).to_string();
            self.env.insert(key, (shown, value.to_string()));
        }
    }

    pub fn vars(&self) -> impl Iterator<Item = (&str, &str)> {
        self.env.values().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    // ---- path ----

    /// Path lengkap dari yang diketik pengguna, relatif ke folder aktif sesi ini.
    pub fn resolve(&self, typed: &str) -> PathBuf {
        let typed = typed.replace('/', "\\");
        let last = typed.rsplit('\\').next().unwrap_or_default();
        if last.eq_ignore_ascii_case("nul") || last.eq_ignore_ascii_case("nul:") {
            return PathBuf::from(r"\\.\NUL");
        }
        let b = typed.as_bytes();
        let joined = if b.len() >= 2 && b[1] == b':' && b.get(2) != Some(&b'\\') {
            // `D:` atau `D:folder`: relatif ke folder terakhir di drive itu.
            self.drive_dir(b[0].to_ascii_uppercase() as char).join(&typed[2..])
        } else {
            self.cwd.join(&typed)
        };
        let full = std::path::absolute(&joined).unwrap_or(joined);
        // Buang `\` di akhir, kecuali untuk akar drive.
        full.components().collect()
    }

    fn drive_dir(&self, letter: char) -> PathBuf {
        if self.cwd.to_string_lossy().to_uppercase().starts_with(&format!("{letter}:")) {
            return self.cwd.clone();
        }
        let root = PathBuf::from(format!("{letter}:\\"));
        self.drives.get(&letter).filter(|p| p.is_dir()).cloned().unwrap_or(root)
    }

    pub fn change_dir(&mut self, dir: &Path) -> Result<(), String> {
        match std::fs::metadata(dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(format!("{}: ini file, bukan folder.", dir.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(format!("Folder tidak ditemukan: {}", dir.display()));
            }
            Err(e) => return Err(format!("{}: {}.", dir.display(), explain(&e))),
        }
        std::fs::read_dir(dir).map_err(|e| format!("{}: {}.", dir.display(), explain(&e)))?;
        let old = self.cwd.to_string_lossy().chars().next().unwrap_or('C').to_ascii_uppercase();
        self.drives.insert(old, self.cwd.clone());
        self.cwd = win::true_case(dir);
        Ok(())
    }

    // ---- menjalankan ----

    /// Jalankan satu baris perintah dan kembalikan kode hasilnya.
    pub fn run_line(&mut self, line: &str) -> i32 {
        let line = line.trim().trim_start_matches('@');
        if line.starts_with("::") {
            return 0;
        }
        match parser::parse(line) {
            Ok(None) => 0,
            Ok(Some(node)) => self.exec(&node),
            Err(message) => {
                write_error(&mut Out::Screen(self.host.clone()), &message);
                self.errorlevel = 1;
                1
            }
        }
    }

    fn stopped(&self) -> bool {
        self.exit.is_some() || self.host.cancelled()
    }

    fn exec(&mut self, node: &Node) -> i32 {
        match node {
            Node::Pipe(stages) => self.pipeline(stages),
            Node::Seq(a, b) => {
                let code = self.exec(a);
                if self.stopped() { code } else { self.exec(b) }
            }
            Node::And(a, b) => {
                let code = self.exec(a);
                if code != 0 || self.stopped() { code } else { self.exec(b) }
            }
            Node::Or(a, b) => {
                let code = self.exec(a);
                if code == 0 || self.stopped() { code } else { self.exec(b) }
            }
        }
    }

    fn screen(&self) -> Streams {
        Streams {
            input: In::Screen,
            out: Out::Screen(self.host.clone()),
            err: Out::Screen(self.host.clone()),
        }
    }

    fn expand(&self, text: &[Ch]) -> Text {
        parser::expand(text, &|n| self.lookup(n))
    }

    fn redirect(&self, simple: &Simple, s: &mut Streams) -> Result<(), String> {
        for r in &simple.redirects {
            if let RedirKind::Dup(n) = r.kind {
                let from = if n == 1 { &s.out } else { &s.err };
                let copy = from.try_clone().map_err(|e| explain(&e))?;
                if r.fd == 2 { s.err = copy } else { s.out = copy }
                continue;
            }
            let target = parser::plain(&self.expand(&r.target)).replace('"', "");
            let path = self.resolve(&target);
            let opened = match r.kind {
                RedirKind::Read => File::open(&path),
                RedirKind::Append => OpenOptions::new().append(true).create(true).open(&path),
                _ => File::create(&path),
            };
            let file = opened.map_err(|e| format!("{target}: {}.", explain(&e)))?;
            match (&r.kind, r.fd) {
                (RedirKind::Read, _) => s.input = In::File(file),
                (_, 2) => s.err = Out::File(file),
                _ => s.out = Out::File(file),
            }
        }
        Ok(())
    }

    fn task(&self, simple: &Simple) -> Task {
        let text = self.expand(&simple.text);
        let (word, rest) = parser::split_command(&text);
        if word.text.is_empty() {
            return Task::Nothing;
        }
        if !word.quoted {
            if let Some((name, glued)) = builtins::find(&word.text) {
                let mut args = parser::text_of(glued);
                args.extend(rest);
                return Task::Builtin(name, args);
            }
            let b = word.text.as_bytes();
            if b.len() == 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
                return Task::Drive(b[0].to_ascii_uppercase() as char);
            }
        }
        match program::find(self, &word.text) {
            Some(path) => Task::Program(Launch::new(path, parser::plain(&rest))),
            None => Task::Missing(word.text),
        }
    }

    fn missing(&self, name: &str) -> String {
        if self.resolve(name).is_dir() {
            return format!("'{name}' adalah folder. Untuk membukanya, ketik: cd \"{name}\"");
        }
        format!(
            "'{name}' tidak dikenali sebagai perintah bawaan atau program.\n\
             Ketik help untuk melihat daftar perintah."
        )
    }

    fn pipeline(&mut self, stages: &[Simple]) -> i32 {
        if let [only] = stages {
            let mut s = self.screen();
            return self.single(only, &mut s).unwrap_or_else(|message| {
                write_error(&mut Out::Screen(self.host.clone()), &message);
                self.errorlevel = 1;
                1
            });
        }
        let code = match self.many(stages) {
            Ok(code) => code,
            Err(message) => {
                write_error(&mut Out::Screen(self.host.clone()), &message);
                1
            }
        };
        self.host.set_job(None);
        self.errorlevel = code;
        code
    }

    fn single(&mut self, simple: &Simple, s: &mut Streams) -> Result<i32, String> {
        self.redirect(simple, s)?;
        let plain = simple.redirects.is_empty();
        let task = self.task(simple);
        let streams = std::mem::replace(s, self.screen());
        match task {
            Task::Nothing => Ok(0),
            Task::Builtin(name, args) => {
                let code = self.builtin(name, &args, streams);
                if code != 0 || !builtins::keeps_errorlevel(name) {
                    self.errorlevel = code;
                }
                Ok(code)
            }
            Task::Drive(letter) => {
                self.change_dir(&self.drive_dir(letter))?;
                Ok(0)
            }
            Task::Missing(name) => {
                let mut err = streams.err;
                write_error(&mut err, &self.missing(&name));
                self.errorlevel = 9009;
                Ok(9009)
            }
            Task::Program(launch) => {
                let code = self.program(&launch, streams, plain)?;
                self.errorlevel = code;
                Ok(code)
            }
        }
    }

    fn program(&mut self, launch: &Launch, streams: Streams, plain: bool) -> Result<i32, String> {
        if launch.is_detached() && plain {
            return launch.open(self).map(|()| 0);
        }
        if plain && let Some(result) = self.host.run_interactive(launch, self) {
            return result;
        }
        let job = Arc::new(Job::new().map_err(|e| explain(&e))?);
        self.host.set_job(Some(job.clone()));
        let code = launch.spawn(self, streams, &job).map(Running::wait);
        self.host.set_job(None);
        code
    }

    fn many(&mut self, stages: &[Simple]) -> Result<i32, String> {
        enum Part {
            Thread(std::thread::JoinHandle<i32>),
            Process(Running),
            Failed(i32),
        }
        let job = Arc::new(Job::new().map_err(|e| explain(&e))?);
        self.host.set_job(Some(job.clone()));
        let mut parts = Vec::new();
        let mut input = In::Screen;
        for (i, simple) in stages.iter().enumerate() {
            let mut s = self.screen();
            s.input = std::mem::replace(&mut input, In::Screen);
            if i + 1 < stages.len() {
                let (r, w) = io::pipe().map_err(|e| explain(&e))?;
                s.out = Out::Pipe(w);
                input = In::Pipe(r);
            }
            if let Err(message) = self.redirect(simple, &mut s) {
                write_error(&mut s.err, &message);
                parts.push(Part::Failed(1));
                continue;
            }
            parts.push(match self.task(simple) {
                Task::Nothing | Task::Drive(_) => Part::Failed(0),
                Task::Missing(name) => {
                    write_error(&mut s.err, &self.missing(&name));
                    Part::Failed(9009)
                }
                Task::Builtin(name, args) => {
                    // Seperti CMD: perintah di dalam pipe tidak mengubah sesi ini.
                    let mut sub = self.clone();
                    Part::Thread(std::thread::spawn(move || sub.builtin(name, &args, s)))
                }
                Task::Program(launch) => {
                    let mut err = s.err.try_clone().map_err(|e| explain(&e))?;
                    match launch.spawn(self, s, &job) {
                        Ok(r) => Part::Process(r),
                        Err(message) => {
                            write_error(&mut err, &message);
                            Part::Failed(1)
                        }
                    }
                }
            });
        }
        let mut code = 0;
        for part in parts {
            code = match part {
                Part::Thread(t) => t.join().unwrap_or(1),
                Part::Process(r) => r.wait(),
                Part::Failed(c) => c,
            };
        }
        Ok(code)
    }

    fn builtin(&mut self, name: &'static str, args: &[Ch], s: Streams) -> i32 {
        let mut io = Io {
            host: self.host.clone(),
            input: s.input,
            screen: s.out.is_screen(),
            out: BufWriter::new(s.out),
            err: s.err,
        };
        let code = match builtins::run(name, self, args, &mut io) {
            Ok(code) => code,
            Err(builtins::Stop::Quiet) => 1,
            Err(builtins::Stop::Message(m)) => {
                io.complain(&m);
                1
            }
        };
        let _ = io.out.flush();
        code
    }
}
