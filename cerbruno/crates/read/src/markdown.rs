//! Drawing Markdown with Cerbo's links, mentions, pictures and diagrams: the
//! reading mode, and every text that other features show.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::LazyLock;

use cerbruno_shell::{MarkdownSpec, Shell};
use regex::Regex;
use rune::text::{InlineAlign, InlineBox, LinkPaint};
use rune::text::{TextDecoration, advance};
use rune::{Color, Cursor, Cx, El, Image, Span, TextStyle, Tx, col, el, row, text};
use rune_kit::{
    ImageFrame, InlineBlockKind, InlineBoxItem, InlineDecorations, InlineTextCtx, InputEdit,
    InputTransform, Kit, KitCx, Markdown, MarkdownRenderers, MarkdownStyle, MissingImage,
    TableHeaderCell, mermaid,
};

use crate::Read;
use crate::address::{Address, shown};
use crate::known::{self, Kind, Known, NOT_DOWNLOADED, known};
use crate::look::{Look, SMALL, look};
use crate::sorting::{self, Order};
use crate::syntax::{InLine, MENTION_MARK, PICTURE_MARK, Parsed, Table};
use crate::{links, preview, zoom};

static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"{MENTION_MARK}\[([^\[\]]+)\]\{{([^{{}}]+)\}}");
    Regex::new(&pattern).expect("a valid pattern")
});

static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"{PICTURE_MARK}(\d+){PICTURE_MARK}");
    Regex::new(&pattern).expect("a valid pattern")
});

/// The order of the tables of one text, by block and place in it.
#[derive(Default)]
pub struct Orders {
    /// The text they are for: another one starts without any.
    text: String,
    tables: HashMap<(usize, usize), Order>,
}

impl Orders {
    fn of(&self, text: &str, block: usize, nth: usize) -> Option<Order> {
        let order = self.tables.get(&(block, nth))?;
        (self.text == text).then_some(*order)
    }

    fn click(&mut self, text: &str, block: usize, nth: usize, column: usize) {
        if self.text != text {
            text.clone_into(&mut self.text);
            self.tables.clear();
        }
        let before = self.tables.get(&(block, nth)).copied();
        let order = Order::after_click(before, column);
        self.tables.insert((block, nth), order);
    }
}

pub fn service(s: &Shell, spec: &MarkdownSpec, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let width = cx.layout_size(spec.key).map(|[width, _]| width);
    let look = look(&k, SMALL);
    let (markdown, _) = document(s, spec, &look, width, &k);
    markdown.build(&k)
}

