//! The parts of an answer: its words, and its code blocks, which the chat gives
//! a header each. The feature that draws Markdown knows no such header, so it
//! gets one part at a time.

use std::sync::LazyLock;

use regex::Regex;

/// A part that can be drawn without the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// In how many list items it stands.
    pub level: usize,
    /// Markdown.
    pub text: String,
    pub code: Option<Code>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// As written, or empty.
    pub language: String,
    pub source: String,
}

/// `[1]: https://example.com`, which explains a link of any part. Not a
/// footnote, which would show in every part.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}\[[^\]^][^\]]*\]: *\S").expect("a valid pattern"));

pub fn parts(text: &str) -> Vec<Part> {
    let mut reader = Reader::default();
    for line in text.lines() {
        reader.line(line);
    }
    reader.finish()
}

#[derive(Default)]
struct Reader {
    parts: Vec<Part>,
    /// The columns where the open list items have their content, the outer one
    /// first.
    items: Vec<usize>,
    /// What is no code, since the last part, and in how many items it began.
    words: String,
    level: usize,
    fence: Option<Fence>,
    addresses: Vec<String>,
}

/// A code block that is being read.
struct Fence {
    mark: char,
    length: usize,
    /// The columns of the block and of the item it is in.
    column: usize,
    item: usize,
    first: String,
    language: String,
    lines: Vec<String>,
}

impl Fence {
    fn open(text: &str, column: usize, item: usize) -> Option<Fence> {
        let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let length = text.chars().take_while(|c| *c == mark).count();
        let info = text[length..].trim();
        // Three of them in a line can also be code in the line.
        if length < 3 || (mark == '`' && info.contains('`')) {
            return None;
        }
        let language = info.split_whitespace().next().unwrap_or_default();
        Some(Fence {
            mark,
            length,
            column,
            item,
            first: text.to_owned(),
            language: language.to_owned(),
            lines: Vec::new(),
        })
    }

    fn ends_with(&self, text: &str, column: usize) -> bool {
        let text = text.trim_end();
        column < self.item + 4 && text.len() >= self.length && text.chars().all(|c| c == self.mark)
    }

    /// A diagram is drawn, so there is no code to copy: it stays in the words.
    fn is_diagram(&self) -> bool {
        self.language == "mermaid"
    }

    fn part(self, level: usize) -> Part {
        let source = self.lines.join("\n");
        let end = self.mark.to_string().repeat(self.length);
        Part {
            level,
            text: format!("{}\n{source}\n{end}", self.first),
            code: Some(Code {
                language: self.language,
                source,
            }),
        }
    }
}

impl Reader {
    fn line(&mut self, line: &str) {
        let text = line.trim_start_matches(' ');
        let indent = line.len() - text.len();
        let is_empty = text.trim().is_empty();
        // A tab goes further to the right than the content of most items.
        let is_left_of = |item: usize| indent < item && !text.starts_with('\t');
        if let Some(mut fence) = self.fence.take() {
            // A line further to the left ends the item, and the code in it.
            if is_empty || !is_left_of(fence.item) {
                let ends = fence.ends_with(text, indent);
                if fence.is_diagram() {
                    self.keep(line, indent);
                } else if ends {
                    self.parts.push(fence.part(self.level));
                    return;
                } else {
                    let code = &line[fence.column.min(indent)..];
                    fence.lines.push(code.to_owned());
                }
                self.fence = (!ends).then_some(fence);
                return;
            }
            self.end_code(fence);
        }
        if is_empty {
            self.words.push('\n');
            return;
        }
        while self.items.last().is_some_and(|item| is_left_of(*item)) {
            self.items.pop();
        }
        if self.items.len() < self.level {
            self.end_words();
        }

        // One item may begin in the line of another one.
        let mut column = indent;
        let mut item = self.items.last().copied().unwrap_or(0);
        while column < item + 4
            && let Some(width) = marker(&line[column..])
        {
            column += width;
            item = column;
            self.items.push(item);
            if column >= line.len() {
                break;
            }
        }
        let fence = (column < item + 4)
            .then(|| Fence::open(line.get(column..)?, column, item))
            .flatten();
        match fence {
            Some(fence) if !fence.is_diagram() => {
                if column > indent {
                    self.keep(&line[..column], indent);
                }
                self.end_words();
                self.fence = Some(fence);
            }
            diagram => {
                if diagram.is_none() && ADDRESS.is_match(line) {
                    self.addresses.push(text.to_owned());
                }
                self.keep(line, indent);
                self.fence = diagram;
            }
        }
    }

    /// Add a line to the words, without the indent of the items they are in.
    fn keep(&mut self, line: &str, indent: usize) {
        let item = self.level.checked_sub(1).and_then(|at| self.items.get(at));
        let cut = item.copied().unwrap_or(0).min(indent);
        self.words.push_str(&line[cut..]);
        self.words.push('\n');
    }

    fn end_code(&mut self, fence: Fence) {
        if !fence.is_diagram() {
            self.parts.push(fence.part(self.level));
        }
    }

    fn end_words(&mut self) {
        let words = std::mem::take(&mut self.words);
        if !words.trim().is_empty() {
            self.parts.push(Part {
                level: self.level,
                text: words.trim_matches('\n').to_owned(),
                code: None,
            });
        }
        self.level = self.items.len();
    }

