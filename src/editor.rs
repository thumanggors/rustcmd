//! Baris yang sedang diketik: penyuntingan, riwayat, dan pelengkap dengan Tab.

use std::fs;
use std::path::Path;

use crate::builtins;

#[derive(Default)]
pub struct Editor {
    text: Vec<char>,
    pub pos: usize,
    history: Vec<String>,
    /// Posisi di riwayat, dan teks yang sedang diketik sebelum menelusurinya.
    browsing: Option<(usize, String)>,
    completion: Option<Completion>,
}

struct Completion {
    before: Vec<char>,
    after: Vec<char>,
    choices: Vec<String>,
    index: usize,
}

impl Editor {
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn before_cursor(&self) -> String {
        self.text[..self.pos].iter().collect()
    }

    pub fn set(&mut self, text: &str) {
        self.text = text.chars().collect();
        self.pos = self.text.len();
        self.completion = None;
    }

    pub fn insert(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            self.text.insert(self.pos, c);
            self.pos += 1;
        }
        self.completion = None;
    }

    pub fn clear(&mut self) {
        self.set("");
        self.browsing = None;
    }

    /// Ambil isinya. `remember` memasukkannya ke riwayat.
    pub fn take(&mut self, remember: bool) -> String {
        let line = self.text();
        self.clear();
        if remember && !line.trim().is_empty() && self.history.last() != Some(&line) {
            self.history.push(line.clone());
        }
        line
    }

    fn word_left(&self) -> usize {
        let mut p = self.pos;
        while p > 0 && self.text[p - 1] == ' ' {
            p -= 1;
        }
        while p > 0 && self.text[p - 1] != ' ' {
            p -= 1;
        }
        p
    }

    fn word_right(&self) -> usize {
        let mut p = self.pos;
        while p < self.text.len() && self.text[p] != ' ' {
            p += 1;
        }
        while p < self.text.len() && self.text[p] == ' ' {
            p += 1;
        }
        p
    }

    pub fn left(&mut self, word: bool) {
        self.pos = if word { self.word_left() } else { self.pos.saturating_sub(1) };
        self.completion = None;
    }

    pub fn right(&mut self, word: bool) {
        self.pos = if word { self.word_right() } else { (self.pos + 1).min(self.text.len()) };
        self.completion = None;
    }

    pub fn home(&mut self) {
        self.pos = 0;
        self.completion = None;
    }

    pub fn end(&mut self) {
        self.pos = self.text.len();
        self.completion = None;
    }

    pub fn backspace(&mut self, word: bool) {
        let from = if word { self.word_left() } else { self.pos.saturating_sub(1) };
        self.text.drain(from..self.pos);
        self.pos = from;
        self.completion = None;
    }

    pub fn delete(&mut self, word: bool) {
        let to = if word { self.word_right() } else { (self.pos + 1).min(self.text.len()) };
        self.text.drain(self.pos..to);
        self.completion = None;
    }

    pub fn older(&mut self) {
        let at = self.browsing.as_ref().map_or(self.history.len(), |(i, _)| *i);
        if at == 0 {
            return;
        }
        let draft = self.browsing.take().map_or_else(|| self.text(), |(_, d)| d);
        self.set(&self.history[at - 1].clone());
        self.browsing = Some((at - 1, draft));
    }

    pub fn newer(&mut self) {
        let Some((at, draft)) = self.browsing.take() else { return };
        if at + 1 < self.history.len() {
            self.set(&self.history[at + 1].clone());
            self.browsing = Some((at + 1, draft));
        } else {
            self.set(&draft);
        }
    }

    /// Tab: lengkapi, lalu tekan lagi untuk pilihan berikutnya.
    pub fn complete(&mut self, cwd: &Path, themes: &[String], back: bool) {
        if self.completion.is_none() {
            let before = self.before_cursor();
            let (start, choices) = candidates(&before, cwd, themes);
            if choices.is_empty() {
                return;
            }
            let index = if back { choices.len() - 1 } else { 0 };
            self.completion = Some(Completion {
                before: before.chars().take(start).collect(),
                after: self.text[self.pos..].to_vec(),
                choices,
                index,
            });
        } else if let Some(c) = &mut self.completion {
            let n = c.choices.len();
            c.index = (c.index + if back { n - 1 } else { 1 }) % n;
        }
        if let Some(c) = &self.completion {
            self.text = c.before.clone();
            self.text.extend(c.choices[c.index].chars());
            self.pos = self.text.len();
            self.text.extend(&c.after);
        }
    }
}

