use super::*;

/// The text as drawn, with the caret at `caret` (`None`: no focus).
fn drawn(text: &str, caret: Option<usize>) -> String {
    let (hidden, replaced) = Preview::parse(text).hidden(caret.map(|c| (c, c)));
    let mut out = String::new();
    for (i, c) in text.char_indices() {
        if hidden.iter().any(|r| r.contains(&i)) {
            continue;
        }
        match replaced.iter().find(|(r, _)| r.contains(&i)) {
            Some((r, s)) if r.start == i => out.push_str(s),
            Some(_) => {}
            None => out.push(c),
        }
    }
    out
}

fn looks(preview: &Preview) -> Vec<(Range<usize>, Look)> {
    let of = |p: &Piece| {
        let at = p.at;
        let all = p.shown.looks.clone().into_iter();
        all.map(move |(r, l)| (shift(&r, at), l))
    };
    preview.pieces.iter().flat_map(of).collect()
}

fn look(text: &str, part: &str) -> Look {
    let at = text.find(part).expect("part is in the text");
    let found = looks(&Preview::parse(text))
        .into_iter()
        .find(|(r, _)| r.contains(&at));
    found.map_or(PLAIN, |(_, look)| look)
}

const PLAIN: Look = Look {
    flags: 0,
    heading: 0,
};

fn links(text: &str) -> Vec<(String, Aim)> {
    let preview = Preview::parse(text);
    let of = |p: &Piece| {
        let at = p.at;
        let all = p.shown.links.clone().into_iter();
        all.map(move |l| (text[shift(&l.text, at)].to_owned(), l.aim))
    };
    preview.pieces.iter().flat_map(of).collect()
}

#[test]
fn inline_syntax_is_hidden() {
    assert_eq!(drawn("Some **bold** text", None), "Some bold text");
    assert_eq!(drawn("*a* _b_ ~~c~~ `d` ``e`f``", None), "a b c d e`f");
    assert_eq!(drawn("***both***", None), "both");
    assert_eq!(
        drawn("[Berlin](cerbo:///1) and <https://a.b>", None),
        "Berlin and https://a.b"
    );
    assert_eq!(
        drawn("[Berlin]{schema:Place}, [Анна]{foaf:Person}", None),
        "Berlin, Анна"
    );
    // Not a link in Cerbo, only text.
    let text = "see [[Some page]], ![[map.png]] and [x]";
    assert_eq!(drawn(text, None), text);
    assert_eq!(look(text, "Some"), PLAIN);
}

#[test]
fn a_link_without_an_address_is_left_alone() {
    let text = "[a] and [b][c]\n\n[c]: https://a.b";
    assert_eq!(drawn(text, None), text);
    assert_eq!(links(text), []);
}

#[test]
fn links_know_where_they_lead() {
    let text = "# [[A page]]\n\n[one](cerbo:///1), [two]{schema:Place} `[no](z)` [[x]](y)";
    assert_eq!(
        links(text),
        [
            ("one".into(), Aim::Href("cerbo:///1".into())),
            ("two".into(), Aim::Mention("schema".into())),
            ("[x]".into(), Aim::Href("y".into())),
        ]
    );
}

#[test]
fn looks_match_the_syntax() {
    let text = "## A **b** [c](d) [e]{f:G}\n\nplain *i ~~s~~* `m`";
    let heading = |flags| Look { flags, heading: 2 };
    let body = |flags| Look { flags, heading: 0 };
    assert_eq!(look(text, "A "), heading(0));
    assert_eq!(look(text, "b**"), heading(STRONG));
    assert_eq!(look(text, "c]"), heading(LINK));
    assert_eq!(look(text, "e]"), heading(LINK));
    assert_eq!(look(text, "plain"), PLAIN);
    assert_eq!(look(text, "s~~"), body(EMPHASIS | STRIKE));
    assert_eq!(look(text, "m`"), body(CODE));
    assert_eq!(look("> said", "said"), body(QUOTED));
}

