//! A passage of a note or of the chat goes to the agent, with a comment if the
//! person has one: the bubble over a selection, the menu of the chat and the
//! dialog.

use cerbruno_shell::{ChatItem, Colors, Shell, icons, widgets};
use rune::{
    Cx, El, Icon, PointerButton, PointerEvent, PointerPress, ScrollSpec, TextEdit, Tx, auto_grow,
    col, icon, row, text, text_input,
};
use rune_kit::{Button, ButtonVariant, IconButtonVariant, Kit, KitCx, MenuItem, context_menu};

use crate::chat::Chat;
use crate::field;
use crate::message::{self, CHAT};
use crate::ui::{Comment, Panel, panel, quiet, tool};

const INPUT: &str = "agent-comment-field";
const BUBBLE: [f32; 2] = [104.0, 28.0];
/// The handles of a selection made with a finger hang this far below it.
const HANDLES: f32 = 28.0;

/// What a right click offers.
pub struct Menu {
    at: PointerPress,
    passage: Option<ChatItem>,
    /// The open page, for a click in it.
    page: Option<ChatItem>,
}

/// The passage that is selected now: in the chat, in the page that is read, or
/// in the one that is written.
pub fn passage(s: &Shell, tx: &Tx) -> Option<ChatItem> {
    let quote = |item: &ChatItem| item.quote.as_ref().is_some_and(|q| !q.trim().is_empty());
    let written = s.facts().selection.clone();
    marked(s, tx).or(written).filter(quote)
}

/// The passage of a text that nobody can write in.
fn marked(s: &Shell, tx: &Tx) -> Option<ChatItem> {
    let selection = tx.text_selection()?;
    let path = selection.texts().first()?.path();
    let within = |key: &str| path.split('/').any(|part| part == key);
    let of = if within("agent-feed") {
        ChatItem {
            title: CHAT.to_owned(),
            ..ChatItem::default()
        }
    } else {
        page(s).filter(|_| within("main"))?
    };
    let quote = Some(selection.text().trim().to_owned());
    Some(ChatItem { quote, ..of })
}

fn page(s: &Shell) -> Option<ChatItem> {
    let uuid = s.doc_for(s.target())?.uuid();
    Some(ChatItem {
        uuid: Some(uuid.to_owned()),
        title: s.objects().label(uuid).to_owned(),
        ..ChatItem::default()
    })
}

/// Put `item` beside the message and let the person write.
pub fn add(s: &mut Shell, item: &ChatItem, tx: &mut Tx) {
    let Some(item) = message::context_of(item) else {
        return;
    };
    message::add_context(&mut s.get_mut::<Chat>().composer.context, item);
    s.show_tab(Some("agent"));
    tx.focus_when_shown(field::FIELD, false);
}

/// Ask what the person has to say about `item`.
pub fn ask(s: &mut Shell, item: ChatItem, tx: &mut Tx) {
    if item.quote.as_ref().is_none_or(|q| q.trim().is_empty()) {
        return;
    }
    s.close_dialogs(tx);
    let panel = panel(s);
    panel.menu = None;
    panel.comment = Some(Comment {
        item,
        edit: TextEdit::default(),
    });
    s.modal(true);
    tx.focus_when_shown(INPUT, false);
}

pub fn close(s: &mut Shell) {
    if panel(s).comment.take().is_some() {
        s.modal(false);
    }
}

fn accept(s: &mut Shell, tx: &mut Tx) {
    let Some(comment) = &panel(s).comment else {
        return;
    };
    let words = comment.edit.text.trim();
    if words.is_empty() {
        return;
    }
    let item = ChatItem {
        comment: Some(words.to_owned()),
        ..comment.item.clone()
    };
    close(s);
    add(s, &item, tx);
}

// ── The bubble ───────────────────────────────────────────────────────────────

/// What is drawn over the whole window.
pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let panel = s.get::<Panel>();
    if let Some(comment) = &panel.comment {
        dialog(comment, &cx.kit(), layer);
    } else if let Some(menu) = &panel.menu {
        self::menu(menu, &cx.kit(), layer);
    } else if !s.dialog_open() {
        layer.extend(bubble(s, cx));
    }
}