/// Pilihan untuk kata terakhir, dan posisi huruf awal kata itu.
fn candidates(before: &str, cwd: &Path, themes: &[String]) -> (usize, Vec<String>) {
    let chars: Vec<char> = before.chars().collect();
    let (mut start, mut quoted) = (0, false);
    let mut command_at = 0;
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '"' => quoted = !quoted,
            '|' | '&' if !quoted => (start, command_at) = (i + 1, i + 1),
            ' ' | '<' | '>' if !quoted => start = i + 1,
            _ => {}
        }
    }
    let typed: String = chars[start..].iter().collect::<String>().replace('"', "");
    let head: String = chars[command_at..start].iter().collect();
    let command = head.split_whitespace().next().unwrap_or_default().to_lowercase();
    let lower = typed.to_lowercase();

    if matches!(command.as_str(), "theme" | "tema") {
        let hits = themes.iter().filter(|t| t.to_lowercase().starts_with(&lower)).cloned();
        return (start, hits.collect());
    }

    let mut out = Vec::new();
    if command.is_empty() && !typed.is_empty() {
        out.extend(builtins::names().filter(|n| n.starts_with(&lower)).map(String::from));
    }
    let cut = typed.rfind(['\\', '/', ':']).map_or(0, |i| i + 1);
    let (dir, prefix) = typed.split_at(cut);
    let prefix = prefix.to_lowercase();
    let folder = cwd.join(expand_env(dir).replace('/', "\\"));
    let only_dirs = matches!(command.as_str(), "cd" | "chdir" | "rd" | "rmdir" | "md" | "mkdir");
    let mut names: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            use std::os::windows::fs::MetadataExt;
            let hidden = e.metadata().is_ok_and(|m| m.file_attributes() & 6 != 0);
            (!hidden || !prefix.is_empty()) && (!only_dirs || e.path().is_dir())
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().starts_with(&prefix))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    out.extend(names.into_iter().map(|n| {
        let full = format!("{dir}{n}");
        if full.contains([' ', '&', '(', ')', '^', '|', ';', ',', '=', '%']) { format!("\"{full}\"") } else { full }
    }));
    (start, out)
}

fn expand_env(s: &str) -> String {
    let text = crate::parser::text_of(s);
    crate::parser::plain(&crate::parser::expand(&text, &|n| std::env::var(n).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Editor {
        let mut e = Editor::default();
        e.insert(text);
        e
    }

    #[test]
    fn sunting_baris() {
        let mut e = typed("echo satu dua");
        e.backspace(true);
        assert_eq!(e.text(), "echo satu ");
        e.home();
        e.delete(false);
        e.right(true);
        e.insert("X");
        assert_eq!(e.text(), "cho Xsatu ");
        e.left(false);
        e.backspace(false);
        assert_eq!(e.text(), "choXsatu ");
        e.end();
        assert_eq!(e.pos, 9);
    }

    #[test]
    fn riwayat_naik_turun() {
        let mut e = Editor::default();
        for line in ["a", "b", "b", "  "] {
            e.insert(line);
            e.take(true);
        }
        e.insert("draf");
        e.older();
        assert_eq!(e.text(), "b");
        e.older();
        e.older();
        assert_eq!(e.text(), "a");
        e.newer();
        assert_eq!(e.text(), "b");
        e.newer();
        assert_eq!(e.text(), "draf");
    }

    #[test]
    fn tab_melengkapi_dan_berputar() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("data satu.txt"), "").unwrap();
        fs::write(tmp.path().join("data.txt"), "").unwrap();
        fs::create_dir(tmp.path().join("Dataku")).unwrap();
        fs::write(tmp.path().join("Dataku").join("isi.md"), "").unwrap();

        let mut e = typed("type dat");
        e.complete(tmp.path(), &[], false);
        assert_eq!(e.text(), "type \"data satu.txt\"");
        e.complete(tmp.path(), &[], false);
        assert_eq!(e.text(), "type data.txt");
        e.complete(tmp.path(), &[], true);
        assert_eq!(e.text(), "type \"data satu.txt\"");

        let mut e = typed("cd dat");
        e.complete(tmp.path(), &[], false);
        assert_eq!(e.text(), "cd Dataku");
        e.insert("\\");
        let mut e = typed("dir&type \"Dataku\\i");
        e.complete(tmp.path(), &[], false);
        assert_eq!(e.text(), "dir&type Dataku\\isi.md");
    }

    #[test]
    fn tab_untuk_perintah_dan_tema() {
        let tmp = tempfile::tempdir().unwrap();
        let mut e = typed("ec");
        e.complete(tmp.path(), &[], false);
        assert_eq!(e.text(), "echo");
        let mut e = typed("theme cy");
        e.complete(tmp.path(), &["Cyberpunk".into()], false);
        assert_eq!(e.text(), "theme Cyberpunk");
    }
}
