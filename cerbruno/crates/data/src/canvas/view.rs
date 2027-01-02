//! The toolbar and the board: dots, groups, edges, cards.

use cerbo_core::canvas::{Edge, Node, NodeType};
use cerbruno_shell::{
    Colors, How, MarkdownSpec, Shell, Target, Width, icons, toolbar_height, widgets,
};
use rune::{
    Color, Cursor, Cx, El, Icon, LineCap, Path, Shape, TextDecoration, TextStyle, Tx, canvas, col,
    el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, KitCx};

use super::board::{self, Curve, Rect, Side};
use super::camera::Camera;
use super::dialogs::{self, Ask};
use super::input::{self, Does, Grip};
use super::{Canvases, cards, discard, editing, object_of, save, state, state_mut};

/// The element of the board.
pub const KEY: &str = "data-canvas";

const DOTS: f64 = 24.0;
/// The side handles and the corners of a selected card.
const HANDLE: f32 = 10.0;
const CORNER: f32 = 9.0;
/// The longest label of an edge.
const LABEL: f32 = 256.0;

pub fn card_key(id: &str) -> String {
    format!("data-card-{id}")
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let d = state(s);
    let message = d.message.as_ref().map(|message| {
        // A path is one long word.
        let words = line(&k, message).wrap_anywhere().w_full();
        let words = col().child(words.color(k.c.text_base));
        row()
            .key("data-canvas-message")
            .role("status")
            .label(message.clone())
            .w_full()
            .px(16.0)
            .py(6.0)
            .gap(8.0)
            .center_y()
            // In a narrow window the buttons go below the words. How long those
            // are does not count, or they would push the buttons out.
            .flex_wrap()
            .fill(k.ext::<Colors>().accent)
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
            .child(words.grow(1.0).flex_basis(200.0).min_w(0.0))
            .children(choices(d, &k))
    });
    let board = match &d.unreadable {
        // A column, as a row would not wrap it.
        Some(why) => col().w_full().px(20.0).py(16.0).child(
            line(&k, why)
                .wrap_anywhere()
                .w_full()
                .role("alert")
                .label(why.clone())
                .color(k.ext::<Colors>().destructive),
        ),
        None => board(s, cx, &k),
    };
    col()
        .key("data-canvas-page")
        .w_full()
        // What the title above it leaves.
        .grow(1.0)
        .min_h(0.0)
        .fill(k.ext::<Colors>().editor)
        .on_key(input::on_key)
        .child(toolbar(s, &k))
        .children(message)
        .child(board)
}

/// What to do about a save that failed.
fn choices(d: &Canvases, k: &Kit) -> Vec<El> {
    if !d.failed || d.saving {
        return Vec::new();
    }
    let again = widgets::secondary("Try again").on_press(|s: &mut Shell| {
        save(s);
    });
    let discard = widgets::secondary("Discard")
        .help("Show the saved canvas, without the changes since")
        .on_press(|s: &mut Shell| discard(s));
    vec![
        again.build(k).key("data-canvas-again"),
        discard.build(k).key("data-canvas-discard"),
    ]
}

fn line(k: &Kit, words: &str) -> El {
    text(words.to_owned())
        .font(k.ty.ui)
        .color(k.c.text_muted)
        .wrap()
}