fn bubble(s: &Shell, cx: &mut Cx<Shell>) -> Option<El> {
    let panel = s.get::<Panel>();
    let item = panel.passage.clone().filter(|_| panel.settled)?;
    let place = if item.uuid.is_none() {
        "agent-feed"
    } else {
        "main"
    };
    let k = cx.kit();
    let fingers = k.touch_controls();
    let rects = cx.selection_rects();
    let near = if fingers { rects.last() } else { rects.first() };
    let [x, y, w, h] = match near {
        Some(near) => *near,
        None => cx.field_selection_bounds(place)?,
    };
    // It leaves with the passage when that scrolls away.
    let [_, top, _, height] = cx.layout(place)?;
    if y + h < top || y > top + height {
        return None;
    }
    // The layer starts below the bars of a phone, the window above them.
    let [bar, _, _, side] = cx.safe_area();
    let (x, y) = (x - side, y - bar);
    let (width, height) = widgets::room(cx);
    let high = widgets::target(&k, BUBBLE[1]);
    let wide = if fingers { 2.0 * BUBBLE[0] } else { BUBBLE[0] };
    let left = (x + w / 2.0 - wide / 2.0).clamp(4.0, (width - wide - 4.0).max(4.0));
    let above = y - high - 8.0;
    let at = if fingers {
        // The phone shows its own menu above the passage.
        let below = y + h + HANDLES;
        if below + high + 4.0 <= height {
            below
        } else {
            above.max(4.0)
        }
    } else if above < 4.0 {
        y + h + 8.0
    } else {
        above
    };
    let added = item.clone();
    let comment = offer("Comment", &icons::MESSAGE_SQUARE_QUOTE, high, &k)
        .key("agent-bubble")
        .on_press(move |s: &mut Shell, tx: &mut Tx| ask(s, item.clone(), tx));
    if !fingers {
        return Some(comment.absolute(left, at));
    }
    // A mouse has this in the menu of a right click.
    let add = offer("Add to chat", &icons::MESSAGE_SQUARE_PLUS, high, &k)
        .key("agent-bubble-add")
        .on_press(move |s: &mut Shell, tx: &mut Tx| add(s, &added, tx));
    Some(row().absolute(left, at).child(add).child(comment))
}