/// The text of `spec` ready to build, `width` wide.
pub fn document(
    s: &Shell,
    spec: &MarkdownSpec,
    look: &Look,
    width: Option<f32>,
    k: &Kit,
) -> (Markdown, Rc<Parsed>) {
    let read = s.get::<Read>();
    let known = known(s).clone();
    let parsed = read.texts.borrow_mut().read(spec.key, spec.text);
    let from: Option<Rc<str>> = spec.from.map(Rc::from);
    let state = hash((known.revision, k.dark, spec.from));
    let pictures: Rc<Pictures> = Rc::new(pictures(s, &parsed, spec.from));
    let in_line = in_line(&known, &parsed, &pictures, from.clone(), width, look);
    let drawn = parsed
        .in_line
        .iter()
        .map(|p| pictures.size(&known, &p.address));
    let in_line_key = hash((state, width.map(f32::to_bits), drawn.collect::<Vec<_>>()));

    let orders = read.orders.get(spec.key);
    let order = |t: &Table| orders?.of(spec.text, t.block, t.nth);
    let sorted: HashMap<(usize, usize), Order> = parsed
        .tables
        .iter()
        .filter_map(|t| Some(((t.block, t.nth), order(t)?)))
        .collect();
    let edits = sorting::edits(&parsed, order);
    let edits_key = hash((spec.text, &edits, state));
    let blocks = parsed.blocks.iter().map(|b| (b.at, b.key()));

    let mut style = look.style.clone();
    if let Some(width) = width {
        style = style.text_width(width);
    }
    let mut markdown = Markdown::new(spec.text)
        .key(spec.key)
        .style(style)
        .selectable(true)
        .scroll_wide(true)
        .html_as_text(true)
        .block_keys(blocks)
        .input_transform(
            InputTransform::new(move |_| {
                let edit = |(range, with): &(_, String)| InputEdit::new(Clone::clone(range), with);
                edits.iter().map(edit).collect()
            })
            .key(edits_key),
        )
        .renderers(read.renderers.clone())
        .on_inline_text(boxes(mentions(&known, look), in_line))
        .on_inline_text_key(in_line_key)
        .missing_image(MissingImage::AltText)
        .link_style(link_look(&known, look))
        .link_help(link_help(&known))
        .link_help_key(state)
        .table_header_cell(header_cell(spec.key, &parsed, sorted.clone(), k))
        .table_frame_key((
            state,
            sorted.iter().map(|(t, o)| (*t, *o)).collect::<Vec<_>>(),
        ));
    markdown = with_pictures(markdown, &known, pictures, from.clone(), look);
    markdown = markdown
        .on_link_tx(move |s: &mut Shell, href, tx| links::follow(s, href, from.as_deref(), tx))
        .on_link_key(spec.from);
    markdown = match spec.tasks {
        true => markdown.on_task_tx(|s: &mut Shell, _, at, done, tx| {
            preview::toggle(s, at, done, tx);
        }),
        false => markdown.tasks_read_only(),
    };
    (markdown, parsed)
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

// Links.

/// An attachment whose bytes are still on the LFS server.
fn is_missing(known: &Known, href: &str) -> bool {
    let attachment = known.attachment_at(&known.address(href));
    attachment.is_some_and(|a| a.not_downloaded)
}

fn link_look(known: &Rc<Known>, look: &Look) -> impl Fn(&str) -> Option<(Span, LinkPaint)> + use<> {
    let known = known.clone();
    let (broken, muted) = (look.broken, look.muted);
    move |href| {
        let marked = |color: Color| {
            let line = TextDecoration::underline(0..0).dashed().color(color);
            (
                Span::new(0, 0).color(color).underline(color.alpha(0.5)),
                LinkPaint::new().color(color).decoration(line),
            )
        };
        match known.address(href) {
            Address::Object(uuid) if !known.has_object(&uuid) => Some(marked(broken)),
            _ if is_missing(&known, href) => Some(marked(muted)),
            _ => None,
        }
    }
}

fn link_help(known: &Rc<Known>) -> impl Fn(&str) -> Option<String> + use<> {
    let known = known.clone();
    move |href| match is_missing(&known, href) {
        true => Some(NOT_DOWNLOADED.to_owned()),
        false => shown(href).map(str::to_owned),
    }
}

// Mentions.

fn mentions(known: &Rc<Known>, look: &Look) -> impl Fn(&InlineTextCtx, &str) -> Boxes + use<> {
    let known = known.clone();
    let (link, broken, ink) = (look.link, look.broken, look.text);
    move |ctx, text| {
        let mut found = Boxes::new();
        if !text.contains(MENTION_MARK) {
            return found;
        }
        for mention in MENTION.captures_iter(text) {
            let whole = mention.get(0).expect("the whole match").range();
            let (label, written) = (&mention[1], &mention[2]);
            let kind = known.kind(written);
            let child = mention_box(label, written, &kind, ctx.font(), [link, broken, ink]);
            let width = advance(label, ctx.font()) + 2.0 * MENTION_PAD;
            let line = ctx.font().line_height;
            let slot = InlineBox::new(width, line).align(InlineAlign::TextCenter);
            found.push(InlineBoxItem::replace(whole, slot, child).a11y_exclude_replaced(true));
        }
        found
    }
}

const MENTION_PAD: f32 = 2.5;

fn mention_box(
    label: &str,
    written: &str,
    kind: &Kind,
    font: TextStyle,
    [link, broken, ink]: [Color; 3],
) -> El {
    let whole = 0..label.len();
    let (color, line, help) = match kind {
        Kind::Known(iri) => (
            link,
            TextDecoration::underline(whole).dotted(),
            format!("{written}\n{iri}"),
        ),
        Kind::Unknown(prefix) => (
            broken,
            TextDecoration::underline(whole).wavy(),
            format!("{written}\nUnknown prefix \"{prefix}\" in this vault"),
        ),
        Kind::Unread => (
            link,
            TextDecoration::underline(whole).dotted(),
            written.to_owned(),
        ),
    };
    let tint = if matches!(kind, Kind::Unknown(_)) {
        0.10
    } else {
        0.12
    };
    row()
        .h_full()
        .center_y()
        .cursor(Cursor::Help)
        .help(help)
        .child(
            row()
                .px(MENTION_PAD)
                .radius(3.0)
                .fill(color.alpha(tint))
                .child(
                    text(label.to_owned())
                        .font(font)
                        .color(ink)
                        .nowrap()
                        .text_decoration(line.color(color)),
                ),
        )
}

// Pictures and diagrams.

/// The pictures of a text that are known, by where they are.
struct Pictures(HashMap<Address, Image>);

fn pictures(s: &Shell, parsed: &Parsed, from: Option<&str>) -> Pictures {
    let known = known(s);
    let picture = |src: &String| {
        let address = known.address(src);
        let picture = known::picture(s, &address, from)?;
        Some((address, picture))
    };
    Pictures(parsed.pictures.iter().filter_map(picture).collect())
}

impl Pictures {
    fn get(&self, known: &Known, src: &str) -> Option<&Image> {
        self.0.get(&known.address(src))
    }

    /// In whole points; `None` while it is not read or when it is broken.
    fn size(&self, known: &Known, src: &str) -> Option<[u32; 2]> {
        let image = self.get(known, src).filter(|i| i.error().is_none())?;
        image.intrinsic_size().map(|size| size.map(|n| n as u32))
    }
}

/// Fills the window with a picture that has no link around it.
fn zoom_in(el: El, image: &Image, name: &str, file: Option<PathBuf>) -> El {
    let (image, name) = (image.clone(), name.to_owned());
    el.cursor(Cursor::ZoomIn)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            zoom::open_image(s, image.clone(), file.clone(), &name, tx);
        })
}