fn toolbar(s: &Shell, k: &Kit) -> El {
    let d = state(s);
    let narrow = s.width() == Width::Narrow;
    // All of them fit in the narrowest window: for fingers that is 360 points,
    // with nothing between the buttons.
    let (size, height, side, gap) = match (k.touch_controls(), narrow) {
        (true, true) => ([40.0, 44.0], toolbar_height(k), 8.0, 0.0),
        (true, false) => ([44.0, 44.0], toolbar_height(k), 12.0, 2.0),
        (false, true) => ([36.0, 36.0], 45.0, 8.0, 2.0),
        (false, false) => ([28.0, 28.0], 41.0, 12.0, 2.0),
    };
    let small = |icon: &'static Icon, label: &str, help: &str| {
        IconButton::new(icon)
            .variant(IconButtonVariant::Ghost)
            .size_px(size[0], size[1])
            .label(label.to_owned())
            .help(help.to_owned())
    };
    let bar = row()
        .key("data-canvas-toolbar")
        .role("toolbar")
        .label("Canvas")
        .w_full()
        // As high without the tools, so that the board stays where it is.
        .h(height)
        .px(side)
        .gap(gap)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .on_magnify(input::on_magnify_above);
    let line = |key: &'static str| {
        let line = el().key(key).w(1.0).h(20.0).fill(k.c.border_base);
        row().key(format!("{key}-space")).px(5.0).child(line)
    };
    let edits = editing(s).then(|| {
        let add = |icon, word: &str, label: &str, help: &str, ask: Ask| {
            let open = move |s: &mut Shell, tx: &mut Tx| dialogs::ask(s, ask.clone(), tx);
            if narrow {
                return small(icon, label, help).on_press(open).build(k).key(label);
            }
            Button::new(word)
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .icon(icon)
                .help(help)
                .on_press(open)
                .build(k)
                .label(label)
                .key(label)
        };
        [
            add(
                &icons::TYPE,
                "Text",
                "Add text",
                "Add a text card",
                Ask::NewText,
            ),
            add(
                &icons::FILE_PLUS,
                "Object",
                "Add object",
                "Add a card for a note or object",
                Ask::Object,
            ),
            add(
                &icons::LINK,
                "Link",
                "Add link",
                "Add a card for a web page",
                Ask::Link,
            ),
            line("after-adding"),
            small(
                &icons::PENCIL,
                "Edit",
                "Edit the selected text card or edge label",
            )
            .disabled(dialogs::editable(d).is_none())
            .on_press(|s: &mut Shell, tx: &mut Tx| dialogs::edit_selected(s, tx))
            .build(k)
            .key("Edit"),
            small(
                &icons::TRASH2,
                "Delete",
                "Delete the selected cards and edges (Delete)",
            )
            .disabled(d.selected.len() == 0)
            .on_press(|s: &mut Shell, _: &mut Tx| input::delete_selected(s))
            .build(k)
            .key("Delete"),
            line("after-editing"),
        ]
    });
    let views = [
        small(&icons::ZOOM_IN, "Zoom in", "Zoom in")
            .on_press(|s: &mut Shell, _: &mut Tx| input::zoom(s, 1.2)),
        small(&icons::ZOOM_OUT, "Zoom out", "Zoom out")
            .on_press(|s: &mut Shell, _: &mut Tx| input::zoom(s, 1.0 / 1.2)),
        small(&icons::MAXIMIZE, "Fit view", "Fit the board into view")
            .on_press(|s: &mut Shell, _: &mut Tx| state_mut(s).fit()),
    ];
    bar.children(edits.into_iter().flatten()).children(
        ["zoom-in", "zoom-out", "fit"]
            .into_iter()
            .zip(views)
            .map(|(key, button)| button.build(k).key(key)),
    )
}

fn board(s: &Shell, cx: &mut Cx<Shell>, k: &Kit) -> El {
    let d = state(s);
    let look = Look {
        k,
        dark: s.is_dark(),
        ground: k.c.bg_base,
        primary: k.c.bg_contrast,
        colors: *k.ext::<Colors>(),
    };
    let root = el()
        .key(KEY)
        .role("list")
        .label("Board")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .focusable(true)
        .no_focus_ring()
        .cursor(match d.does() {
            Some(Does::Pan) => Cursor::Grabbing,
            _ => Cursor::Grab,
        })
        .on_layout(|s: &mut Shell, [_, _, w, h]| {
            let d = state_mut(s);
            d.area = Some([f64::from(w), f64::from(h)]);
            d.fit_once();
        })
        .on_drag(input::on_drag)
        .on_wheel(input::on_wheel)
        .on_magnify(input::on_magnify);
    let (Some(_), Some([w, h])) = (&d.base, d.area) else {
        return root;
    };
    let layer = |shape: Shape, key: &'static str| {
        canvas(shape)
            .key(key)
            .absolute(0.0, 0.0)
            .size(w as f32, h as f32)
            .a11y_hidden()
            .inert()
    };
    let world = |key: &'static str| {
        el().key(key)
            .absolute(d.camera.x as f32, d.camera.y as f32)
            .size(1.0, 1.0)
            .origin(0.0, 0.0)
            .scale(d.camera.zoom as f32)
            .instant_changes()
    };
    let seen = {
        let from = d.camera.to_board([0.0, 0.0]);
        // Labels and handles stand out of their cards.
        let [x, y] = d.camera.to_board([w, h]);
        Rect::between([from[0] - 40.0, from[1] - 40.0], [x + 40.0, y + 40.0])
    };
    let is_seen = |node: &&Node| Rect::of(node).meets(seen);
    let groups = board::groups(&d.board).into_iter().filter(is_seen);
    let groups: Vec<_> = groups.map(|group| look.group(d, group)).collect();
    let cards = d.board.nodes.iter().filter(|n| !board::is_group(n));
    let mut shown: Vec<_> = d
        .board
        .edges
        .iter()
        .filter_map(|e| look.label(s, e))
        .collect();
    shown.extend(cards.filter(is_seen).map(|card| look.card(s, cx, card)));
    let empty = d.board.nodes.is_empty().then(|| {
        let words = if editing(s) {
            "An empty canvas. Add a text, an object or a link card from the toolbar."
        } else {
            "An empty canvas."
        };
        row()
            .key("empty")
            .pin(Some(0.0), Some(0.0), Some(0.0), None)
            .center()
            .px(20.0)
            .py(16.0)
            .child(line(k, words))
    });
    root.child(layer(dots(d.camera, [w, h], k.c.border_base), "dots"))
        .child(world("groups").children(groups))
        .child(layer(look.edges(d), "edges"))
        .child(world("cards").children(shown))
        .child(layer(look.drawing(d), "drawing"))
        .children(empty)
}

