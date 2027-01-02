//! How full the context of the shown session is: a pill, and what it opens to.

use std::f32::consts::{FRAC_PI_2, TAU};

use cerbo_core::rpc::UsageReport;
use cerbruno_shell::{Colors, Shell, widgets};
use rune::{Color, El, LineCap, Path, ScrollSpec, Shape, TextStyle, canvas, canvas_with, col, el};
use rune::{row, text};
use rune_kit::{Kit, Placement, Popover};

use crate::ui::{Panel, panel, quiet};
use crate::usage::{self, Level, Part, Tone};

const PILL: &str = "agent-context";

fn level_color(level: Level, k: &Kit) -> Color {
    match level {
        Level::Fine => k.c.bg_accent,
        Level::Filling => k.ext::<Colors>().context.filling_ink,
        Level::Full => k.c.danger.fg,
    }
}

fn tone_color(tone: Tone, k: &Kit) -> Color {
    let colors = k.ext::<Colors>().context;
    match tone {
        Tone::Indigo => colors.indigo,
        Tone::Violet => colors.violet,
        Tone::Sky => colors.sky,
        Tone::Emerald => colors.emerald,
        Tone::Amber => colors.amber,
        Tone::Pink => colors.pink,
        Tone::Other => colors.other,
        Tone::Used => k.c.bg_accent,
        Tone::Free => Color::TRANSPARENT,
    }
}

pub fn pill(s: &Shell, u: &UsageReport, k: &Kit, layer: &mut Vec<El>) -> El {
    let title = format!("Context: {}", usage::in_use(u, "tokens"));
    let level = usage::level(u);
    let percent = usage::percent(u);
    let words = percent.map_or_else(|| usage::tokens(u.used), |p| format!("{p}%"));
    let ink = match level {
        Level::Fine => k.c.text_muted,
        level => level_color(level, k),
    };
    let open = s.get::<Panel>().usage;
    let high = widgets::target(k, 24.0);
    let mut pill = row()
        .key(PILL)
        .role("button")
        .label(title.clone())
        .help(title)
        .expanded(open)
        .focusable(true)
        .h(high)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(high / 2.0)
        .border(
            1.0,
            if level == Level::Fine {
                k.c.border_base
            } else {
                ink
            },
        )
        .hover_fill(k.c.hover)
        .on_press(|s: &mut Shell| {
            let panel = panel(s);
            panel.usage = !panel.usage;
        });
    if let Some(percent) = percent {
        let full = 28.0 * percent.min(100) as f32 / 100.0;
        pill = pill.child(
            row()
                .size(28.0, 5.0)
                .radius(2.5)
                .fill(k.c.border_base)
                .child(
                    el().key("agent-context-level")
                        .size(full, 5.0)
                        .radius(2.5)
                        .fill(level_color(level, k)),
                ),
        );
    }
    let pill = pill.child(text(words).font(k.ty.small_medium).color(ink).nowrap());
    if open {
        Popover::new("agent-context-summary")
            .anchor_key(PILL)
            .label("Context window")
            .open(true)
            .width(320.0)
            .padding(14.0)
            .placement(Placement::BottomEnd)
            .close_on_escape(true)
            .on_close(|s: &mut Shell| panel(s).usage = false)
            .child(summary(u, k))
            .build_overlay(k, layer);
    }
    pill
}

/// The small title of a part of the summary.
fn eyebrow(k: &Kit, words: &str) -> El {
    text(words.to_owned())
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
}

fn summary(u: &UsageReport, k: &Kit) -> El {
    let of = match u.size {
        Some(size) => format!("of {} tokens", usage::tokens(size)),
        None => "tokens in use".to_owned(),
    };
    let big = TextStyle::new(22.0, 600.0).lh(26.0);
    let head = row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(eyebrow(k, "Context window"))
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(
                            text(usage::tokens(u.used))
                                .font(big)
                                .color(k.c.text_base)
                                .nowrap(),
                        )
                        .child(quiet(k, of)),
                ),
        )
        .children(usage::percent(u).map(|percent| gauge(percent, usage::level(u), k)));
    let parts = usage::parts(u);
    let ledger = if parts.is_empty() {
        quiet(k, "This agent tells only the total, not what fills it.")
    } else {
        col()
            .role("list")
            .label("What fills it")
            .w_full()
            .gap(5.0)
            .children(parts.iter().map(|part| line(part, k)))
    };
    let mut filled = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(eyebrow(k, "What fills it"));
    if u.estimated {
        filled = filled.child(
            quiet(k, "estimated")
                .px(6.0)
                .radius(8.0)
                .border(1.0, k.c.border_base),
        );
    }
    col()
        .key("agent-context-parts")
        .w_full()
        .max_h(420.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .gap(12.0)
                .child(head)
                .child(map(u, k))
                .children(stats(u, k))
                .child(filled)
                .child(ledger),
        )
}