fn offer(label: &'static str, mark: &'static Icon, high: f32, k: &Kit) -> El {
    row()
        .role("button")
        .label(label)
        .size(BUBBLE[0], high)
        .center()
        .gap(6.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .fill(k.c.surface_raised)
        .hover_fill(k.c.hover)
        .keeps_text_selection()
        // It belongs to the sheet with the chat too, which is modal.
        .modal_exempt(true)
        .child(icon(mark, 14.0).color(k.c.icon_muted).a11y_hidden())
        .child(
            text(label)
                .font(k.ty.small_medium)
                .color(k.c.text_base)
                .a11y_hidden(),
        )
}

// ── The menu ─────────────────────────────────────────────────────────────────

/// Fills the element it is in and hears each right click there. It takes no
/// press, drag, drop or wheel from what is under it. A finger that is held
/// selects a word, and the bubble offers what the menu does.
fn hears(key: &str, open: fn(&Shell, PointerPress) -> Option<Menu>) -> El {
    rune::el()
        .key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .on_any_press(
            move |s: &mut Shell, button: PointerButton, at: PointerEvent, _: &mut Tx| {
                let inside = (0.0..at.w).contains(&at.x) && (0.0..at.h).contains(&at.y);
                let asked = button == PointerButton::Secondary && !at.touch();
                if asked && inside && !s.dialog_open() {
                    panel(s).menu = open(s, at.window());
                }
            },
        )
}

/// For the chat: it offers something for a selected passage only.
pub fn chat_menu() -> El {
    hears("agent-chat-menu", |s, at| {
        let passage = s.get::<Panel>().passage.clone();
        let passage = passage.filter(|passage| passage.uuid.is_none())?;
        Some(Menu {
            at,
            passage: Some(passage),
            page: None,
        })
    })
}

/// For the open page.
pub fn page_menu(_: &Shell, _: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    hears("agent-page-menu", |s, at| {
        let passage = s.get::<Panel>().passage.clone();
        Some(Menu {
            at,
            passage: passage.filter(|passage| passage.uuid.is_some()),
            page: page(s),
        })
    })
}

fn menu(open: &Menu, k: &Kit, layer: &mut Vec<El>) {
    let anchor = rune::el()
        .key("agent-menu-at")
        .size(0.0, 0.0)
        .absolute(0.0, 0.0);
    let mut menu = context_menu("agent-menu", anchor, Some(open.at))
        .label("Agent context")
        .min_width(220.0)
        .on_close(|s: &mut Shell| panel(s).menu = None);
    if let Some(passage) = &open.passage {
        let copied = passage.quote.clone().unwrap_or_default();
        let (added, commented) = (passage.clone(), passage.clone());
        menu = menu
            .item(MenuItem::new("Copy").icon(&icons::COPY).on_select_tx(
                move |s: &mut Shell, tx: &mut Tx| {
                    panel(s).menu = None;
                    tx.copy(copied.clone());
                },
            ))
            .item(
                MenuItem::new("Add selection to chat context")
                    .icon(&icons::MESSAGE_SQUARE_PLUS)
                    .on_select_tx(move |s: &mut Shell, tx: &mut Tx| {
                        panel(s).menu = None;
                        add(s, &added, tx);
                    }),
            )
            .item(
                MenuItem::new("Comment…")
                    .icon(&icons::MESSAGE_SQUARE_QUOTE)
                    .on_select_tx(move |s: &mut Shell, tx: &mut Tx| ask(s, commented.clone(), tx)),
            );
    }
    if let Some(page) = open.page.clone() {
        menu = menu.item(
            MenuItem::new("Add page to chat context")
                .icon(&icons::FILE_PLUS)
                .on_select_tx(move |s: &mut Shell, tx: &mut Tx| {
                    panel(s).menu = None;
                    add(s, &page, tx);
                }),
        );
    }
    let mut parts = Vec::new();
    let anchor = menu.build(k, &mut parts);
    // A choice leaves the passage selected, as the menu of a browser does.
    layer.extend(parts.into_iter().map(El::keeps_text_selection));
    layer.push(anchor);
}

// ── The dialog ───────────────────────────────────────────────────────────────

fn dialog(comment: &Comment, k: &Kit, layer: &mut Vec<El>) {
    let source = match &comment.item.uuid {
        Some(_) => format!("“{}”", comment.item.title),
        None => "The agent chat".to_owned(),
    };
    let quote = comment.item.quote.clone().unwrap_or_default();
    let blank = comment.edit.text.trim().is_empty();
    let fingers = k.touch_controls();
    let hint = if fingers {
        "Comment for the agent…"
    } else {
        "Comment for the agent… (Enter sends)"
    };
    let mut input = text_input(&comment.edit, k.ty.ui)
        .key(INPUT)
        .label("Comment for the agent")
        .placeholder(hint, k.field_placeholder_color())
        .w_full()
        .wrap_anywhere()
        .color(k.c.text_base)
        .on_edit_opt(|s: &mut Shell| panel(s).comment.as_mut().map(|c| &mut c.edit))
        .return_inserts_newline(fingers)
        .on_submit(accept);
    if fingers {
        input = input.min_h(widgets::target(k, 0.0));
    }
    let passage = col()
        .key("agent-comment-quote")
        .role("region")
        .label("Quote")
        .w_full()
        // On a phone the keyboard takes half of the window.
        .max_h(if fingers { 64.0 } else { 140.0 })
        .padding(10.0)
        .radius(k.radius.sm)
        .fill(k.ext::<Colors>().sidebar)
        .border_sides([0.0, 0.0, 0.0, 2.0], k.c.bg_accent)
        .scroll(ScrollSpec::default())
        .child(
            text(quote)
                .font(k.ty.text_small.italic())
                .color(k.c.text_muted)
                .wrap()
                .wrap_anywhere(),
        );
    let write = row()
        .w_full()
        .padding(6.0)
        .gap(6.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .focus_within_ring(1.0, 0.0, k.c.bg_accent)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .px(4.0)
                .py(4.0)
                .child(auto_grow(input, 1, 4)),
        )
        .child(
            tool(k, &icons::ARROW_UP, "Add to chat context")
                .variant(IconButtonVariant::Contrast)
                .disabled(blank)
                .on_press(accept)
                .build(k)
                .key("agent-comment-add")
                .self_end(),
        );
    let cancel = Button::new("Cancel")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut Shell| close(s))
        .build(k)
        .key("agent-comment-cancel");
    cerbruno_shell::widgets::dialog("agent-comment", "Comment")
        .width(440.0)
        .on_close(|s: &mut Shell| close(s))
        .child(
            col()
                .w_full()
                .gap(10.0)
                .child(quiet(k, source))
                .child(passage)
                .child(write)
                .child(row().w_full().justify_end().child(cancel)),
        )
        .build(k, layer);
}
