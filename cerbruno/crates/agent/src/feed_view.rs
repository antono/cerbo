//! The chat: what the person wrote and what the agent did, the newest below.

use std::ops::Range;

use cerbo_core::rpc::{ApprovalInfo, ApprovalOutcome, AttachmentInfo, FileTexts, PageRef};
use cerbruno_shell::{DiffSource, How, LinkStatus, Shell, Target, icons, selectable, widgets};
use rune::{Cx, El, PillStyle, ScrollSpec, Span, Tx, col, el, icon, row, text};
use rune_kit::{Kit, KitCx, Spinner};

use crate::attachments;
use crate::chat::{self, Chat};
use crate::feed::{self, DiffLine, Entry, Item, ItemBody, TEXT_LIMIT, WINDOW};
use crate::message::{self, Piece};
use crate::ui::{Panel, box_height, chip, copy, fold, panel, quiet, small_icon, tool, word};
use crate::{comment, links, status, tools};

/// Without a session there is no key of one.
pub fn scroller(chat: &Chat) -> String {
    format!("agent-feed-{}", chat.open.as_deref().unwrap_or("new"))
}

/// The end counts as reached this close to it.
const NEAR: f32 = 24.0;

pub fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let chat = s.get::<Chat>();
    let panel = s.get::<Panel>();
    let items = chat.feed().map_or(&[][..], |feed| &feed.items);
    let hidden = items.len().saturating_sub(panel.limit);
    let entries = feed::grouped(&items[hidden..]);
    let first = entries.first().filter(|_| hidden > 0);
    let first = first.map(|entry| match entry {
        Entry::Item(item) => row_key(item.key),
        Entry::Tools(key, _) => tools::group_key(*key),
    });
    let mut list = col()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(10.0)
        .children(first.map(|first| earlier(hidden, first, &k)));
    for entry in entries {
        list = list.child(match entry {
            Entry::Item(item) => row_of(s, item, cx),
            Entry::Tools(key, calls) => tools::group(s, key, &calls, &k),
        });
    }
    if items.is_empty() {
        list = list.child(nothing(chat, &k));
    }
    let scroller = scroller(chat);
    let end = scroller.clone();
    let mut feed = col().key("agent-feed").w_full().grow(1.0).min_h(0.0).child(
        col()
            .key(scroller)
            .role("log")
            .label("Agent conversation")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::stick_bottom())
            .scroll_anchor()
            .on_scroll_tail_gap_if(NEAR, |s: &mut Shell, away| {
                std::mem::replace(&mut self::panel(s).away, away) != away
            })
            .child(list),
    );
    feed = feed.child(comment::chat_menu());
    if panel.away && !items.is_empty() {
        feed = feed.child(
            row()
                .pin(None, None, Some(8.0), Some(0.0))
                .w_full()
                .justify_center()
                .child(
                    tool(&k, &icons::ARROW_DOWN, "Jump to the newest message")
                        .variant(rune_kit::IconButtonVariant::Neutral)
                        .on_press(move |_: &mut Shell, tx: &mut Tx| {
                            tx.scroll_to_bottom(end.clone());
                        })
                        .build(&k)
                        .key("agent-jump"),
                ),
        );
    }
    feed
}

fn nothing(chat: &Chat, k: &Kit) -> El {
    let body = col().w_full().center().py(32.0).gap(10.0);
    if chat.is_creating() || chat.starting().is_some() {
        let name = chat.starting().map_or("the agent", status::label);
        return body
            .child(Spinner::new().size(20.0).build(k))
            .child(quiet(k, format!("Initializing {name}…")).role("status"));
    }
    let words = if chat.is_loading() {
        "Loading the session…"
    } else {
        "Ask the agent about this vault."
    };
    body.child(quiet(k, words).role("status"))
}

/// The way to older entries, over the entry with the key `first`.
fn earlier(hidden: usize, first: String, k: &Kit) -> El {
    let more = hidden.min(WINDOW);
    let label = format!("Show {more} earlier of {hidden}");
    row().w_full().justify_center().child(
        row()
            .key("agent-earlier")
            .role("button")
            .label(label.clone())
            .focusable(true)
            .px(8.0)
            .h(widgets::target(k, 24.0))
            .center_y()
            .radius(k.radius.sm)
            .hover_fill(k.c.hover)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                panel(s).limit += WINDOW;
                // At the very top the feed would show the new ones instead of
                // what the person was reading.
                tx.keep_on_screen(first.clone());
            })
            .child(quiet(k, label)),
    )
}

fn row_key(item: u64) -> String {
    format!("agent-row-{item}")
}

