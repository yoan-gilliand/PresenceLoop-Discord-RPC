//! The interface in several languages.
//!
//! English is written in the code itself. `lang/en.txt` lists every such text, one per line, and each
//! other file holds the same lines translated. A text without a translation stays in English.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// In the order of the setting, after "Automatic".
pub const NAMES: [&str; 9] = ["English", "Français", "Deutsch", "Español", "Português", "Italiano", "Русский", "日本語", "简体中文"];
pub const CODES: [&str; 9] = ["en", "fr", "de", "es", "pt", "it", "ru", "ja", "zh"];
const ENGLISH: &str = include_str!("lang/en.txt");
const OTHERS: [&str; 8] = [
    include_str!("lang/fr.txt"), include_str!("lang/de.txt"), include_str!("lang/es.txt"), include_str!("lang/pt.txt"),
    include_str!("lang/it.txt"), include_str!("lang/ru.txt"), include_str!("lang/ja.txt"), include_str!("lang/zh.txt"),
];
static SYSTEM: AtomicUsize = AtomicUsize::new(0);
static CHOICE: AtomicUsize = AtomicUsize::new(0);

/// The computer's language, such as "fr-CH".
pub fn set_system(code: &str) {
    let c = code.get(..2).unwrap_or("en").to_ascii_lowercase();
    SYSTEM.store(CODES.iter().position(|x| *x == c).unwrap_or(0), Relaxed);
}
/// The setting: 0 follows the computer.
pub fn choose(n: usize) {
    CHOICE.store(n, Relaxed);
}
pub fn current() -> usize {
    match CHOICE.load(Relaxed) { 0 => SYSTEM.load(Relaxed), n => n - 1 }.min(OTHERS.len())
}

pub fn tr(s: &str) -> &str {
    static LINES: OnceLock<HashMap<&str, usize>> = OnceLock::new();
    #[allow(clippy::declare_interior_mutable_const)]
    const NONE: OnceLock<Vec<&str>> = OnceLock::new();
    static TEXTS: [OnceLock<Vec<&str>>; 8] = [NONE; 8];
    let Some(l) = current().checked_sub(1) else { return s };
    let Some(&n) = LINES.get_or_init(|| ENGLISH.lines().enumerate().map(|(i, t)| (t, i)).collect()).get(s) else { return s };
    TEXTS[l].get_or_init(|| OTHERS[l].lines().collect()).get(n).filter(|t| !t.is_empty()).copied().unwrap_or(s)
}
/// Same, then puts `args` in place of {0}, {1}...
pub fn trf(s: &str, args: &[&str]) -> String {
    args.iter().enumerate().fold(tr(s).to_string(), |t, (i, a)| t.replace(&format!("{{{i}}}"), a))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_lines_everywhere() {
        let en: Vec<&str> = ENGLISH.lines().collect();
        assert_eq!(en.iter().collect::<std::collections::HashSet<_>>().len(), en.len(), "a text is listed twice");
        for (l, t) in OTHERS.iter().enumerate() {
            let t: Vec<&str> = t.lines().collect();
            assert_eq!(t.len(), en.len(), "{}", CODES[l + 1]);
            for (a, b) in en.iter().zip(&t) {
                for k in ["{0}", "{1}"] {
                    assert_eq!(a.contains(k), b.contains(k), "{}: {b}", CODES[l + 1]);
                }
                assert!(!b.trim().is_empty(), "{}: {a}", CODES[l + 1]);
            }
        }
    }
    /// Every text in the code must be in the list, otherwise nobody can translate it.
    #[test]
    fn list_is_complete() {
        let en: std::collections::HashSet<&str> = ENGLISH.lines().collect();
        let code = [include_str!("live.rs"), include_str!("state.rs"), include_str!("model.rs"), include_str!("ui.rs"), include_str!("../mac/Views.swift"),
            include_str!("../mac/Core.swift"), include_str!("../mac/main.swift"), include_str!("../mac/System.swift"), include_str!("../mac/Updates.swift")];
        let mut missing = Vec::new();
        for c in code {
            for start in ["tr(\"", "trf(\"", "t(\"", "tf(\""] {
                for (i, _) in c.match_indices(start) {
                    if c[..i].ends_with(|x: char| x.is_alphanumeric() || x == '_') {
                        continue;
                    }
                    let rest = &c[i + start.len()..];
                    let mut end = 0;
                    while let Some(n) = rest[end..].find('"') {
                        end += n;
                        if !rest[..end].ends_with('\\') { break }
                        end += 1;
                    }
                    let text = rest[..end].replace("\\\"", "\"");
                    if !en.contains(text.as_str()) {
                        missing.push(text);
                    }
                }
            }
        }
        use crate::model::*;
        let fixed = TYPES.iter().chain(&DISPLAYS).chain(&TIMES).chain(&THEMES).chain(&PIPES).chain(ACCENTS.iter().map(|a| &a.0)).chain(crate::live::TOKENS.iter().map(|t| &t.1));
        missing.extend(fixed.filter(|t| !en.contains(**t)).map(|t| t.to_string()));
        assert!(missing.is_empty(), "add these to lang/en.txt: {missing:#?}");
    }
}