#[test]
fn only_the_touched_element_shows_its_syntax() {
    let text = "a **bold** word and a [site](https://x.test) here";
    assert_eq!(drawn(text, Some(0)), "a bold word and a site here");
    let inside = |part: &str| Some(text.find(part).unwrap());
    let bold = "a **bold** word and a site here";
    assert_eq!(drawn(text, inside("old")), bold);
    // Both ends of an element belong to it.
    assert_eq!(drawn(text, Some(2)), bold);
    assert_eq!(drawn(text, Some(2 + "**bold**".len())), bold);
    assert_eq!(drawn(text, Some(1)), "a bold word and a site here");
    assert_eq!(
        drawn(text, inside("ite")),
        "a bold word and a [site](https://x.test) here"
    );
}

#[test]
fn a_block_shows_its_syntax_as_a_whole() {
    let quote = "> a\n> b\n\nend";
    assert_eq!(drawn(quote, Some(quote.find('b').unwrap())), quote);
    assert_eq!(drawn(quote, Some(quote.len())), "a\nb\n\nend");
    let list = "- a\n- b";
    assert_eq!(drawn(list, Some(2)), "- a\n• b", "a list by its line");
    let heading = "# A\ntext";
    assert_eq!(drawn(heading, Some(3)), heading);
    assert_eq!(drawn(heading, Some(4)), "A\ntext");
}

#[test]
fn a_selection_shows_every_element_it_touches() {
    let text = "**a**\n**b**\n\n**c**";
    let (hidden, _) = Preview::parse(text).hidden(Some((2, 8)));
    assert!(hidden.iter().all(|r| r.start >= 13), "{hidden:?}");
    assert_eq!(hidden.len(), 2);
    let (hidden, _) = Preview::parse(text).hidden(Some((2, 13)));
    assert!(hidden.is_empty(), "{hidden:?}");
}

#[test]
fn blocks() {
    assert_eq!(drawn("# Title\n\ntext", None), "Title\n\ntext");
    assert_eq!(drawn("## Title ##\n", None), "Title\n");
    assert_eq!(
        drawn("- a\n  - b\n* c\n1. d", None),
        "• a\n  • b\n• c\n1. d"
    );
    assert_eq!(drawn("- [ ] a\n- [x] b", None), "☐ a\n☑ b");
    assert_eq!(drawn("> a\n> > b\nlazy", None), "a\nb\nlazy");
    assert_eq!(drawn("Title\n===\n", None), "Title\n===\n");
    assert_eq!(look("Title\n===\n", "Title").heading, 1);
}

#[test]
fn code_blocks_keep_their_text() {
    let text = "a\n\n```Rust ignore\n**not bold** [x]{y:Z}\n```\n\nb";
    assert_eq!(drawn(text, None), "a\n\n**not bold** [x]{y:Z}\n\nb");
    assert_eq!(drawn(text, Some(text.find("not").unwrap())), text);
    assert!(look(text, "not").has(MONO) && !look(text, "not").has(STRONG));
    assert_eq!(drawn("`[x]{y:Z}`", None), "[x]{y:Z}");
    // A fence nobody closed yet, and an empty one.
    assert_eq!(drawn("```\ncode", None), "code");
    assert_eq!(drawn("```\n```\nb", None), "\nb");
    let preview = Preview::parse(text);
    let piece = &preview.pieces[1];
    let code = &piece.shown.code[0];
    assert_eq!(code.language, "rust");
    let inner = shift(&code.range, piece.at);
    assert_eq!(&text[inner], "**not bold** [x]{y:Z}\n");
    let at = |part: &str| text.find(part).unwrap();
    assert!(preview.in_code(at("not")) && !preview.in_code(text.len()));
}

#[test]
fn tables_have_rows_of_cells() {
    let text = "a\n\n| a | b |\n|---|:-:|\n| **c** | [d](e) |\n| f |\n\nb";
    let preview = Preview::parse(text);
    let piece = &preview.pieces[1];
    let table = &piece.shown.tables[0];
    let cells = |row: &Vec<Range<usize>>| {
        let of = |r: &Range<usize>| text[shift(r, piece.at)].to_owned();
        row.iter().map(of).collect::<Vec<_>>()
    };
    let rows: Vec<_> = table.rows.iter().map(cells).collect();
    assert_eq!(rows[0], ["a", "b"]);
    assert_eq!(rows[1], ["**c**", "[d](e)"]);
    assert_eq!(rows[2][0], "f");
    assert_eq!(table.aligns, [Alignment::None, Alignment::Center]);
    assert!(text[shift(&table.lines, piece.at)].ends_with("| f |"));
}

