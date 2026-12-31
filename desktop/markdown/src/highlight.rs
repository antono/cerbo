//! The colours of code, in the light and the dark style of the platform.

use crate::cache::Cache;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::LazyLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Color, FontStyle, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// A piece of code that differs from plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSpan {
    pub range: Range<usize>,
    /// `0xRRGGBB`
    pub color: u32,
    pub bold: bool,
}

/// Longer code stays plain: nobody reads it in a page, and it would keep a
/// worker busy for seconds.
const MAX_CODE: usize = 256 * 1024;
/// Minified files are one line; the patterns are slow on those.
const MAX_LINE: usize = 5_000;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static THEMES: LazyLock<[Theme; 2]> = LazyLock::new(|| {
    [&include_bytes!("../data/adwaita-light.tmTheme")[..], include_bytes!("../data/adwaita-dark.tmTheme")]
        .map(|xml| ThemeSet::load_from_reader(&mut std::io::Cursor::new(xml)).expect("a bundled theme"))
});

fn syntax(lang: &str) -> Option<&'static SyntaxReference> {
    let lang = lang.to_ascii_lowercase();
    let token = match lang.as_str() {
        "" | "text" | "txt" | "plain" | "plaintext" => return None,
        "shell" | "console" | "shellsession" | "zsh" => "sh",
        "golang" => "go",
        "csharp" => "cs",
        "jsonc" | "json5" => "json",
        "mts" | "cts" => "ts",
        "cjs" | "mjs" | "node" => "js",
        "jsx" => "tsx",
        "docker" => "dockerfile",
        "turtle" => "ttl",
        other => other,
    };
    SYNTAXES.find_syntax_by_token(token)
}

/// The colours of `code`. The first call loads the languages, so this belongs
/// on a worker; [`highlight`] does that.
pub fn code_spans(code: &str, lang: &str, dark: bool) -> Vec<CodeSpan> {
    let Some(syntax) = syntax(lang).filter(|_| code.len() <= MAX_CODE) else { return Vec::new() };
    let theme = &THEMES[dark as usize];
    let plain = theme.settings.foreground.unwrap_or(Color::BLACK);
    let mut lines = HighlightLines::new(syntax, theme);
    let mut spans: Vec<CodeSpan> = Vec::new();
    let mut at = 0;
    for line in LinesWithEndings::from(code) {
        let pieces =
            if line.len() > MAX_LINE { Vec::new() } else { lines.highlight_line(line, &SYNTAXES).unwrap_or_default() };
        let mut from = at;
        at += line.len();
        for (style, text) in pieces {
            let range = from..from + text.len();
            from = range.end;
            let bold = style.font_style.contains(FontStyle::BOLD);
            let c = style.foreground;
            if text.trim().is_empty() || (c == plain && !bold) {
                continue;
            }
            let color = u32::from_be_bytes([0, c.r, c.g, c.b]);
            match spans.last_mut() {
                Some(last) if last.range.end == range.start && last.color == color && last.bold == bold => {
                    last.range.end = range.end;
                }
                _ => spans.push(CodeSpan { range, color, bold }),
            }
        }
    }
    spans
}

type Key = (bool, String, String);
thread_local! {
    static KNOWN: RefCell<Cache<Key, Rc<Vec<CodeSpan>>>> = RefCell::new(Cache::new(500));
}

/// The colours, if they were asked for before.
pub fn highlighted(code: &str, lang: &str, dark: bool) -> Option<Rc<Vec<CodeSpan>>> {
    KNOWN.with_borrow_mut(|k| k.get(&(dark, lang.into(), code.into())))
}

/// The colours of `code`, worked out off the main thread.
pub async fn highlight(code: String, lang: String, dark: bool) -> Rc<Vec<CodeSpan>> {
    if let Some(known) = highlighted(&code, &lang, dark) {
        return known;
    }
    let key = (dark, lang, code);
    let work = key.clone();
    // A grammar that panics leaves the code plain.
    let spans = gtk::gio::spawn_blocking(move || code_spans(&work.2, &work.1, work.0)).await.unwrap_or_default();
    let spans = Rc::new(spans);
    KNOWN.with_borrow_mut(|k| k.put(key, spans.clone(), 1));
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(code: &str, lang: &str, dark: bool, word: &str) -> Option<(u32, bool)> {
        let at = code.find(word).unwrap();
        code_spans(code, lang, dark).into_iter().find(|s| s.range.contains(&at)).map(|s| (s.color, s.bold))
    }

    #[test]
    fn both_styles_colour_code() {
        let code = "// note\nconst answer = 137;\nconsole.log(\"x\");\n";
        assert_eq!(color(code, "ts", false, "// note"), Some((0x77767B, false)));
        assert_eq!(color(code, "ts", false, "const"), Some((0xC64600, true)));
        assert_eq!(color(code, "ts", true, "const"), Some((0xFFA348, true)));
        assert_eq!(color(code, "ts", false, "137"), Some((0x4E57BA, false)));
        assert_eq!(color(code, "ts", false, "x\""), Some((0x218787, false)));
        assert_eq!(color(code, "ts", false, "answer"), None);
    }

    #[test]
    fn languages_by_the_names_people_write() {
        for lang in [
            "ts",
            "tsx",
            "typescript",
            "js",
            "javascript",
            "jsx",
            "json",
            "rust",
            "rs",
            "python",
            "py",
            "sh",
            "bash",
            "shell",
            "zsh",
            "nix",
            "toml",
            "yaml",
            "yml",
            "html",
            "css",
            "sql",
            "go",
            "java",
            "kotlin",
            "swift",
            "c",
            "cpp",
            "csharp",
            "ruby",
            "php",
            "lua",
            "diff",
            "dockerfile",
            "markdown",
            "md",
            "xml",
            "svelte",
            "vue",
            "Rust",
        ] {
            assert!(syntax(lang).is_some(), "{lang}");
        }
        for lang in ["", "text", "no-such-language"] {
            assert!(code_spans("const a = 1;", lang, false).is_empty(), "{lang}");
        }
    }

    #[test]
    fn huge_code_stays_plain() {
        let line = format!("const a = \"{}\";\n", "x".repeat(MAX_LINE));
        assert!(code_spans(&line, "ts", false).is_empty());
        assert!(!code_spans(&format!("{line}const b = 1;\n"), "ts", false).is_empty());
        assert!(code_spans(&"const b = 1;\n".repeat(MAX_CODE / 13 + 1), "ts", false).is_empty());
    }
}