fn row_of(s: &Shell, item: &Item, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let id = item.key;
    let body = match &item.body {
        ItemBody::User {
            text,
            context,
            attachments,
        } => user(s, id, text, context, attachments, &k),
        ItemBody::Agent(text) => agent(s, id, text, cx),
        ItemBody::Thought(text) => thought(s, id, text, &k),
        ItemBody::Tool(call) => tools::group(s, id, &[call], &k),
        ItemBody::Approval { approval, outcome } => card(s, approval, *outcome, &k),
        ItemBody::Changed { uuid, files } => changed(s, id, uuid, files.as_deref(), &k),
        ItemBody::Notice {
            error,
            text,
            output,
        } => notice(s, id, *error, text, output.as_deref(), &k),
    };
    // Rows keep their place while others grow.
    row().key(row_key(id)).w_full().child(body)
}

// ── Messages ─────────────────────────────────────────────────────────────────

fn user(
    s: &Shell,
    id: u64,
    words: &str,
    context: &[PageRef],
    files: &[AttachmentInfo],
    k: &Kit,
) -> El {
    let ink = k.c.text_contrast;
    let mut bubble = col()
        .key(format!("agent-user-{id}"))
        .role("article")
        .label("You")
        .shrink()
        .min_w(0.0)
        .px(10.0)
        .py(7.0)
        .gap(6.0)
        .radius(k.radius.md)
        .fill(k.c.bg_contrast);
    if !words.is_empty() {
        let what = format!("agent-long-{id}");
        let open = s.get::<Panel>().is_open(&what);
        let cut = feed::clip(words, TEXT_LIMIT);
        let shown = cut.filter(|_| !open).unwrap_or(words);
        bubble = bubble.child(with_pills(shown, k));
        if cut.is_some() {
            let label = if open { "Show less" } else { "Show more" };
            bubble = bubble.child(
                text(label)
                    .key(what.clone())
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .font(k.ty.small_medium)
                    .color(ink)
                    .hit_slop(widgets::slop(k, 16.0))
                    .on_press(move |s: &mut Shell| panel(s).toggle(&what)),
            );
        }
    }
    if !context.is_empty() {
        bubble = bubble.child(
            row()
                .role("list")
                .label("Context")
                .flex_wrap()
                .gap(4.0)
                .children(context.iter().map(|item| source(s, item, k))),
        );
    }
    if !files.is_empty() {
        let chips = files.iter().map(|file| {
            let size = attachments::size(file.size);
            chip(k)
                .label(file.name.clone())
                .help(format!("{} · {size}", file.name))
                .child(small_icon(&icons::PAPERCLIP, k))
                .child(word(k, file.name.clone()).a11y_hidden())
        });
        bubble = bubble.child(
            row()
                .role("list")
                .label("Attachments")
                .flex_wrap()
                .gap(4.0)
                .children(chips),
        );
    }
    row().w_full().pl(24.0).justify_end().child(bubble)
}

/// The words of a message, the pages in it as pills.
pub fn with_pills(words: &str, k: &Kit) -> El {
    let mut shown = String::with_capacity(words.len());
    let mut pills: Vec<(Range<usize>, PillStyle)> = Vec::new();
    for piece in message::pieces(words) {
        match piece {
            Piece::Text(text) => shown += &text,
            Piece::Page { title, .. } => {
                let start = shown.len();
                shown += &title;
                let look = PillStyle::new().bg(k.c.bg_base).fg(k.c.text_base);
                pills.push((start..shown.len(), look));
            }
        }
    }
    let line = text(shown)
        .font(k.ty.ui)
        .color(k.c.text_contrast)
        .wrap()
        .wrap_anywhere();
    let line = selectable(line, k);
    if pills.is_empty() {
        line
    } else {
        line.pills(pills)
    }
}

/// An object or a passage the message was about.
fn source(s: &Shell, item: &PageRef, k: &Kit) -> El {
    let Some(quote) = &item.quote else {
        let uuid = item.path.clone();
        return chip(k)
            .label(item.title.clone())
            .hover_fill(k.c.hover)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                s.open(Target::object(uuid.clone()), How::Push, tx);
            })
            .child(small_icon(s.objects().icon(&item.path), k))
            .child(word(k, item.title.clone()).a11y_hidden());
    };
    let from = match item.path.as_str() {
        "" => message::CHAT,
        _ => &item.title,
    };
    let mut card = col()
        .role("listitem")
        .label(format!("Quote from {from}"))
        .shrink()
        .min_w(0.0)
        .px(8.0)
        .py(6.0)
        .gap(3.0)
        .radius(k.radius.sm)
        .fill(k.c.bg_base)
        .child(
            row()
                .shrink()
                .min_w(0.0)
                .pl(8.0)
                .border_sides([0.0, 0.0, 0.0, 2.0], k.c.bg_accent)
                .child(
                    text(quote.clone())
                        .font(k.ty.small.italic())
                        .color(k.c.text_base)
                        .wrap()
                        .wrap_anywhere()
                        .max_lines(3)
                        .shrink(),
                ),
        )
        .child(quiet(k, from));
    if let Some(comment) = &item.comment {
        card = card.child(
            text(comment.clone())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap()
                .wrap_anywhere(),
        );
    }
    card
}

