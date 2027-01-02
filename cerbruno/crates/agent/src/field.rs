//! Where the person writes: the field, what goes with the text, and the
//! messages that still wait.

use std::path::PathBuf;

use cerbo_core::rpc::PageRef;
use cerbruno_shell::{Lane, Shell, icons, widgets};
use rune::{
    ClipboardContent, Cx, El, FileDialogOptions, Key, KeyEvent, PillStyle, ScrollSpec, Tx,
    auto_grow, col, el, icon, row, text, text_input,
};
use rune_kit::{IconButtonVariant, Kit, KitCx, PopupItem, PopupList};

use crate::attachments::{self, Attachment, Loaded, Room};
use crate::chat::{self, Chat};
use crate::message;
use crate::queue::Message;
use crate::ui::{chip, quiet, small_icon, tool, word};

pub const FIELD: &str = "agent-field";

/// The field grows to this many lines, then it scrolls.
const LINES: usize = 10;
/// With fingers the tab is in a low sheet, and the feed must stay in sight.
const LINES_TOUCH: usize = 3;
/// There what goes with the text scrolls in a box this high: one row, and a part
/// of the next one.
const ABOVE_TOUCH: f32 = 60.0;
/// The composer with one line of text and its buttons, for fingers.
const LEAST_TOUCH: f32 = 128.0;

fn chat(s: &mut Shell) -> &mut Chat {
    s.get_mut::<Chat>()
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let chat = s.get::<Chat>();
    let composer = &chat.composer;
    let waiting = chat.waiting();
    mentions(s, cx, &k, layer);
    let mut body = col()
        .key("agent-composer")
        .role("group")
        .label("Message")
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base);
    let mut above = Vec::new();
    if !waiting.is_empty() {
        above.push(
            col()
                .role("list")
                .label("Messages waiting for the agent")
                .w_full()
                .gap(4.0)
                .children(waiting.iter().map(|message| waits(message, &k))),
        );
    }
    let chips = |label: &str, chips: Vec<El>| {
        (!chips.is_empty()).then(|| {
            row()
                .role("list")
                .label(label)
                .w_full()
                .flex_wrap()
                .gap(4.0)
                .children(chips)
        })
    };
    let context = composer.context.iter().enumerate();
    let context = context.map(|(at, item)| context_chip(s, at, item, &k));
    let files = composer.files.iter().map(|file| file_chip(file, &k));
    above.extend(chips("Context", context.collect()));
    above.extend(chips("Attachments", files.collect()));
    body = if k.touch_controls() && !above.is_empty() {
        let above = col()
            .key("agent-composer-above")
            .w_full()
            .max_h(ABOVE_TOUCH)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(col().w_full().gap(6.0).children(above));
        body.shrink().min_h(LEAST_TOUCH).child(above)
    } else {
        body.children(above)
    };
    body.children(composer.problem.as_ref().map(|problem| {
        quiet(&k, problem.clone())
            .role("status")
            .color(k.c.danger.fg)
    }))
    .child(field(chat, &k))
}

fn field(chat: &Chat, k: &Kit) -> El {
    let edit = &chat.composer.edit;
    let (bg, ink) = (k.c.layer_03, k.c.text_base);
    let mut input = text_input(edit, k.ty.ui)
        .key(FIELD)
        .label("Message to the agent")
        .placeholder(
            "Ask the agent… (@ names a page)",
            k.field_placeholder_color(),
        )
        .w_full()
        .wrap_anywhere()
        .color(ink)
        .pill_style(move |_| PillStyle::new().bg(bg).fg(ink))
        .on_edit(|s: &mut Shell| &mut self::chat(s).composer.edit)
        .on_input_change(|s: &mut Shell, _: &mut Tx| self::chat(s).composer.typed())
        .on_input_paste(paste)
        // An on-screen keyboard has no other key for a new line.
        .return_inserts_newline(k.touch_controls())
        .on_submit(|s: &mut Shell, _: &mut Tx| chat::submit(s));
    let lines = if k.touch_controls() {
        input = input.min_h(widgets::target(k, 0.0));
        LINES_TOUCH
    } else {
        LINES
    };
    let state = chat.state();
    let working = chat.is_working();
    let starting = chat.starting().is_some();
    let waits = working || !chat.waiting().is_empty();
    let label = if starting {
        "The agent is initializing"
    } else if waits {
        "Send when the agent is done"
    } else {
        "Send"
    };
    let help = if starting || k.touch_controls() {
        label.to_owned()
    } else {
        format!("{label} (Enter)")
    };
    let off = chat.is_creating() || chat.is_sending() || chat.composer.is_blank();
    let buttons = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(
            tool(k, &icons::PAPERCLIP, "Attach files")
                .on_press(|_: &mut Shell, tx: &mut Tx| {
                    let options = FileDialogOptions {
                        title: "Attach files".to_owned(),
                        ..FileDialogOptions::default()
                    };
                    tx.open_files(options, |s: &mut Shell, answer, _| match answer {
                        Ok(Some(files)) => attach(s, files),
                        Ok(None) => {}
                        Err(e) => self::chat(s).composer.problem = Some(e.to_string()),
                    });
                })
                .build(k)
                .key("agent-attach"),
        )
        .child(el().grow(1.0))
        .children((working && state.is_some()).then(|| {
            tool(k, &icons::SQUARE, "Cancel the agent's turn")
                .help("Cancel")
                .on_press(|s: &mut Shell| chat::cancel(s))
                .build(k)
                .key("agent-cancel")
        }))
        .child(
            tool(k, &icons::SEND, label)
                .variant(IconButtonVariant::Contrast)
                .help(help)
                .disabled(off)
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    chat::submit(s);
                    tx.focus_when_shown(FIELD, false);
                })
                .build(k)
                .key("agent-send"),
        );
    col()
        .key("agent-field-box")
        .w_full()
        .padding(6.0)
        .gap(4.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .fill(k.c.bg_base)
        .focus_within_ring(1.0, 0.0, k.c.bg_accent)
        .on_key_preview(keys)
        .child(
            col()
                .w_full()
                .px(4.0)
                .pt(2.0)
                .child(auto_grow(input, 1, lines)),
        )
        .child(buttons)
}