fn dots(camera: Camera, [w, h]: [f64; 2], color: Color) -> Shape {
    let mut step = DOTS * camera.zoom;
    // Far away there would be more dots than anyone can see.
    while step < 10.0 {
        step *= 2.0;
    }
    let size = camera.zoom.sqrt().clamp(0.8, 1.6) * 1.5;
    let starts = [camera.x.rem_euclid(step), camera.y.rem_euclid(step)];
    let along = |start: f64, end: f64| {
        let count = ((end - start) / step).floor().max(0.0) as u32;
        (0..=count).map(move |i| start + f64::from(i) * step)
    };
    let mut shape = Shape::new();
    for y in along(starts[1], h) {
        for x in along(starts[0], w) {
            // On whole points they all look the same.
            let [x, y] = [x.round(), y.round()];
            let dot = [x, y, size, size].map(|v| v as f32);
            shape = shape.rounded_rect(dot, size as f32 / 2.0, color);
        }
    }
    shape
}

fn point(at: [f64; 2]) -> [f32; 2] {
    at.map(|v| v as f32)
}

/// The colours the board is drawn with.
struct Look<'a> {
    k: &'a Kit,
    dark: bool,
    ground: Color,
    primary: Color,
    colors: Colors,
}

impl Look<'_> {
    fn colour(&self, stored: Option<&str>) -> Option<Color> {
        cards::colour(stored, self.dark)
    }

    fn at(&self, node: &Node) -> El {
        el().key(card_key(&node.id))
            .absolute(node.x as f32, node.y as f32)
            .size(node.width as f32, node.height as f32)
            .instant_changes()
            .role("listitem")
    }

    fn group(&self, d: &Canvases, group: &Node) -> El {
        let k = self.k;
        let colour = self.colour(group.color.as_deref());
        let tint = colour.map_or(k.c.border_base.alpha(0.18), |c| c.alpha(0.08 * c.a));
        let label = group.label.as_deref().unwrap_or_default();
        let chip = (!label.is_empty()).then(|| {
            row()
                .key("label")
                .absolute(0.0, -28.0)
                .max_w(group.width as f32)
                .px(7.0)
                .py(2.0)
                .radius(k.radius.md)
                .fill(self.colors.accent)
                .child(
                    text(label.to_owned())
                        .font(TextStyle::new(13.6, 600.0).lh(20.0))
                        .color(k.c.text_base)
                        .truncate(),
                )
        });
        let selected = d.selected.cards.contains(&group.id);
        let frame = el()
            .key("frame")
            .absolute(0.0, 0.0)
            .size(group.width as f32, group.height as f32)
            .radius(k.radius.md)
            .fill(tint)
            .border(2.0, colour.unwrap_or(k.c.border_base))
            .border_dash(6.0, 4.0);
        self.at(group)
            .label(format!("Group: {label}"))
            .a11y_selected(selected)
            .child(self.outlined(frame, selected))
            .children(chip)
            .children(selected.then(|| self.corners(group)))
    }

    fn outlined(&self, frame: El, selected: bool) -> El {
        if selected {
            frame.outline(2.0, 1.0, self.primary)
        } else {
            frame
        }
    }

    fn card(&self, s: &Shell, cx: &mut Cx<Shell>, card: &Node) -> El {
        let k = self.k;
        let d = state(s);
        let (name, content) = match card.node_type {
            NodeType::File => self.object(s, card),
            NodeType::Link => self.link(card),
            NodeType::Text | NodeType::Group => words(s, cx, d, card),
        };
        let colour = self.colour(card.color.as_deref());
        let selected = d.selected.cards.contains(&card.id);
        let frame = col()
            .key("frame")
            .absolute(0.0, 0.0)
            .size(card.width as f32, card.height as f32)
            .px(12.0)
            .py(8.0)
            .gap(5.0)
            .clip_soft(0.0)
            .radius(k.radius.md)
            .fill(colour.map_or(self.ground, |c| self.ground.mix(c.alpha(1.0), 0.1 * c.a)))
            .border(1.0, colour.unwrap_or(k.c.border_base))
            .child(content);
        let id = card.id.clone();
        let place = self
            .at(card)
            .label(name)
            .a11y_selected(selected)
            .on_hover_change(move |s: &mut Shell, over, _| {
                let hovered = &mut state_mut(s).hovered;
                if over {
                    *hovered = Some(id.clone());
                } else if hovered.as_ref() == Some(&id) {
                    *hovered = None;
                }
            })
            .child(self.outlined(frame, selected));
        if !editing(s) {
            return place;
        }
        place
            .cursor(Cursor::Default)
            .children(d.has_handles(card).then(|| self.handles(card)))
            .children(selected.then(|| self.corners(card)))
    }

    /// The four places where an edge starts.
    fn handles(&self, card: &Node) -> El {
        let size = [0.0, 0.0, card.width, card.height];
        let [x, y, w, h] = size;
        let card = Rect { x, y, w, h };
        let handle = |side: Side| {
            let [x, y] = point(card.side(side));
            el().key(side.name())
                .role("image")
                .label(format!("Connect from the {}", side.name()))
                .absolute(x - HANDLE / 2.0, y - HANDLE / 2.0)
                .size(HANDLE, HANDLE)
                .radius(HANDLE / 2.0)
                .fill(self.primary)
                .border(2.0, self.ground)
                .cursor(Cursor::Crosshair)
        };
        overlay("handles").children(Side::ALL.map(handle))
    }

    /// The corners that a selected card is resized with.
    fn corners(&self, card: &Node) -> El {
        let [w, h] = [card.width, card.height];
        let card = Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        };
        let corner = |grip: Grip| {
            let [x, y] = point(grip.of(card));
            el().key(grip.name())
                .role("image")
                .label(format!("Resize at the {}", grip.name()))
                .absolute(x - CORNER / 2.0, y - CORNER / 2.0)
                .size(CORNER, CORNER)
                .radius(2.0)
                .fill(self.primary)
                .border(1.0, self.ground)
                .cursor(if grip.x == grip.y {
                    Cursor::ResizeNwse
                } else {
                    Cursor::ResizeNesw
                })
        };
        overlay("corners").children(Grip::CORNERS.map(corner))
    }

    fn object(&self, s: &Shell, card: &Node) -> (String, El) {
        let k = self.k;
        let file = card.file.as_deref().unwrap_or_default();
        let uuid = object_of(s, Some(file));
        let entry = uuid.as_ref().and_then(|uuid| s.objects().entry(uuid));
        let Some(entry) = entry else {
            let why = match uuid {
                Some(_) => "This object is missing from the vault.".to_owned(),
                None if file.is_empty() => "Not an object of this vault: (empty)".to_owned(),
                None => format!("Not an object of this vault: {file}"),
            };
            let line = row()
                .w_full()
                .gap(6.0)
                .child(icon(&icons::CIRCLE_ALERT, 15.0).color(self.colors.destructive))
                .child(
                    text(why.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_muted)
                        .wrap_anywhere()
                        .min_w(0.0)
                        .shrink(),
                );
            return (format!("Object: {why}"), line);
        };
        let uuid = entry.uuid.clone();
        let title = s.objects().label(&uuid).to_owned();
        let open = format!("Open {title}");
        let to = uuid.clone();
        let link = row()
            .key("title")
            .role("link")
            .label(open.clone())
            .help(open)
            .max_w_full()
            .gap(6.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .child(icon(s.objects().icon(&uuid), 15.0).color(k.c.icon_muted))
            .child(
                text(title.clone())
                    .font(TextStyle::new(15.0, 600.0).lh(24.0))
                    .color(self.colors.link)
                    .truncate(),
            )
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                s.open(Target::object(&to), How::Push, tx);
            });
        let start = state(s).excerpts.get(&uuid).filter(|e| !e.is_empty());
        let start = start.map(|start| {
            text(start.clone())
                .font(TextStyle::new(13.6, 400.0).lh(20.0))
                .color(k.c.text_muted)
                .wrap()
                .w_full()
        });
        let content = col().w_full().gap(5.0).child(link).children(start);
        (format!("Object: {title}"), content)
    }

    fn link(&self, card: &Node) -> (String, El) {
        let k = self.k;
        let url = card.url.clone().unwrap_or_default();
        let host = cards::host(&url);
        let host = (!host.is_empty()).then(|| {
            row()
                .key("host")
                .gap(6.0)
                .center_y()
                .child(icon(&icons::GLOBE, 14.0).color(k.c.icon_muted))
                .child(
                    text(host.to_owned())
                        .font(TextStyle::new(12.8, 400.0).lh(18.0))
                        .color(k.c.text_muted)
                        .truncate(),
                )
        });
        let to = url.clone();
        let address = text(url.clone())
            .key("address")
            .role("link")
            .label(format!("Open {url}"))
            .help(format!("Open {url}"))
            .font(TextStyle::new(14.4, 400.0).lh(21.0))
            .color(self.colors.link)
            .wrap_anywhere()
            .max_w_full()
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                if let Err(why) = crate::open_address(s, &to, tx) {
                    state_mut(s).message = Some(why);
                }
            });
        let content = col().w_full().gap(5.0).children(host).child(address);
        (format!("Link: {url}"), content)
    }

    /// Where an edge runs, and whether it is selected.
    fn edges(&self, d: &Canvases) -> Shape {
        let zoom = d.camera.zoom as f32;
        let mut shape = Shape::new();
        for edge in &d.board.edges {
            let Some(curve) = Curve::of(&d.board, edge) else {
                continue;
            };
            let selected = d.selected.edges.contains(&edge.id);
            let (width, color) = if selected {
                (2.5, self.primary)
            } else {
                let own = self.colour(edge.color.as_deref());
                (1.75, own.unwrap_or(self.k.c.text_muted))
            };
            let points = curve.0.map(|p| point(d.camera.to_screen(p)));
            let size = 7.0 * width * zoom;
            let arrows = [
                edge.from_end.as_deref() == Some("arrow"),
                edge.to_end.as_deref() != Some("none"),
            ];
            shape = curve_line(shape, points, width * zoom, size, arrows, color);
        }
        shape
    }

    /// A new edge and the box to select with, while they are drawn.
    fn drawing(&self, d: &Canvases) -> Shape {
        let shape = Shape::new();
        match d.does() {
            Some(Does::Connect { from, side, to }) => {
                let Some(card) = board::node(&d.board, from) else {
                    return shape;
                };
                let end = input::target(&d.board, from, *to);
                let end = end.and_then(|(card, side)| {
                    let card = Rect::of(board::node(&d.board, &card)?);
                    Some((card.side(side), side))
                });
                let start = Rect::of(card).side(*side);
                let end = end.unwrap_or_else(|| {
                    let free = Rect::between(*to, *to);
                    (*to, board::facing(Rect::of(card), free).1)
                });
                let points = Curve::new((start, *side), end).0;
                let points = points.map(|p| point(d.camera.to_screen(p)));
                curve_line(shape, points, 1.75, 12.0, [false, true], self.primary)
            }
            Some(Does::Select { from, to }) => {
                let [from, to] = [*from, *to].map(|p| d.camera.to_screen(p));
                let Rect { x, y, w, h } = Rect::between(from, to);
                let [x, y, w, h] = [x, y, w, h].map(|v| v as f32);
                let mut shape = shape.rounded_rect([x, y, w, h], 0.0, self.primary.alpha(0.08));
                let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]];
                for side in corners.windows(2) {
                    shape = shape.line(side[0], side[1], 1.0, LineCap::Butt, self.primary);
                }
                shape
            }
            _ => shape,
        }
    }

    /// The label in the middle of an edge.
    fn label(&self, s: &Shell, edge: &Edge) -> Option<El> {
        let k = self.k;
        let d = state(s);
        let label = edge.label.as_deref().filter(|label| !label.is_empty())?;
        let [x, y] = point(Curve::of(&d.board, edge)?.at(0.5));
        let iri = board::label_iri(label, &d.prefixes);
        let selected = d.selected.edges.contains(&edge.id);
        let font = TextStyle::new(12.8, 400.0).lh(18.0);
        let words = text(label.to_owned()).truncate();
        let (words, border) = match iri {
            Some(_) => {
                let line = TextDecoration::underline(0..label.len()).dotted();
                let words = words
                    .font(k.ty.mono)
                    .color(self.primary)
                    .text_decoration(line.color(self.primary));
                (words, k.c.border_base.mix(self.primary, 0.5))
            }
            None => (words.font(font).color(k.c.text_base), k.c.border_base),
        };
        let chip = row()
            .key("chip")
            .max_w(LABEL)
            .px(7.0)
            .py(2.0)
            .radius(k.radius.md)
            .border(1.0, if selected { self.primary } else { border })
            .fill(self.ground)
            .child(words);
        let mut chip = chip
            .role("listitem")
            .label(label.to_owned())
            .a11y_selected(selected);
        if let Some(iri) = iri {
            chip = chip.help(iri);
        }
        if editing(s) {
            let (one, other) = (edge.id.clone(), edge.id.clone());
            chip = chip
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Shell, _: &mut Tx| {
                    state_mut(s).selected = board::Picked::edge(&one);
                })
                .on_double_press(move |s: &mut Shell, tx: &mut Tx| {
                    state_mut(s).selected = board::Picked::edge(&other);
                    dialogs::edit_selected(s, tx);
                });
        }
        // A box around the middle, as the width of the label is not known.
        let place = row()
            .key(format!("data-edge-{}", edge.id))
            .absolute(x - LABEL / 2.0, y - 12.0)
            .size(LABEL, 24.0)
            .center()
            .instant_changes()
            .child(chip);
        Some(place)
    }
}

