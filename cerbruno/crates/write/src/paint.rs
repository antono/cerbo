//! What the text field draws for each block of the page. Made once per block
//! and kept until the block, the theme or the objects change, so a key makes
//! only the block it changes again.

use std::ops::Range;

use rune::{Color, DecorationStyle, LineFill, Span, TextDecoration};
use rune_kit::Kit;
use rune_kit::syntax::Syntax;

use crate::links::State;
use crate::preview::{self, Block, Look, Shown};

pub const BODY: f32 = 15.0;
pub const LINE: f32 = 24.0;
const MONO: f32 = 13.0;
const HEADINGS: [f32; 6] = [24.0, 21.0, 18.0, BODY, BODY, BODY];

/// The colour of a range of code, counted from the start of its block.
pub type Tint = (Range<usize>, Syntax);

/// The decorations of one block, counted from its start.
#[derive(Debug, Default)]
pub struct Painted {
    pub spans: Vec<Span>,
    strikes: Vec<(usize, usize)>,
    fills: Vec<LineFill>,
    lines: Vec<(Range<usize>, Color, DecorationStyle)>,
}

/// The decorations of the whole page.
#[derive(Default)]
pub struct Page {
    pub spans: Vec<Span>,
    pub strikes: Vec<(usize, usize, Option<Color>)>,
    pub fills: Vec<LineFill>,
    pub lines: Vec<TextDecoration>,
}

impl Page {
    pub fn add(&mut self, painted: &Painted, at: usize) {
        let by = at as u32;
        self.spans.extend(painted.spans.iter().map(|s| Span {
            start: s.start + by,
            end: s.end + by,
            ..s.clone()
        }));
        let strikes = painted.strikes.iter();
        self.strikes
            .extend(strikes.map(|(a, b)| (a + at, b + at, None)));
        self.fills.extend(painted.fills.iter().map(|f| LineFill {
            start: f.start + by,
            end: f.end + by,
            ..*f
        }));
        let lines = painted.lines.iter();
        self.lines.extend(lines.map(|(range, color, style)| {
            TextDecoration::underline(preview::shift(range, at))
                .color(*color)
                .style(*style)
        }));
    }
}

/// `state` says what each link of the block leads to.
pub fn paint(
    shown: &Shown,
    tints: &[Tint],
    k: &Kit,
    state: impl Fn(&preview::Aim) -> State,
) -> Painted {
    let mut out = Painted::default();
    let links: Vec<(Range<usize>, State)> = shown
        .links
        .iter()
        .map(|l| (l.text.clone(), state(&l.aim)))
        .collect();
    for (range, look) in &shown.looks {
        let link = links
            .iter()
            .find(|(text, _)| text.start <= range.start && range.end <= text.end)
            .filter(|_| look.has(preview::LINK));
        let span = span(range, *look, link.map(|(_, s)| s), k);
        if look.has(preview::MONO) && !look.has(preview::SYNTAX) {
            cut(&span, tints, k, &mut out.spans);
        } else {
            out.spans.push(span);
        }
        if look.has(preview::STRIKE) {
            out.strikes.push((range.start, range.end));
        }
    }
    for (range, state) in &links {
        if let Some((color, style)) = state.underline(k) {
            out.lines.push((range.clone(), color, style));
        }
    }
    for (range, block) in &shown.blocks {
        let fill = LineFill::new(range.start, range.end);
        out.fills.push(match block {
            Block::Code => fill.bg(k.c.layer_02).outset(10.0, 4.0),
            Block::Quote => fill.left_bar(3.0, k.c.border_base).outset(14.0, 0.0),
        });
    }
    out
}

/// `span` of code cut where its colour changes.
fn cut(span: &Span, tints: &[Tint], k: &Kit, out: &mut Vec<Span>) {
    let (start, end) = (span.start as usize, span.end as usize);
    let first = tints.partition_point(|(r, _)| r.end <= start);
    let mut at = start;
    let mut push = |from: usize, to: usize, tint: Option<Syntax>| {
        if from < to {
            let mut part = Span {
                start: from as u32,
                end: to as u32,
                ..span.clone()
            };
            if let Some(color) = tint.and_then(|t| tint_color(t, k)) {
                part.color = Some(color);
            }
            part.italic |= tint == Some(Syntax::Comment);
            out.push(part);
        }
    };
    for (range, tint) in tints[first..].iter().take_while(|(r, _)| r.start < end) {
        let from = range.start.max(at);
        push(at, from, None);
        push(from, range.end.min(end), Some(*tint));
        at = range.end.min(end).max(at);
    }
    push(at, end, None);
}

pub fn span(range: &Range<usize>, look: Look, link: Option<&State>, k: &Kit) -> Span {
    let mut span = Span::new(range.start, range.end);
    if look.heading > 0 {
        span = span.size(HEADINGS[look.heading as usize - 1]).bold();
    }
    if look.has(preview::STRONG) {
        span = span.bold();
    }
    if look.has(preview::EMPHASIS) {
        span = span.italic();
    }
    if look.has(preview::MONO | preview::CODE) {
        span = span.mono();
        if look.heading == 0 {
            span = span.size(MONO);
        }
    }
    if look.has(preview::CODE) {
        span = span.bg(k.c.layer_02, 2.0);
    }
    if look.has(preview::QUOTED) {
        span = span.color(k.c.text_muted);
    }
    if let Some(color) = link.and_then(|state| state.color(k)) {
        span = span.color(color);
    }
    if look.has(preview::SYNTAX) {
        span = span.color(k.c.text_faint);
    }
    span
}

/// The colours of code in the old app; `None` is the colour of the text.
fn tint_color(tint: Syntax, k: &Kit) -> Option<Color> {
    let (light, dark) = match tint {
        Syntax::Keyword => (0x7c4dff, 0xc792ea),
        Syntax::String | Syntax::Inserted => (0x91b859, 0xc3e88d),
        Syntax::Number | Syntax::Regex => (0xf76d47, 0xf78c6c),
        Syntax::Function => (0x6182b8, 0x82aaff),
        Syntax::Type => (0xb17d00, 0xffcb6b),
        Syntax::Property | Syntax::Deleted => (0xe53935, 0xf07178),
        Syntax::Operator => (0x39adb5, 0x89ddff),
        Syntax::Attribute => (0xab7967, 0xab7967),
        Syntax::Comment | Syntax::Punctuation => return Some(k.c.text_muted),
        _ => return None,
    };
    Some(Color::srgb(if k.dark { dark } else { light }))
}