fn named(words: &str) -> &str {
    if words.is_empty() { "Picture" } else { words }
}

fn with_pictures(
    markdown: Markdown,
    known: &Rc<Known>,
    all: Rc<Pictures>,
    from: Option<Rc<str>>,
    look: &Look,
) -> Markdown {
    let (in_vault, words, files) = (known.clone(), known.clone(), known.clone());
    let (muted, font) = (look.muted, look.style.body_text_style());
    markdown
        .images(move |src| all.get(&in_vault, src).cloned())
        .image_fallback(move |src, alt| {
            let words = missing(&words, src, alt)?;
            Some(placeholder(&words, font, muted))
        })
        .image_frame(move |el, frame: &ImageFrame| {
            let name = named(frame.alt);
            let file = files.picture_file(&files.address(frame.src), from.as_deref());
            zoom_in(el.label(name), frame.image, name, file)
        })
}

/// What to say in the place of a picture whose bytes are not here.
fn missing(known: &Known, src: &str, alt: &str) -> Option<String> {
    let attachment = known.attachment_at(&known.address(src));
    let attachment = attachment.filter(|a| a.not_downloaded)?;
    let name = if alt.is_empty() {
        &attachment.title
    } else {
        alt
    };
    Some(known::not_downloaded(name))
}

/// What stands in a line in the place of its marks.
type Boxes = Vec<InlineBoxItem>;

fn boxes(
    mentions: impl Fn(&InlineTextCtx, &str) -> Boxes,
    pictures: impl Fn(&InlineTextCtx, &str) -> Boxes,
) -> impl Fn(&InlineTextCtx, &str) -> InlineDecorations {
    move |ctx, text| {
        let mut found = InlineDecorations::new();
        let mut all = mentions(ctx, text);
        all.extend(pictures(ctx, text));
        for item in all {
            found.push_inline_box(item);
        }
        if ctx.kind() == InlineBlockKind::TableHeader && !text.is_empty() {
            let room = InlineBox::new(SORT_ROOM, 1.0).keep_with_prev(true);
            found.push_inline_box(InlineBoxItem::at(text.len(), room, el()));
        }
        found
    }
}

/// The pictures that stand in a line, no wider than the text.
fn in_line(
    known: &Rc<Known>,
    parsed: &Rc<Parsed>,
    all: &Rc<Pictures>,
    from: Option<Rc<str>>,
    width: Option<f32>,
    look: &Look,
) -> impl Fn(&InlineTextCtx, &str) -> Boxes + use<> {
    let (known, parsed, all) = (known.clone(), parsed.clone(), all.clone());
    let (muted, link) = (look.muted, look.link);
    move |ctx, text| {
        let marks = PICTURE.captures_iter(text).filter_map(|mark| {
            let number: usize = mark[1].parse().ok()?;
            let range = mark.get(0).expect("the whole match").range();
            Some((range, parsed.in_line.get(number)?))
        });
        let item = |(range, picture): (Range<usize>, &InLine)| {
            let InLine {
                address,
                words,
                link: target,
            } = picture;
            let font = ctx.font();
            let (child, size) = match (all.get(&known, address), all.size(&known, address)) {
                (Some(image), Some(size)) => {
                    let [w, h] = size.map(|n| n.max(1) as f32);
                    let scale = (width.unwrap_or(w) / w).min(1.0);
                    let child = el().size(w * scale, h * scale).pixels(image.pixels());
                    let child = match target {
                        Some(_) => child,
                        None => {
                            let file = known.picture_file(&known.address(address), from.as_deref());
                            zoom_in(child, image, named(words), file)
                        }
                    };
                    (
                        child.role("image").label(named(words)),
                        [w * scale, h * scale],
                    )
                }
                _ => {
                    let missing = missing(&known, address, words);
                    let color = if target.is_some() { link } else { muted };
                    let words = missing.unwrap_or_else(|| named(words).to_owned());
                    let size = [advance(&words, font), font.line_height];
                    (text_of(words, font, color), size)
                }
            };
            let child = match target {
                Some(target) => linked(child, target, from.clone()),
                None => child,
            };
            let slot = InlineBox::new(size[0], size[1]).align(InlineAlign::TextCenter);
            InlineBoxItem::replace(range, slot, child).a11y_exclude_replaced(true)
        };
        marks.map(item).collect()
    }
}