/// Keys of the list of pages, and those that would format the text: a message
/// is plain.
fn keys(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let formats = |key: &str| matches!(key, "b" | "i" | "u" | "e" | "k");
    if ev.mods.cmd && matches!(&ev.key, Key::Text(key) if formats(key)) {
        return true;
    }
    let Some(at) = s.get::<Chat>().composer.mention() else {
        return false;
    };
    let query = &s.get::<Chat>().composer.edit.text[at.start + 1..at.end];
    let found = message::mentions(s.objects(), query);
    let count = found.len();
    if count == 0 {
        return false;
    }
    let row = s.get::<Chat>().composer.mention_row.min(count - 1);
    let picked = (found[row].uuid.clone(), found[row].title.clone());
    let composer = &mut chat(s).composer;
    match ev.key {
        Key::Down => composer.mention_row = (row + 1) % count,
        Key::Up => composer.mention_row = (row + count - 1) % count,
        Key::Enter | Key::Tab if !ev.mods.shift => {
            composer.choose_page(&picked.0, &picked.1);
            tx.focus_when_shown(FIELD, false);
        }
        Key::Escape => composer.mention_closed = Some(at.start),
        _ => return false,
    }
    true
}

/// The pages that `@word` may mean, over the caret.
fn mentions(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) {
    let composer = &s.get::<Chat>().composer;
    if !composer.edit.focused {
        return;
    }
    let (Some(at), Some(caret)) = (composer.mention(), cx.caret(FIELD)) else {
        return;
    };
    let found = message::mentions(s.objects(), &composer.edit.text[at.start + 1..at.end]);
    if found.is_empty() {
        return;
    }
    let row = composer.mention_row.min(found.len() - 1);
    let items = found.iter().map(|entry| {
        let item = PopupItem::new(entry.uuid.clone(), entry.title.clone())
            .leading(small_icon(s.objects().icon(&entry.uuid), k));
        let folder = entry.virtual_path.as_deref().unwrap_or_default();
        let folder = folder.trim_matches('/');
        if folder.is_empty() || folder == entry.title {
            item
        } else {
            item.description(folder)
        }
    });
    // Tied to the field, it also works in the sheet of a narrow window.
    PopupList::new("agent-mentions", FIELD)
        .anchor_rect(caret)
        .label("Pages to mention")
        .open(true)
        .width(280.0)
        .items(items)
        .active(Some(row))
        .exclude_dismiss_key(FIELD)
        .on_active(|s: &mut Shell, at| chat(s).composer.mention_row = at)
        .on_choose(|s: &mut Shell, uuid: &str, tx: &mut Tx| {
            let title = s.objects().label(uuid).to_owned();
            chat(s).composer.choose_page(uuid, &title);
            tx.focus_when_shown(FIELD, false);
        })
        .on_close(|s: &mut Shell| {
            let composer = &mut chat(s).composer;
            composer.mention_closed = composer.mention().map(|at| at.start);
        })
        .build(k, layer);
}

// ── Files ────────────────────────────────────────────────────────────────────

/// Read the files and put them beside the text.
pub fn attach(s: &mut Shell, files: Vec<PathBuf>) {
    let room = Room::of(&s.get::<Chat>().composer.files);
    s.spawn(
        Lane::Files,
        move |_| attachments::read(&files, room),
        |s, (files, problem), tx| add(s, files, problem, tx),
    );
}