fn agent(s: &Shell, id: u64, words: &str, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let key = format!("agent-text-{id}");
    // Below the text: over it, it would cover the words, maybe a link.
    let mut actions = row().w_full().justify_end().child(copy(
        s,
        format!("agent-copy-{id}"),
        "Copy message",
        words,
        &k,
    ));
    if !k.touch_controls() {
        actions = actions.group_opacity(0.0, 1.0);
    }
    col()
        .role("article")
        .label("Agent")
        .w_full()
        .min_w(0.0)
        .hover_group()
        .child(links::words(s, &key, words, cx))
        .child(actions)
}

fn thought(s: &Shell, id: u64, words: &str, k: &Kit) -> El {
    let what = format!("agent-thought-{id}");
    let open = s.get::<Panel>().is_open(&what);
    col()
        .w_full()
        .gap(4.0)
        .items_start()
        .child(fold(what, "Thinking", open, k))
        .children(open.then(|| {
            let words = text(words.to_owned())
                .w_full()
                .pl(22.0)
                .font(k.ty.text_small.italic())
                .color(k.c.text_muted)
                .wrap()
                .wrap_anywhere();
            selectable(words, k)
        }))
}

fn notice(s: &Shell, id: u64, error: bool, words: &str, output: Option<&str>, k: &Kit) -> El {
    let (role, ink) = if error {
        ("alert", k.c.danger.fg)
    } else {
        ("status", k.c.text_muted)
    };
    let line = text(words.to_owned())
        .role(role)
        .font(k.ty.small)
        .color(ink)
        .wrap()
        .wrap_anywhere();
    let line = selectable(line, k);
    let mut body = col().w_full().gap(4.0).items_center().child(line);
    if let Some(output) = output {
        let what = format!("agent-output-{id}");
        let open = s.get::<Panel>().is_open(&what);
        body = body.child(fold(what, "Agent output", open, k));
        if open {
            body = body.child(tools::pre(format!("agent-stderr-{id}"), output, k));
        }
    }
    body
}

// ── What the agent wants to change, and what it changed ──────────────────────

fn heading(approval: &ApprovalInfo) -> String {
    let words = match approval.action.as_str() {
        "tool" => {
            let title = approval.tool_title.as_ref().unwrap_or(&approval.summary);
            return format!("Use tool: {title}");
        }
        "create" => "Create page",
        "edit" => "Edit page",
        "rename" => "Rename page",
        "move" => "Move page",
        "trash" => "Move page to trash",
        "link" => "Add link",
        "host list" => "List a folder outside the vault",
        "host read" => "Read a file outside the vault",
        "host write" => "Write a file outside the vault",
        "ontology" => "Create a vocabulary",
        "add_type" => "Add a type to a vocabulary",
        "import_ontology" => "Import an ontology",
        "reindex" => "Rebuild the index",
        "restore" => "Restore a page from the trash",
        other => other,
    };
    words.to_owned()
}