#[test]
fn a_picture_knows_whether_it_is_alone() {
    let text = "![A map](cerbo:///1 \"Big\")\nsee ![b](assets/c.png) here";
    let preview = Preview::parse(text);
    let pictures = &preview.pieces[0].shown.pictures;
    assert_eq!(pictures.len(), 2);
    let first = &pictures[0];
    assert!(first.alone && !pictures[1].alone);
    assert_eq!(
        [&first.alt, &first.title, &first.src],
        ["A map", "Big", "cerbo:///1"]
    );
    assert_eq!(
        &text[pictures[1].line.clone()],
        "see ![b](assets/c.png) here"
    );
}

const SAMPLES: [&str; 13] = [
    "",
    "é**я**",
    "**",
    "[",
    "[]()",
    "> ",
    "- ",
    "#",
    "```",
    "![ü](x) **💡 `a`**\r\n> ы\r\n",
    "- [ ]",
    "*a\nb*",
    "||\n|-|\n| |",
];

#[test]
fn ranges_are_sorted_disjoint_and_on_characters() {
    for text in SAMPLES {
        let preview = Preview::parse(text);
        let looks = looks(&preview);
        let mut end = 0;
        for (range, _) in &looks {
            assert!(
                range.start >= end && range.start < range.end,
                "{text:?}: {looks:?}"
            );
            end = range.end;
        }
        let (hidden, replaced) = preview.hidden(None);
        let ranges = hidden.iter().chain(replaced.iter().map(|(r, _)| r));
        for range in ranges.chain(looks.iter().map(|(r, _)| r)) {
            assert!(text.get(range.clone()).is_some(), "{text:?}: {range:?}");
        }
    }
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

/// Pieces of Markdown that change what stands around them.
const SCRAPS: [&str; 34] = [
    "\n",
    "\n\n",
    " ",
    "    ",
    "a",
    "é",
    "**",
    "*",
    "`",
    "```\n",
    "```rust\n",
    "~~~\n",
    "# ",
    "> ",
    "- ",
    "1. ",
    "2. ",
    "- [ ] ",
    "| a | b |\n",
    "|---|---|\n",
    "| c |\n",
    "[",
    "]",
    "(cerbo:///1)",
    "{schema:Place}",
    "[[T]]",
    "<div>\n",
    "</div>\n",
    "<!--",
    "-->",
    "---\n",
    "===\n",
    "\n[a]: b\n",
    "![p](q)\n",
];

#[test]
fn an_edit_gives_the_preview_of_a_full_parse() {
    for seed in 1..=137u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut text = String::new();
        for _ in 0..40 {
            text.push_str(SCRAPS[dice.roll(SCRAPS.len())]);
        }
        let mut preview = Preview::parse(&text);
        for step in 0..60 {
            let old = text.clone();
            let place = |dice: &mut Dice, text: &str| {
                let at = dice.roll(text.len() + 1);
                (0..=at).rev().find(|i| text.is_char_boundary(*i)).unwrap()
            };
            let at = place(&mut dice, &text);
            if dice.roll(3) == 0 {
                let to = at + dice.roll(12).min(text.len() - at);
                let to = (to..=text.len())
                    .find(|i| text.is_char_boundary(*i))
                    .unwrap();
                text.replace_range(at..to, "");
            } else {
                text.insert_str(at, SCRAPS[dice.roll(SCRAPS.len())]);
            }
            preview.update(&old, &text, unchanged(&old, &text));
            let full = Preview::parse(&text);
            assert_eq!(
                preview, full,
                "seed {seed}, step {step}:\n{old:?}\nbecame\n{text:?}"
            );
        }
    }
}

#[test]
fn an_edit_keeps_the_blocks_it_does_not_touch() {
    let old = "# A\n\none\n\ntwo\n\nthree\n\nfour\n\nfive\n\nsix\n\nseven";
    let new = old.replace("three", "three!");
    let mut preview = Preview::parse(old);
    let ids = |p: &Preview| p.pieces.iter().map(|p| p.shown.id).collect::<Vec<_>>();
    let before = ids(&preview);
    preview.update(old, &new, unchanged(old, &new));
    let after = ids(&preview);
    let same = before.iter().zip(&after).filter(|(a, b)| a == b).count();
    assert_eq!((before.len(), after.len()), (8, 8));
    assert!(same >= 5, "{before:?} {after:?}");
}