fn gauge(percent: u32, level: Level, k: &Kit) -> El {
    let (side, line) = (44.0, 4.0);
    let (middle, radius) = ([side / 2.0; 2], side / 2.0 - line);
    let ring = |share: f32| Path::arc(middle, radius, -FRAC_PI_2, share * TAU - FRAC_PI_2);
    let share = percent.min(100) as f32 / 100.0;
    let mut shape = Shape::new().stroke_path(&ring(1.0), line, LineCap::Butt, k.c.border_base);
    if percent > 0 {
        shape = shape.stroke_path(&ring(share), line, LineCap::Round, level_color(level, k));
    }
    el().size(side, side)
        .center()
        .child(
            canvas(shape)
                .size(side, side)
                .absolute(0.0, 0.0)
                .a11y_hidden(),
        )
        .child(
            text(format!("{percent}%"))
                .font(k.ty.small_medium)
                .color(k.c.text_base)
                .nowrap(),
        )
}

/// The window as a bar, each part as wide as its share.
fn map(u: &UsageReport, k: &Kit) -> El {
    let segments = usage::bar(u).into_iter().map(|part| {
        let help = format!("{}: {} tokens", part.label, usage::tokens(part.tokens));
        let color = tone_color(part.tone, k);
        let segment = match part.tone {
            // What nobody named is hatched.
            Tone::Other => canvas_with(move |[w, h], _| hatch(w, h, color)),
            _ => el().fill(color),
        };
        segment
            .h_full()
            .min_w(2.0)
            .flex_basis(0.0)
            .grow(part.share.max(0.01))
            .help(help)
    });
    row()
        .role("img")
        .label(format!("Context: {}", usage::in_use(u, "tokens")))
        .w_full()
        .h(10.0)
        .gap(1.0)
        .clip_rounded(5.0)
        .fill(k.c.border_base)
        .children(segments)
}

fn hatch(w: f32, h: f32, color: Color) -> Shape {
    let mut shape = Shape::new().rect([0.0, 0.0, w, h], color.alpha(0.35));
    let mut x = -h;
    while x < w {
        // Cut at both ends, so no line leaves the segment.
        let (from, to) = (x.max(0.0), (x + h).min(w));
        shape = shape.line(
            [from, h - (from - x)],
            [to, h - (to - x)],
            1.5,
            LineCap::Butt,
            color,
        );
        x += 5.0;
    }
    shape
}

fn stats(u: &UsageReport, k: &Kit) -> Option<El> {
    let stat = |label: &str, value: String| {
        col()
            .grow(1.0)
            .child(quiet(k, label))
            .child(text(value).font(k.ty.ui_medium).color(k.c.text_base))
    };
    let spent = u
        .spent
        .map(|t| stat("Spent in this session", usage::tokens(t)));
    let cost = u
        .cost_micro_usd
        .map(|cost| stat("Cost", format!("${:.2}", cost as f64 / 1e6)));
    (spent.is_some() || cost.is_some())
        .then(|| row().w_full().gap(12.0).children(spent).children(cost))
}

fn line(part: &Part, k: &Kit) -> El {
    let color = tone_color(part.tone, k);
    let tokens = usage::tokens(part.tokens);
    let share = format!("{}%", part.share.round());
    let number = |words: &str, width: f32| {
        row().w(width).justify_end().child(
            text(words.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .nowrap()
                .a11y_hidden(),
        )
    };
    row()
        .role("listitem")
        .label(format!("{}: {tokens} tokens, {share}", part.label))
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().size(8.0, 8.0).radius(4.0).fill(color))
        .child(
            text(part.label.clone())
                .font(k.ty.small)
                .color(k.c.text_base)
                .truncate()
                .w(104.0)
                .a11y_hidden(),
        )
        .child(
            row()
                .grow(1.0)
                .h(4.0)
                .radius(2.0)
                .fill(k.c.border_base)
                .child(
                    el().h(4.0)
                        .radius(2.0)
                        .fill(color)
                        .flex_basis(0.0)
                        .grow(part.share),
                )
                .child(el().flex_basis(0.0).grow(100.0 - part.share)),
        )
        .child(number(&tokens, 40.0))
        .child(number(&share, 32.0))
}