fn overlay(key: &'static str) -> El {
    el().key(key).absolute(0.0, 0.0).size(1.0, 1.0)
}

/// A text card.
fn words(s: &Shell, cx: &mut Cx<Shell>, d: &Canvases, card: &Node) -> (String, El) {
    let words = card.text.as_deref().unwrap_or_default();
    let spec = MarkdownSpec {
        key: &format!("data-text-{}", card.id),
        text: words,
        from: d.uuid.as_deref(),
        tasks: false,
    };
    let shown = (s.services().markdown)(s, &spec, cx);
    let name = words.lines().next().unwrap_or_default();
    (format!("Text: {name}"), col().w_full().child(shown))
}

/// A curve in points on screen, with an arrow of this size at its start and at
/// its end when it has them.
fn curve_line(
    shape: Shape,
    [a, b, c, d]: [[f32; 2]; 4],
    width: f32,
    size: f32,
    [at_start, at_end]: [bool; 2],
    color: Color,
) -> Shape {
    let path = Path::new().move_to(a).cubic_to(b, c, d);
    let mut shape = shape.stroke_path(&path, width, LineCap::Butt, color);
    for (tip, from) in [at_start.then_some((a, b)), at_end.then_some((d, c))]
        .into_iter()
        .flatten()
    {
        let (dx, dy) = (tip[0] - from[0], tip[1] - from[1]);
        let length = dx.hypot(dy).max(0.001);
        let (dx, dy) = (dx / length * size, dy / length * size);
        let foot = [tip[0] - dx, tip[1] - dy];
        let half = [-dy / 2.0, dx / 2.0];
        let points = vec![
            tip,
            [foot[0] + half[0], foot[1] + half[1]],
            [foot[0] - half[0], foot[1] - half[1]],
        ];
        shape = shape.fill(points, color);
    }
    shape
}
