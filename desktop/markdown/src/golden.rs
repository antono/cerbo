//! The page that uses every feature once, from the old renderer's golden test
//! (`src/lib/markdown/golden.test.ts`), and what it must become.

use crate::doc::*;
use pulldown_cmark::Alignment;

pub const FEATURES: &str = r#"# Heading *one*
## Heading two
## Heading two
### `code` heading

Paragraph with **bold**, *italic*, ~~strike~~, `code`, a [link](https://example.com "title"), an autolink <https://example.org> and an image ![alt](assets/a.png "t").

Line one  
line two after a hard break.

> quote
> > nested quote

- item
  - nested item
- [ ] open task
- [x] done task
  1. ordered in task

1. one
2. two
3. three

| a | b | c |
|:--|:-:|--:|
| 1 | 2 | 3 |
| `x` | **y** | [z](u) |

```ts
const a = 1 < 2;
```

```
no language
```

    indented code

---

A bare www.example.com/a_b, a single ~one~ and a README.md or main.rs that stay text.

Raw <b>HTML</b> and a<br>break, dropped as remark did.

<!-- a comment -->

An emoji :tada: and escaped \*stars\*.
"#;

const EXPECTED: &str = r#"h1#heading-one Heading |*one*
h2#heading-two Heading two
h2#heading-two-1 Heading two
h3#code-heading `code`| heading
p Paragraph with |**bold**|, |*italic*|, |~strike~|, |`code`|, a |<https://example.com "title">link|, an autolink |<https://example.org>https://example.org| and an image |![alt assets/a.png t]|.
p Line one|BR|line two after a hard break.
quote
  p quote
  quote
    p nested quote
ul
  li
    p item
    ul
      li
        p nested item
  li[ ]
    p open task
  li[x]
    p done task
    ol1
      li
        p ordered in task
ol1
  li
    p one
  li
    p two
  li
    p three
table lcr
  a / b / c
  1 / 2 / 3
  `x` / **y** / <u>z
code:ts "const a = 1 < 2;\n"
code: "no language\n"
code: "indented code\n"
hr
p A bare |<http://www.example.com/a_b>www.example.com/a_b|, a single |~one~| and a README.md or main.rs that stay text.
p Raw HTML and abreak, dropped as remark did.
p An emoji 🎉 and escaped *stars*.
"#;

/// The structure of a page as text, one block a line.
fn dump(doc: &Doc) -> String {
    fn runs(doc: &Doc, inlines: &[Inline]) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut last = None;
        for i in inlines {
            let mut s = match &i.what {
                What::Text(t) => t.clone(),
                What::Code(t) => format!("`{t}`"),
                What::Break => "BR".into(),
                What::Image { src, alt, title } => format!("![{alt} {src} {title}]"),
                other => format!("{other:?}"),
            };
            for (on, mark) in [(i.style.bold, "**"), (i.style.italic, "*"), (i.style.strike, "~")] {
                if on {
                    s = format!("{mark}{s}{mark}");
                }
            }
            let look = matches!(i.what, What::Text(_)).then_some((i.style, i.link));
            if look.is_some() && look == last {
                out.last_mut().unwrap().push_str(&s);
                continue;
            }
            last = look;
            if let Some(link) = i.link.map(|l| &doc.links[l]) {
                let title = if link.title.is_empty() { String::new() } else { format!(" {:?}", link.title) };
                s = format!("<{}{title}>{s}", link.url);
            }
            out.push(s);
        }
        out.join("|")
    }
    fn blocks(doc: &Doc, list: &[Block], indent: usize, out: &mut String) {
        for b in list {
            out.push_str(&"  ".repeat(indent));
            match &b.kind {
                BlockKind::Paragraph(t) => *out += &format!("p {}\n", runs(doc, t)),
                BlockKind::Heading { index, level, text } => {
                    *out += &format!("h{level}#{} {}\n", doc.headings[*index].slug, runs(doc, text));
                }
                BlockKind::Quote(inner) => {
                    *out += "quote\n";
                    blocks(doc, inner, indent + 1, out);
                }
                BlockKind::List { start, items, .. } => {
                    *out += &start.map_or("ul\n".into(), |n| format!("ol{n}\n"));
                    for item in items {
                        out.push_str(&"  ".repeat(indent + 1));
                        *out += match item.task {
                            None => "li\n",
                            Some(Task { done: false, .. }) => "li[ ]\n",
                            Some(_) => "li[x]\n",
                        };
                        blocks(doc, &item.blocks, indent + 2, out);
                    }
                }
                BlockKind::Code { lang, text } => *out += &format!("code:{lang} {text:?}\n"),
                BlockKind::Table(t) => {
                    let align = |a: &Alignment| match a {
                        Alignment::None => '-',
                        Alignment::Left => 'l',
                        Alignment::Center => 'c',
                        Alignment::Right => 'r',
                    };
                    *out += &format!("table {}\n", t.columns.iter().map(align).collect::<String>());
                    for row in std::iter::once(&t.head).chain(&t.rows) {
                        let cells: Vec<_> = row.iter().map(|c| runs(doc, c)).collect();
                        *out += &format!("{}{}\n", "  ".repeat(indent + 1), cells.join(" / "));
                    }
                }
                BlockKind::Rule => *out += "hr\n",
            }
        }
    }
    let mut out = String::new();
    blocks(doc, &doc.blocks, 0, &mut out);
    out
}