fn card(s: &Shell, approval: &ApprovalInfo, outcome: Option<ApprovalOutcome>, k: &Kit) -> El {
    let chat = s.get::<Chat>();
    let title = heading(approval);
    let summary = match approval.action.as_str() {
        "tool" => approval.tool_kind.as_ref(),
        _ => Some(&approval.summary),
    };
    let id = approval.id;
    let card = col()
        .key(format!("agent-approval-{id}"))
        .role("group")
        .label(title.clone())
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .child(
            text(title)
                .role("heading")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .wrap()
                .wrap_anywhere(),
        )
        .children(summary.map(|summary| quiet(k, summary.clone()).wrap_anywhere()))
        .children(approval.diff.as_deref().map(|diff| changes(id, diff, k)));
    let known = chat.approvals.iter().any(|a| a.id == id);
    let connected = matches!(s.link(), LinkStatus::Connected { .. });
    match outcome {
        Some(outcome) => {
            let words = match outcome {
                ApprovalOutcome::Approved => "Applied",
                ApprovalOutcome::Rejected => "Rejected",
                ApprovalOutcome::TimedOut => "Timed out",
                ApprovalOutcome::Cancelled => "Cancelled",
            };
            card.child(quiet(k, words).role("status"))
        }
        None if connected && !known => {
            card.child(quiet(k, "No longer waiting for an answer").role("status"))
        }
        None => {
            let busy = chat.answering.contains(&id);
            let button = |label: &str, approve: bool| {
                let button = if approve {
                    cerbruno_shell::widgets::primary(label)
                } else {
                    cerbruno_shell::widgets::secondary(label)
                };
                button
                    .disabled(busy)
                    .on_press(move |s: &mut Shell| chat::answer(s, id, approve))
                    .build(k)
                    .key(format!("agent-{}-{id}", label.to_lowercase()))
            };
            card.child(
                row()
                    .gap(8.0)
                    .child(button("Approve", true))
                    .child(button("Reject", false)),
            )
        }
    }
}

fn changes(id: u64, diff: &str, k: &Kit) -> El {
    let mut shown = String::with_capacity(diff.len());
    let mut spans = Vec::new();
    for (kind, line) in feed::diff_lines(diff) {
        let start = shown.len();
        shown += line;
        let color = match kind {
            DiffLine::Added => Some(k.c.success.fg),
            DiffLine::Removed => Some(k.c.danger.fg),
            DiffLine::Hunk => Some(k.c.text_muted),
            DiffLine::Same => None,
        };
        if let Some(color) = color.filter(|_| shown.len() > start) {
            spans.push(Span {
                color: Some(color),
                ..Span::new(start, shown.len())
            });
        }
        shown.push('\n');
    }
    let lines = text(shown.trim_end().to_owned())
        .font(k.ty.mono)
        .color(k.c.text_base)
        .wrap()
        .wrap_anywhere()
        .spans(spans);
    col()
        .key(format!("agent-diff-{id}"))
        .role("region")
        .label("Changes")
        .w_full()
        .max_h(box_height(k, 224.0))
        .padding(8.0)
        .radius(k.radius.sm)
        .fill(k.ext::<cerbruno_shell::Colors>().sidebar)
        .border(1.0, k.c.border_base)
        .scroll(ScrollSpec::default())
        .child(selectable(lines, k))
}

fn changed(s: &Shell, id: u64, uuid: &str, files: Option<&[FileTexts]>, k: &Kit) -> El {
    let label = format!("Changed: {}", s.objects().label(uuid));
    let target = match files {
        Some(files) => Target::Diff(DiffSource::Given {
            title: "Changes by the agent".to_owned(),
            object: Some(uuid.to_owned()),
            files: files.to_vec(),
        }),
        None => Target::object(uuid),
    };
    row()
        .key(format!("agent-changed-{id}"))
        .role("button")
        .label(label.clone())
        .help(if files.is_some() {
            "Show what changed"
        } else {
            "Open"
        })
        .focusable(true)
        .w_full()
        .h(widgets::target(k, 28.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .border(1.0, k.c.border_base)
        .hover_fill(k.c.hover)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            s.open(target.clone(), How::Push, tx);
        })
        .child(
            icon(&icons::FILE_PEN, 14.0)
                .color(k.c.icon_accent)
                .a11y_hidden(),
        )
        .child(word(k, label).a11y_hidden())
        .child(el().grow(1.0))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_card_says_what_the_agent_wants() {
        let named = |action: &str| {
            let approval = json!({
                "id": 137, "vault": "v1", "vault_name": "Notes", "agent": "opencode",
                "action": action, "session": "s1", "summary": "A summary",
                "tool_title": "Bake 137 loaves", "requested": 1000, "deadline": 1300,
            });
            heading(&serde_json::from_value(approval).expect("an approval"))
        };
        for (action, words) in [
            ("create", "Create page"),
            ("edit", "Edit page"),
            ("rename", "Rename page"),
            ("move", "Move page"),
            ("trash", "Move page to trash"),
            ("link", "Add link"),
            ("tool", "Use tool: Bake 137 loaves"),
            ("host list", "List a folder outside the vault"),
            ("host read", "Read a file outside the vault"),
            ("host write", "Write a file outside the vault"),
            ("ontology", "Create a vocabulary"),
            ("add_type", "Add a type to a vocabulary"),
            ("import_ontology", "Import an ontology"),
            ("reindex", "Rebuild the index"),
            ("restore", "Restore a page from the trash"),
        ] {
            assert_eq!(named(action), words);
        }
    }
}
