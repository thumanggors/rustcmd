//! Mengenali agent AI (claude, codex, aider, ...) dari perintah yang dijalankan.

use std::path::Path;

/// Nama program agent AI yang dikenal.
const AGENTS: &[&str] = &[
    "aider", "agy", "amp", "auggie", "claude", "cline", "codex", "copilot", "crush", "cursor-agent", "droid", "gemini",
    "goose", "grok", "hermes", "interpreter", "kilo", "kilocode", "kimi", "kiro-cli", "muse", "opencode", "openhands",
    "pi", "plandex", "qwen",
];

/// Nama paketnya, jika dijalankan lewat npx, uvx, atau python -m.
const PACKAGES: &[(&str, &str)] = &[
    ("claude-code", "claude"),
    ("gemini-cli", "gemini"),
    ("qwen-code", "qwen"),
    ("opencode-ai", "opencode"),
    ("aider-chat", "aider"),
    ("open-interpreter", "interpreter"),
    ("codex", "codex"),
    ("aider", "aider"),
    ("copilot", "copilot"),
    ("opencode", "opencode"),
    ("cline", "cline"),
];

const RUNNERS: &[&str] = &["npx", "bunx", "pnpx", "uvx", "npm", "pnpm", "yarn", "bun", "uv", "pipx", "python", "python3", "py"];

/// Nama agent jika program ini adalah agent AI yang akan bekerja.
/// Pertanyaan singkat seperti `claude --version` tidak dihitung.
pub fn detect(program: &Path, tail: &str) -> Option<&'static str> {
    let stem = program.file_stem()?.to_string_lossy().to_lowercase();
    let words: Vec<&str> = tail.split_whitespace().map(|w| w.trim_matches('"')).collect();
    if words.iter().any(|w| matches!(*w, "--version" | "-v" | "-V" | "--help" | "-h" | "/?")) {
        return None;
    }
    if let Some(name) = AGENTS.iter().find(|a| **a == stem) {
        return Some(name);
    }
    if !RUNNERS.contains(&stem.as_str()) {
        return None;
    }
    // Nama paket ada di awal, misalnya `npx -y @anthropic-ai/claude-code@latest`.
    words.iter().take(4).find_map(|w| {
        let last = w.rsplit('/').next().unwrap_or(w);
        let name = last.split(['@', '=']).next().unwrap_or(last).to_lowercase();
        PACKAGES.iter().find(|(p, _)| *p == name).map(|(_, agent)| *agent)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(program: &str, tail: &str) -> Option<&'static str> {
        detect(Path::new(program), tail)
    }

    #[test]
    fn agent_dikenali() {
        assert_eq!(is(r"C:\bin\claude.exe", ""), Some("claude"));
        assert_eq!(is(r"C:\npm\Codex.cmd", " \"perbaiki bug\""), Some("codex"));
        assert_eq!(is("npx.cmd", " -y @anthropic-ai/claude-code@latest"), Some("claude"));
        assert_eq!(is("npx.cmd", " @google/gemini-cli"), Some("gemini"));
        assert_eq!(is("python.exe", " -m aider --model x"), Some("aider"));
    }

    #[test]
    fn program_biasa_tidak_membagi_layar() {
        assert_eq!(is("git.exe", " log claude"), None);
        assert_eq!(is("claude.exe", " --version"), None);
        assert_eq!(is("python.exe", " main.py"), None);
        assert_eq!(is("npm.cmd", " install react"), None);
    }
}
