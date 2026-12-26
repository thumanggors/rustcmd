//! Pembaca baris perintah: tanda kutip, `^`, pipe, redirect, `&`, `&&`, `||`,
//! dan variabel `%NAMA%`.
//!
//! Struktur perintah dibaca dulu, variabel baru diisi saat perintahnya
//! dijalankan. Jadi isi variabel tidak pernah bisa menyisipkan `|` atau `&`.

/// Satu huruf dari baris perintah. `esc` berarti huruf itu didahului `^`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ch {
    pub c: char,
    pub esc: bool,
}

pub type Text = Vec<Ch>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RedirKind {
    Read,
    Write,
    Append,
    /// `2>&1`: samakan dengan aliran lain.
    Dup(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redirect {
    pub fd: u8,
    pub kind: RedirKind,
    pub target: Text,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Simple {
    pub text: Text,
    pub redirects: Vec<Redirect>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Pipe(Vec<Simple>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Seq(Box<Node>, Box<Node>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Cmd(Simple),
    Pipe,
    And,
    Or,
    Seq,
}

impl Tok {
    fn symbol(&self) -> &'static str {
        match self {
            Tok::Cmd(_) => "",
            Tok::Pipe => "|",
            Tok::And => "&&",
            Tok::Or => "||",
            Tok::Seq => "&",
        }
    }
}

pub fn text_of(s: &str) -> Text {
    s.chars().map(|c| Ch { c, esc: false }).collect()
}

pub fn plain(text: &[Ch]) -> String {
    text.iter().map(|ch| ch.c).collect()
}

fn tokenize(line: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = line.chars().collect();
    let mut toks = Vec::new();
    let mut cur = Simple::default();
    let mut quoted = false;
    let mut i = 0;

    fn flush(cur: &mut Simple, toks: &mut Vec<Tok>) {
        let blank = cur.text.iter().all(|ch| ch.c.is_whitespace());
        if !blank || !cur.redirects.is_empty() {
            toks.push(Tok::Cmd(std::mem::take(cur)));
        } else {
            cur.text.clear();
        }
    }

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if quoted {
            if c == '"' {
                quoted = false;
            }
            cur.text.push(Ch { c, esc: false });
            i += 1;
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                cur.text.push(Ch { c, esc: false });
                i += 1;
            }
            '^' => {
                if let Some(n) = next {
                    cur.text.push(Ch { c: n, esc: true });
                }
                i += 2;
            }
            '|' | '&' => {
                flush(&mut cur, &mut toks);
                let double = next == Some(c);
                toks.push(match (c, double) {
                    ('|', false) => Tok::Pipe,
                    ('|', true) => Tok::Or,
                    (_, false) => Tok::Seq,
                    (_, true) => Tok::And,
                });
                i += if double { 2 } else { 1 };
            }
            '<' | '>' => {
                // Angka tepat sebelum tanda, misalnya `2>`, memilih alirannya.
                let mut fd = if c == '<' { 0 } else { 1 };
                let n = cur.text.len();
                if n > 0 {
                    let last = cur.text[n - 1];
                    let alone = n == 1 || cur.text[n - 2].c.is_whitespace();
                    if !last.esc && last.c.is_ascii_digit() && alone {
                        fd = last.c as u8 - b'0';
                        cur.text.pop();
                    }
                }
                if fd > 2 {
                    return Err(format!("Redirect {fd}{c} tidak didukung. Pakai 0, 1, atau 2."));
                }
                i += 1;
                let mut symbol = c.to_string();
                let mut append = false;
                if c == '>' && chars.get(i) == Some(&'>') {
                    append = true;
                    symbol.push('>');
                    i += 1;
                }
                if c == '>' && chars.get(i) == Some(&'&') {
                    match chars.get(i + 1) {
                        Some(d @ ('1' | '2')) => {
                            cur.redirects.push(Redirect {
                                fd,
                                kind: RedirKind::Dup(*d as u8 - b'0'),
                                target: Vec::new(),
                            });
                            i += 2;
                            continue;
                        }
                        _ => return Err("Setelah >& harus ada angka 1 atau 2.".into()),
                    }
                }
                while chars.get(i).is_some_and(|c| c.is_whitespace()) {
                    i += 1;
                }
                let mut target = Vec::new();
                let mut in_q = false;
                while let Some(&t) = chars.get(i) {
                    if t == '"' {
                        in_q = !in_q;
                    } else if !in_q && t == '^' {
                        if let Some(&n) = chars.get(i + 1) {
                            target.push(Ch { c: n, esc: true });
                        }
                        i += 2;
                        continue;
                    } else if !in_q && (t.is_whitespace() || "|&<>".contains(t)) {
                        break;
                    }
                    target.push(Ch { c: t, esc: false });
                    i += 1;
                }
                if target.iter().all(|ch| ch.c == '"') {
                    return Err(format!("Sintaks salah: nama file setelah {symbol} belum ditulis."));
                }
                let kind = match (c, append) {
                    ('<', _) => RedirKind::Read,
                    (_, true) => RedirKind::Append,
                    _ => RedirKind::Write,
                };
                cur.redirects.push(Redirect { fd, kind, target });
            }
            _ => {
                cur.text.push(Ch { c, esc: false });
                i += 1;
            }
        }
    }
    flush(&mut cur, &mut toks);
    Ok(toks)
}

/// Urutan kekuatan sama dengan CMD: `|`, lalu `&&`, lalu `||`, lalu `&`.
pub fn parse(line: &str) -> Result<Option<Node>, String> {
    let toks = tokenize(line)?;
    if toks.is_empty() {
        return Ok(None);
    }
    let mut p = Parser { toks, pos: 0 };
    let node = p.seq()?;
    match p.toks.get(p.pos) {
        None => Ok(Some(node)),
        Some(t) => Err(misplaced(t.symbol())),
    }
}

fn misplaced(symbol: &str) -> String {
    format!("Sintaks salah: tanda {symbol} tidak pada tempatnya.")
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn eat(&mut self, t: &Tok) -> bool {
        let hit = self.toks.get(self.pos) == Some(t);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn seq(&mut self) -> Result<Node, String> {
        let mut left = self.or()?;
        while self.eat(&Tok::Seq) {
            if self.pos == self.toks.len() {
                break; // `perintah &` boleh
            }
            left = Node::Seq(Box::new(left), Box::new(self.or()?));
        }
        Ok(left)
    }

    fn or(&mut self) -> Result<Node, String> {
        let left = self.and()?;
        if self.eat(&Tok::Or) {
            return Ok(Node::Or(Box::new(left), Box::new(self.or()?)));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Node, String> {
        let left = self.pipe()?;
        if self.eat(&Tok::And) {
            return Ok(Node::And(Box::new(left), Box::new(self.and()?)));
        }
        Ok(left)
    }

    fn pipe(&mut self) -> Result<Node, String> {
        let mut stages = vec![self.command()?];
        while self.eat(&Tok::Pipe) {
            stages.push(self.command()?);
        }
        Ok(Node::Pipe(stages))
    }

    fn command(&mut self) -> Result<Simple, String> {
        match self.toks.get(self.pos) {
            Some(Tok::Cmd(s)) => {
                let s = s.clone();
                self.pos += 1;
                Ok(s)
            }
            Some(t) => Err(misplaced(t.symbol())),
            None => {
                let last = self.toks.last().map(Tok::symbol).unwrap_or("");
                Err(format!("Sintaks salah: perintah setelah {last} belum ditulis."))
            }
        }
    }
}

/// Isi `%NAMA%`, `%NAMA:~awal,panjang%`, dan `%NAMA:lama=baru%`.
/// Variabel yang tidak ada dibiarkan apa adanya, sama seperti CMD.
pub fn expand(text: &[Ch], lookup: &dyn Fn(&str) -> Option<String>) -> Text {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let ch = text[i];
        if ch.c == '%'
            && !ch.esc
            && let Some(len) = text[i + 1..].iter().position(|x| x.c == '%' && !x.esc)
            && len > 0
        {
            let body = plain(&text[i + 1..i + 1 + len]);
            if let Some(value) = expand_one(&body, lookup) {
                out.extend(text_of(&value));
                i += len + 2;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn expand_one(body: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let Some((name, modifier)) = body.split_once(':') else {
        return lookup(body);
    };
    let value = lookup(name)?;
    if let Some(range) = modifier.strip_prefix('~') {
        let (start, len) = match range.split_once(',') {
            Some((a, b)) => (a.trim().parse::<i64>().ok()?, Some(b.trim().parse::<i64>().ok()?)),
            None => (range.trim().parse::<i64>().ok()?, None),
        };
        let chars: Vec<char> = value.chars().collect();
        let n = chars.len() as i64;
        let from = if start < 0 { (n + start).max(0) } else { start.min(n) };
        let to = match len {
            None => n,
            Some(l) if l < 0 => (n + l).max(from),
            Some(l) => (from + l).min(n),
        };
        return Some(chars[from as usize..to as usize].iter().collect());
    }
    let (old, new) = modifier.split_once('=')?;
    if old.is_empty() {
        return None;
    }
    Some(replace_ignore_case(&value, old, new))
}

fn replace_ignore_case(value: &str, old: &str, new: &str) -> String {
    let v: Vec<char> = value.chars().collect();
    let o: Vec<char> = old.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::new();
    let mut i = 0;
    while i < v.len() {
        if i + o.len() <= v.len() && (0..o.len()).all(|k| same(v[i + k], o[k])) {
            out.push_str(new);
            i += o.len();
        } else {
            out.push(v[i]);
            i += 1;
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub quoted: bool,
}

/// Pecah menurut spasi; bagian di dalam tanda kutip tetap satu kata.
pub fn split_words(text: &[Ch]) -> Vec<Word> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut in_q = false;
    let mut started = false;
    for ch in text {
        if ch.c == '"' && !ch.esc {
            in_q = !in_q;
            quoted = true;
            started = true;
        } else if ch.c.is_whitespace() && !in_q {
            if started {
                words.push(Word { text: std::mem::take(&mut cur), quoted });
                started = false;
                quoted = false;
            }
        } else {
            cur.push(ch.c);
            started = true;
        }
    }
    if started {
        words.push(Word { text: cur, quoted });
    }
    words
}

/// Pisahkan nama perintah dari sisanya. Sisanya tetap utuh, termasuk tanda kutip.
pub fn split_command(text: &[Ch]) -> (Word, Text) {
    let start = text.iter().position(|ch| !ch.c.is_whitespace()).unwrap_or(text.len());
    let mut in_q = false;
    let mut quoted = false;
    let mut name = String::new();
    let mut end = text.len();
    for (i, ch) in text.iter().enumerate().skip(start) {
        if ch.c == '"' && !ch.esc {
            in_q = !in_q;
            quoted = true;
        } else if ch.c.is_whitespace() && !in_q {
            end = i;
            break;
        } else {
            name.push(ch.c);
        }
    }
    (Word { text: name, quoted }, text[end..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmds(line: &str) -> Vec<String> {
        fn walk(n: &Node, out: &mut Vec<String>) {
            match n {
                Node::Pipe(s) => out.push(
                    s.iter().map(|s| plain(&s.text).trim().to_string()).collect::<Vec<_>>().join(" | "),
                ),
                Node::And(a, b) => wrap("&&", a, b, out),
                Node::Or(a, b) => wrap("||", a, b, out),
                Node::Seq(a, b) => wrap("&", a, b, out),
            }
        }
        fn wrap(op: &str, a: &Node, b: &Node, out: &mut Vec<String>) {
            out.push("(".into());
            walk(a, out);
            out.push(op.into());
            walk(b, out);
            out.push(")".into());
        }
        let mut out = Vec::new();
        walk(&parse(line).unwrap().unwrap(), &mut out);
        out
    }

    fn one(line: &str) -> Simple {
        match parse(line).unwrap().unwrap() {
            Node::Pipe(mut s) if s.len() == 1 => s.remove(0),
            other => panic!("bukan perintah tunggal: {other:?}"),
        }
    }

    fn env(name: &str) -> Option<String> {
        match name.to_uppercase().as_str() {
            "NAMA" => Some("Budi Santoso".into()),
            "JAHAT" => Some("x & del *".into()),
            "PROGRAMFILES(X86)" => Some("C:\\Program Files (x86)".into()),
            _ => None,
        }
    }

    fn exp(s: &str) -> String {
        plain(&expand(&text_of(s), &env))
    }

    #[test]
    fn baris_kosong() {
        assert_eq!(parse("").unwrap(), None);
        assert_eq!(parse("   ").unwrap(), None);
    }

    #[test]
    fn pipa_beberapa_tahap() {
        assert_eq!(cmds("dir /b | sort | findstr a"), ["dir /b | sort | findstr a"]);
    }

    #[test]
    fn urutan_operator_seperti_cmd() {
        assert_eq!(cmds("a & b && c"), ["(", "a", "&", "(", "b", "&&", "c", ")", ")"]);
        assert_eq!(cmds("a || b && c"), ["(", "a", "||", "(", "b", "&&", "c", ")", ")"]);
        assert_eq!(cmds("a && b || c"), ["(", "(", "a", "&&", "b", ")", "||", "c", ")"]);
        assert_eq!(cmds("a &"), ["a"]);
    }

    #[test]
    fn operator_dalam_kutip_adalah_teks() {
        assert_eq!(cmds(r#"echo "a | b & c > d""#), [r#"echo "a | b & c > d""#]);
    }

    #[test]
    fn caret_membuat_operator_jadi_teks() {
        assert_eq!(cmds("echo a^&b^|c^>d^^"), ["echo a&b|c>d^"]);
    }

    #[test]
    fn redirect_ke_file() {
        let s = one("dir > hasil.txt");
        assert_eq!(plain(&s.text).trim(), "dir");
        assert_eq!(s.redirects[0].fd, 1);
        assert_eq!(s.redirects[0].kind, RedirKind::Write);
        assert_eq!(plain(&s.redirects[0].target), "hasil.txt");
    }

    #[test]
    fn redirect_di_depan_dan_tambah() {
        let s = one(r#">>"file saya.txt" echo halo"#);
        assert_eq!(plain(&s.text).trim(), "echo halo");
        assert_eq!(s.redirects[0].kind, RedirKind::Append);
        assert_eq!(split_words(&s.redirects[0].target)[0].text, "file saya.txt");
    }

    #[test]
    fn redirect_masuk_dan_galat() {
        let s = one("sort < a.txt 2>&1 > b.txt");
        assert_eq!(s.redirects.len(), 3);
        assert_eq!(s.redirects[0].kind, RedirKind::Read);
        assert_eq!((s.redirects[1].fd, s.redirects[1].kind.clone()), (2, RedirKind::Dup(1)));
        let s = one("prog 2>galat.txt");
        assert_eq!(s.redirects[0].fd, 2);
        // Angka yang menempel pada kata bukan nomor aliran.
        let s = one("echo versi2>a.txt");
        assert_eq!(plain(&s.text), "echo versi2");
        assert_eq!(s.redirects[0].fd, 1);
    }

    #[test]
    fn salah_sintaks_diberi_pesan() {
        for line in ["| a", "a |", "a &&", "a || ", "&& a", "echo x >", "a | | b", "& a", "a > \"\""] {
            assert!(parse(line).is_err(), "seharusnya ditolak: {line}");
        }
    }

    #[test]
    fn variabel() {
        assert_eq!(exp("halo %nama%!"), "halo Budi Santoso!");
        assert_eq!(exp("%TIDAKADA% 100%"), "%TIDAKADA% 100%");
        assert_eq!(exp("%ProgramFiles(x86)%"), "C:\\Program Files (x86)");
        assert_eq!(exp("%NAMA:~0,4%"), "Budi");
        assert_eq!(exp("%NAMA:~-7%"), "Santoso");
        assert_eq!(exp("%NAMA:~0,-8%"), "Budi");
        assert_eq!(exp("%NAMA:budi=Ani%"), "Ani Santoso");
        assert_eq!(exp("50% dan %NAMA%"), "50% dan Budi Santoso");
        assert_eq!(exp("%%"), "%%");
    }

    #[test]
    fn isi_variabel_tidak_menjadi_perintah() {
        let s = one("echo %JAHAT%");
        assert_eq!(plain(&expand(&s.text, &env)), "echo x & del *");
    }

    #[test]
    fn persen_dengan_caret_tidak_diisi() {
        let s = one("echo ^%NAMA^%");
        assert_eq!(plain(&expand(&s.text, &env)), "echo %NAMA%");
    }

    #[test]
    fn kata_dengan_spasi() {
        let w = split_words(&text_of(r#"  "C:\Program Files\a.txt"  b "" c"d e"f "#));
        let t: Vec<_> = w.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(t, [r"C:\Program Files\a.txt", "b", "", "cd ef"]);
        assert!(w[0].quoted && !w[1].quoted);
    }

    #[test]
    fn nama_perintah_dan_sisanya() {
        let (n, rest) = split_command(&text_of(r#" "C:\Alat Saya\x.exe" -m "a  b""#));
        assert_eq!(n.text, r"C:\Alat Saya\x.exe");
        assert_eq!(plain(&rest), r#" -m "a  b""#);
    }
}