fn text_of(words: String, font: TextStyle, color: Color) -> El {
    text(words).font(font.italic()).color(color).nowrap()
}

fn linked(child: El, target: &str, from: Option<Rc<str>>) -> El {
    let help = shown(target).map(str::to_owned);
    let target = target.to_owned();
    let link = row()
        .role("link")
        .label(target.clone())
        .cursor(Cursor::Pointer)
        .child(child)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            links::follow(s, &target, from.as_deref(), tx);
        });
    match help {
        Some(help) => link.help(help),
        None => link,
    }
}

/// In the place of a picture that is not downloaded.
fn placeholder(words: &str, font: TextStyle, muted: Color) -> El {
    let font = TextStyle {
        size: font.size * 0.9,
        ..font
    };
    row()
        .px(12.0)
        .py(6.0)
        .radius(6.0)
        .border(1.0, muted.alpha(0.6))
        .border_dash(4.0, 3.0)
        .cursor(Cursor::Help)
        .help(NOT_DOWNLOADED)
        .child(text(words.to_owned()).font(font.italic()).color(muted))
}

/// One for the whole window: a new one each time would draw all diagrams anew.
pub fn renderers() -> MarkdownRenderers {
    MarkdownRenderers::new().with_diagram(|source, ctx| {
        if ctx.open {
            return None;
        }
        Some(match mermaid::try_render(source, ctx.style) {
            Ok(diagram) => {
                let source = source.to_owned();
                diagram
                    .cursor(Cursor::ZoomIn)
                    .on_press(move |s: &mut Shell, tx: &mut Tx| {
                        zoom::open_diagram(s, source.clone(), tx);
                    })
            }
            Err(e) => broken_diagram(source, &e.to_string(), ctx.style, ctx.ink),
        })
    })
}

fn broken_diagram(source: &str, why: &str, style: &MarkdownStyle, ink: Color) -> El {
    let font = style.body_text_style();
    // No kit is at hand here. One sees this blue in both themes.
    let selection = Color::srgb(0x3b82f6).alpha(0.4);
    col()
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(6.0)
        .border(1.0, Color::srgb(0xdc2626))
        .child(
            text(format!("Mermaid: {why}"))
                .font(font)
                .color(Color::srgb(0xdc2626))
                .wrap()
                .w_full(),
        )
        .child(
            text(source.trim_end().to_owned())
                .font(font.mono())
                .color(ink)
                .selectable(true)
                .selection_color(selection),
        )
}

// Tables.

/// Kept free after the words of a header, beside the mark in the padding.
const SORT_ROOM: f32 = 6.0;

fn header_cell(
    key: &str,
    parsed: &Rc<Parsed>,
    orders: HashMap<(usize, usize), Order>,
    k: &Kit,
) -> impl Fn(El, &TableHeaderCell) -> El + use<> {
    let (key, parsed): (Rc<str>, _) = (key.into(), parsed.clone());
    let (faint, ink) = (k.c.text_faint, k.c.text_base);
    let font = k.ty.text_small;
    move |cell, header| {
        let (key, nth, column) = (key.clone(), header.sub_index, header.column);
        let Some(block) = parsed.block_of(header.key) else {
            return cell;
        };
        let order = orders.get(&(block, nth)).filter(|o| o.column == column);
        let (mark, name, color) = match order {
            None => ("↕", "", faint),
            Some(order) if order.descending => ("↓", ", descending", ink),
            Some(_) => ("↑", ", ascending", ink),
        };
        // In the padding: which mark it is does not change the columns.
        let mark = row()
            .pin(None, Some(0.0), Some(5.0), Some(0.0))
            .center_y()
            .child(text(mark).font(font).color(color))
            .a11y_hidden();
        cell.cursor(Cursor::Pointer)
            .role("button")
            .label(format!("Sort by {}{name}", header.title))
            .focusable(true)
            .child(mark)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                if tx.press_clicks() > 1 {
                    // Two quick clicks sort twice, and select no word.
                    tx.clear_text_selection();
                }
                sort(s, &key, block, nth, column);
            })
    }
}

fn sort(s: &mut Shell, key: &str, block: usize, nth: usize, column: usize) {
    let read = s.get_mut::<Read>();
    if let Some(parsed) = read.texts.get_mut().get(key).cloned() {
        let orders = read.orders.entry(key.to_owned()).or_default();
        orders.click(&parsed.text, block, nth, column);
    }
}