    fn finish(mut self) -> Vec<Part> {
        if let Some(fence) = self.fence.take() {
            self.end_code(fence);
        }
        self.end_words();
        if !self.addresses.is_empty() {
            // Where nothing else is, there is nothing to see.
            let is_seen = |line: &str| !line.trim().is_empty() && !ADDRESS.is_match(line);
            self.parts
                .retain(|p| p.code.is_some() || p.text.lines().any(is_seen));
            let addresses = self.addresses.join("\n");
            for part in self.parts.iter_mut().filter(|p| p.code.is_none()) {
                part.text += "\n\n";
                part.text += &addresses;
            }
        }
        self.parts
    }
}

/// How wide the mark of a list item at the start of `text` is, with the spaces
/// after it.
fn marker(text: &str) -> Option<usize> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let mark = text.as_bytes().get(digits)?;
    let is_mark = match digits {
        0 => b"-*+".contains(mark),
        1..=9 => b".)".contains(mark),
        _ => false,
    };
    if !is_mark {
        return None;
    }
    let after = &text[digits + 1..];
    let content = after.trim_start_matches(' ');
    let spaces = after.len() - content.len();
    match spaces {
        0 if !after.is_empty() => None,
        1..=4 if !content.is_empty() => Some(digits + 1 + spaces),
        // Nothing yet, or code that is indented.
        _ => Some(digits + 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(level: usize, text: &str) -> Part {
        Part {
            level,
            text: text.to_owned(),
            code: None,
        }
    }

    fn code(level: usize, language: &str, source: &str) -> Part {
        Part {
            level,
            text: format!("```{language}\n{source}\n```"),
            code: Some(Code {
                language: language.to_owned(),
                source: source.to_owned(),
            }),
        }
    }

    #[test]
    fn code_is_a_part_of_its_own() {
        let text = "One\n\n```rust\nfn a() {\n\n    b();\n}\n```\nTwo\n\n```\n- x\n```";
        let all = [
            words(0, "One"),
            code(0, "rust", "fn a() {\n\n    b();\n}"),
            words(0, "Two"),
            code(0, "", "- x"),
        ];
        assert_eq!(parts(text), all);
    }

    #[test]
    fn only_a_fence_makes_code() {
        for text in [
            "Say ```137``` twice\n\n```137``` too",
            "``\nno\n``",
            "    ```\n    indented\n    ```",
            "> ```\n> quoted\n> ```",
        ] {
            assert_eq!(parts(text), [words(0, text)], "{text}");
        }
    }

    #[test]
    fn a_fence_ends_with_one_like_it() {
        let text = "~~~~md\n```sh\nls\n```\n~~~\n~~~~~\nafter";
        let all = parts(text);
        let first = all[0].code.as_ref().expect("code");
        assert_eq!(first.language, "md");
        assert_eq!(first.source, "```sh\nls\n```\n~~~");
        assert_eq!(all[1..], [words(0, "after")]);
    }

    #[test]
    fn code_that_still_arrives_is_code() {
        assert_eq!(parts("```sh\nls"), [code(0, "sh", "ls")]);
        assert_eq!(parts("```sh"), [code(0, "sh", "")]);
    }

    #[test]
    fn code_in_a_list_keeps_its_place() {
        let text = "1. Build:\n\n   ```sh\n   make\n     all\n   ```\n\n   Wait.\n2. Run:\n   - here\n     ```sh\n     ./a\n     ```\n   - there\n\nDone";
        let all = [
            words(0, "1. Build:"),
            code(1, "sh", "make\n  all"),
            words(1, "Wait."),
            words(0, "2. Run:\n   - here"),
            code(2, "sh", "./a"),
            words(1, "- there"),
            words(0, "Done"),
        ];
        assert_eq!(parts(text), all);
    }

    #[test]
    fn the_end_of_an_item_ends_its_code() {
        let text = "- ```sh\n  ls\nAfter";
        let all = [words(0, "- "), code(1, "sh", "ls"), words(0, "After")];
        assert_eq!(parts(text), all);
    }

    #[test]
    fn a_tab_does_not_end_an_item() {
        let text = "- Make:\n  ```\n\tall:\n  ```\n- End";
        let all = [
            words(0, "- Make:"),
            code(1, "", "\tall:"),
            words(0, "- End"),
        ];
        assert_eq!(parts(text), all);
    }

    #[test]
    fn a_diagram_stays_in_the_words() {
        let text = "See\n\n```mermaid\ngraph TD\n\n- a\n```\n\nEnd";
        assert_eq!(parts(text), [words(0, text)]);
    }

    #[test]
    fn every_part_knows_the_addresses_of_the_links() {
        let text = "[a][1]\n\n```\n[2]: x\n```\n\n[1]: https://example.com/137";
        let all = parts(text);
        assert_eq!(all[0].text, "[a][1]\n\n[1]: https://example.com/137");
        assert_eq!(all[1..], [code(0, "", "[2]: x")]);
        let text = "a[^1]\n\n```\nx\n```\n\n[^1]: Why";
        assert_eq!(parts(text)[0], words(0, "a[^1]"));
        assert_eq!(parts(text)[2], words(0, "[^1]: Why"));
    }

    #[test]
    fn letters_of_all_kinds_are_read() {
        let text = "é\n- 你好\n  • नमस्ते\n\n```\n你\n```";
        let all = [words(0, "é\n- 你好\n  • नमस्ते"), code(0, "", "你")];
        assert_eq!(parts(text), all);
    }
}