/// The e2e suite's page of exactly 137 KB (`e2e/fixtures/large-page.ts`).
pub fn large_page() -> String {
    let mut text = String::from("# Large Page\n\n");
    let size = 137 * 1024;
    for i in 1.. {
        text += &format!(
            "## Section {i}\n\nParagraph {i} has **bold**, _italic_, `inline code` and a [link](https://example.com/{i}).\n\
             It also points at the [index](cerbo:///ba079793-b2ff-4ca6-ba88-8764ce6668c3) page as well\n\n\
             - item {i}.1\n- item {i}.2\n  - nested {i}.2.1\n\n- [ ] open task {i}\n- [x] done task {i}\n\n\
             > Quote {i}: keep typing fast.\n\n| key | value |\n| --- | ----- |\n| row | {i} |\n\n\
             ```ts\nconst answer{i} = {i} * 137;\nconsole.log(answer{i});\n```\n\n"
        );
        if text.len() >= size {
            break;
        }
    }
    text.truncate(size - 1);
    text + "\n"
}

/// All blocks, those in lists and quotes too.
fn count(blocks: &[Block], f: &impl Fn(&BlockKind) -> usize) -> usize {
    let inner = |b: &Block| match &b.kind {
        BlockKind::Quote(b) => count(b, f),
        BlockKind::List { items, .. } => items.iter().map(|i| count(&i.blocks, f)).sum(),
        _ => 0,
    };
    blocks.iter().map(|b| f(&b.kind) + inner(b)).sum()
}

#[test]
fn every_feature_keeps_its_structure() {
    pretty(&dump(&parse(FEATURES, true)), EXPECTED);
}

fn pretty(got: &str, want: &str) {
    for (n, (a, b)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(a, b, "line {n}");
    }
    assert_eq!(got.lines().count(), want.lines().count());
}

#[test]
fn the_large_page() {
    let text = large_page();
    assert_eq!(text.len(), 137 * 1024);
    let doc = parse(&text, true);
    let slugs: Vec<_> = doc.headings.iter().map(|h| h.slug.as_str()).collect();
    assert_eq!((slugs[0], slugs[1], slugs[137]), ("large-page", "section-1", "section-137"));
    assert_eq!(slugs.iter().collect::<std::collections::HashSet<_>>().len(), slugs.len());
    let code = count(&doc.blocks, &|b| matches!(b, BlockKind::Code { lang, .. } if lang == "ts") as usize);
    let tables = count(&doc.blocks, &|b| matches!(b, BlockKind::Table(_)) as usize);
    let tasks = count(&doc.blocks, &|b| match b {
        BlockKind::List { items, .. } => items.iter().filter(|i| i.task.is_some()).count(),
        _ => 0,
    });
    assert!(code > 100 && tables > 100, "{code} {tables}");
    assert_eq!(tasks, text.matches("- [ ] ").count() + text.matches("- [x] ").count());
}

#[test]
fn every_page_of_the_test_vault_parses() {
    fn pages(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pages(&path, found);
            } else if path.extension().is_some_and(|e| e == "md") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    pages(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-vault.cerbo"), &mut found);
    assert!(!found.is_empty());
    for path in found {
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!parse(&text, true).blocks.is_empty(), "{}", path.display());
        crate::Live::new(&text, &crate::Context::default());
    }
}

#[test]
fn details_the_old_tests_named() {
    let kinds = |text: &str| dump(&parse(text, true));
    assert_eq!(kinds("```js {1}\nx\n```"), "code:js \"x\\n\"\n");
    assert_eq!(kinds("```Mermaid\nx\n```"), "code:Mermaid \"x\\n\"\n");
    assert_eq!(kinds("- a [ ] b"), "ul\n  li\n    p a [ ] b\n");
    assert_eq!(kinds("Note[^1]"), "p Note[^1]\n");
    assert_eq!(kinds("![[shot.png]]"), "p ![[shot.png]]\n");
    assert_eq!(kinds("![[doc.pdf]]"), "p ![[doc.pdf]]\n");
    assert_eq!(kinds("<div>\nx\n</div>"), "");
    assert_eq!(kinds("- [ ] a\n\n  b\n"), "ul\n  li[ ]\n    p a\n    p b\n");
    // Agent text has no page: Cerbo's syntax stays as it is.
    assert_eq!(dump(&parse("[[a]] [b]{c:d}", false)), "p [[a]] [b]{c:d}\n");
}

#[test]
fn tasks_know_their_place_after_code() {
    let text = "```ts\n- [ ] no task\n```\n\n> 1) [ ] a\n\n- [x] b\n";
    let doc = parse(text, true);
    let mut at = Vec::new();
    fn walk(blocks: &[Block], at: &mut Vec<usize>) {
        for b in blocks {
            match &b.kind {
                BlockKind::Quote(b) => walk(b, at),
                BlockKind::List { items, .. } => at.extend(items.iter().filter_map(|i| i.task.map(|t| t.at))),
                _ => {}
            }
        }
    }
    walk(&doc.blocks, &mut at);
    assert_eq!(at, [text.find("[ ] a").unwrap() + 1, text.find("[x] b").unwrap() + 1]);
}