fn add(s: &mut Shell, files: Vec<Loaded>, problem: Option<String>, tx: &mut Tx) {
    s.with::<Chat, _>(|chat, s| chat.composer.add_files(files, problem, s.images()));
    tx.focus_when_shown(FIELD, false);
}

/// Copied files are attached, then a picture; text comes in without its
/// formatting.
fn paste(s: &mut Shell, content: &ClipboardContent, _: &mut Tx) -> bool {
    if !content.files().is_empty() {
        attach(s, content.files().to_vec());
    } else if let Some(picture) = content.image() {
        let picture = picture.clone();
        s.spawn(
            Lane::Free,
            move |_| Loaded::pasted(picture.png()),
            |s, picture, tx| match picture {
                Ok(picture) => add(s, vec![picture], None, tx),
                Err(e) => chat(s).composer.problem = Some(e),
            },
        );
    } else {
        let text = content.text().replace("\r\n", "\n");
        chat(s).composer.edit.insert(&text);
    }
    true
}

fn file_chip(file: &Attachment, k: &Kit) -> El {
    let size = attachments::size(file.size());
    let picture = file.picture.as_ref().filter(|p| p.error().is_none());
    let sign = match picture {
        Some(picture) => el()
            .size(18.0, 18.0)
            .radius(3.0)
            .pixels(picture.pixels())
            .role("img")
            .label(format!("Preview of {}", file.name)),
        None => small_icon(&icons::FILE, k),
    };
    let id = file.id;
    chip(k)
        .key(format!("agent-file-{id}"))
        .label(format!("{}, {size}", file.name))
        .child(sign)
        .child(word(k, file.name.clone()).a11y_hidden())
        .child(quiet(k, size).nowrap().a11y_hidden())
        .child(remove(k, format!("Remove {}", file.name), move |s| {
            chat(s).composer.files.retain(|f| f.id != id);
        }))
}

// ── Context ──────────────────────────────────────────────────────────────────

fn remove(k: &Kit, label: String, act: impl Fn(&mut Shell) + 'static) -> El {
    tool(k, &icons::X, label)
        .side(widgets::target(k, 18.0))
        .on_press(move |s: &mut Shell| act(s))
        .build(k)
}

fn context_chip(s: &Shell, at: usize, item: &PageRef, k: &Kit) -> El {
    let chip = chip(k).key(format!("agent-context-{at}"));
    let of = item.clone();
    let drop = move |s: &mut Shell| chat(s).composer.context.retain(|item| *item != of);
    let Some(quote) = &item.quote else {
        return chip
            .label(item.title.clone())
            .child(small_icon(s.objects().icon(&item.path), k))
            .child(word(k, item.title.clone()).a11y_hidden())
            .child(remove(
                k,
                format!("Remove {} from the context", item.title),
                drop,
            ));
    };
    let words = format!("“{}”", message::preview(quote, 40));
    let mut chip = chip
        .label(format!("{words} {}", item.title))
        .child(small_icon(&icons::TEXT_QUOTE, k))
        .child(word(k, words).a11y_hidden())
        .child(quiet(k, item.title.clone()).nowrap().a11y_hidden());
    if let Some(comment) = &item.comment {
        chip = chip
            .child(small_icon(&icons::MESSAGE_SQUARE_QUOTE, k))
            .child(word(k, message::preview(comment, 30)));
    }
    chip.child(remove(
        k,
        format!("Remove the quote from {} from the context", item.title),
        drop,
    ))
}

// ── Messages that wait ───────────────────────────────────────────────────────

fn waits(message: &Message, k: &Kit) -> El {
    let words = message::plain(&message.text);
    let first = message.context.first();
    let instead = first.map(|item| {
        let words = item.comment.as_ref().or(item.quote.as_ref());
        words.unwrap_or(&item.title).clone()
    });
    let file = || Some(message.files.first()?.name.clone());
    let words = match words.trim() {
        "" => instead.or_else(file).unwrap_or_default(),
        words => words.to_owned(),
    };
    let id = message.id;
    row()
        .role("listitem")
        .label(words.clone())
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            icon(&icons::CLOCK, 13.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(
            text(message::preview(&words, 200))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .truncate()
                .shrink()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            tool(
                k,
                &icons::X,
                format!("Do not send: {}", message::preview(&words, 40)),
            )
            .help("Do not send")
            .side(widgets::target(k, 20.0))
            .on_press(move |s: &mut Shell| {
                let chat = chat(s);
                if let Some(session) = &chat.open {
                    chat.queues.remove(session, id);
                }
            })
            .build(k),
        )
}
