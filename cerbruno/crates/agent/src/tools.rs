//! What the agent did with its tools, folded into one line for calls in a row.

use cerbruno_shell::{Shell, icons, selectable, widgets};
use rune::{El, Icon, ScrollSpec, col, el, icon, row, text};
use rune_kit::{Kit, Spinner};

use crate::feed::{self, ToolCall, ToolStatus};
use crate::ui::{Panel, box_height, copy, panel, quiet, small_icon, word};

/// The most a long input or output takes, in points.
const PART: f32 = 288.0;

fn mark(status: ToolStatus, words: &'static str, k: &Kit) -> El {
    let sign = match status {
        ToolStatus::Running => Spinner::new().size(13.0).build(k),
        ToolStatus::Done => icon(&icons::CHECK, 13.0).color(k.c.success.fg),
        ToolStatus::Failed => icon(&icons::X, 13.0).color(k.c.danger.fg),
    };
    row()
        .role("img")
        .label(words)
        .help(words)
        .size(14.0, 14.0)
        .center()
        .child(sign.a11y_hidden())
}

fn arrow(open: bool, k: &Kit) -> El {
    let arrow = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    small_icon(arrow, k)
}

pub fn group_key(key: u64) -> String {
    format!("agent-tools-{key}")
}

pub fn group(s: &Shell, key: u64, calls: &[&ToolCall], k: &Kit) -> El {
    let what = group_key(key);
    let open = s.get::<Panel>().is_open(&what);
    let (status, summary) = feed::group_summary(calls);
    let words = match status {
        ToolStatus::Running => "Running",
        ToolStatus::Done => "Done",
        ToolStatus::Failed => "Some failed",
    };
    let head = row()
        .key(what.clone())
        .role("button")
        .label(summary.clone())
        .expanded(open)
        .focusable(true)
        .w_full()
        .h(widgets::target(k, 28.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(k.c.hover)
        .on_press(move |s: &mut Shell| panel(s).toggle(&what))
        .child(arrow(open, k))
        .child(mark(status, words, k))
        .child(word(k, summary).color(k.c.text_muted).a11y_hidden());
    let mut group = col()
        .key(format!("agent-group-{key}"))
        .w_full()
        .radius(k.radius.sm)
        .border(1.0, k.c.border_base)
        .child(head);
    if open {
        group = group.child(
            col()
                .role("list")
                .label("Tool calls")
                .w_full()
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base)
                .children(calls.iter().map(|call| line(s, call, k))),
        );
    }
    group
}

fn kind_icon(kind: &str) -> &'static Icon {
    match kind {
        "read" => &icons::FILE_TEXT,
        "edit" => &icons::FILE_PEN,
        "delete" => &icons::TRASH2,
        "move" => &icons::MOVE_RIGHT,
        "search" => &icons::SEARCH,
        "execute" => &icons::SQUARE_TERMINAL,
        "think" => &icons::BRAIN,
        "fetch" => &icons::GLOBE,
        _ => &icons::WRENCH,
    }
}

fn line(s: &Shell, call: &ToolCall, k: &Kit) -> El {
    let label = feed::tool_label(&call.title);
    let input = call.input.as_deref().unwrap_or_default();
    let title_of = |uuid: &str| Some(s.objects().entry(uuid)?.title.as_str());
    let preview = feed::tool_preview(input, title_of);
    let more = call.input.is_some() || call.output.is_some() || label != call.title;
    let open = more && s.get::<Panel>().call.as_ref() == Some(&call.id);
    let words = match call.status {
        ToolStatus::Running => "Running",
        ToolStatus::Done => "Done",
        ToolStatus::Failed => "Failed",
    };
    let id = call.id.clone();
    let mut head = row()
        .key(format!("agent-call-{id}"))
        .w_full()
        .h(if more { widgets::target(k, 24.0) } else { 24.0 })
        .pl(16.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .child(if more {
            arrow(open, k)
        } else {
            el().size(14.0, 14.0)
        })
        .child(small_icon(kind_icon(&call.kind), k))
        .child(
            text(label.clone())
                .font(k.ty.small_medium)
                .color(k.c.text_base)
                .truncate()
                .a11y_hidden(),
        );
    let mut name = label.clone();
    if !preview.is_empty() && preview != label {
        name = format!("{label}: {preview}");
        head = head.child(
            word(k, preview)
                .color(k.c.text_muted)
                .shrink()
                .a11y_hidden(),
        );
    }
    head = head
        .child(el().grow(1.0))
        .child(mark(call.status, words, k))
        .label(name);
    if more {
        head = head
            .role("button")
            .expanded(open)
            .focusable(true)
            .hover_fill(k.c.hover)
            .on_press(move |s: &mut Shell| {
                let open = &mut panel(s).call;
                *open = match open.take_if(|open| *open == id) {
                    Some(_) => None,
                    None => Some(id.clone()),
                };
            });
    }
    col()
        .role("listitem")
        .w_full()
        .child(head)
        .children(open.then(|| details(s, call, k)))
}

fn details(s: &Shell, call: &ToolCall, k: &Kit) -> El {
    let small = |label: &str, value: &str| {
        let value = text(value.to_owned())
            .font(k.ty.mono)
            .color(k.c.text_base)
            .wrap()
            .wrap_anywhere()
            .shrink();
        row()
            .w_full()
            .gap(6.0)
            .items_start()
            .child(quiet(k, label).w(36.0))
            .child(selectable(value, k))
    };
    let long = |label: &str, value: &str, what: &str| {
        let value = feed::pretty(value);
        let key = format!("agent-{what}-{}", call.id);
        col()
            .w_full()
            .gap(2.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(quiet(k, label))
                    .child(el().grow(1.0))
                    .child(copy(
                        s,
                        format!("{key}-copy"),
                        &format!("Copy {what}"),
                        &value,
                        k,
                    )),
            )
            .child(pre(key, &value, k))
    };
    let mut body = col()
        .role("group")
        .label("Details of the call")
        .w_full()
        .pl(36.0)
        .pr(8.0)
        .pt(4.0)
        .pb(8.0)
        .gap(6.0)
        .child(small("Tool", &call.title))
        .child(small("Call", &call.id));
    if let Some(input) = &call.input {
        body = body.child(long("Input", input, "input"));
    }
    if let Some(output) = &call.output {
        let label = match call.status {
            ToolStatus::Failed => "Error",
            _ => "Output",
        };
        body = body.child(long(label, output, "output"));
    }
    body
}

/// Text as a program wrote it, in a box that scrolls.
pub fn pre(key: String, words: &str, k: &Kit) -> El {
    let words = text(words.to_owned())
        .font(k.ty.mono)
        .color(k.c.text_base)
        .wrap()
        .wrap_anywhere();
    col()
        .key(key)
        .w_full()
        .max_h(box_height(k, PART))
        .padding(8.0)
        .radius(k.radius.sm)
        .fill(k.ext::<cerbruno_shell::Colors>().sidebar)
        .border(1.0, k.c.border_base)
        .scroll(ScrollSpec::default())
        .child(selectable(words, k))
}
