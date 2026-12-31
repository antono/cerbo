//! What the window itself asks and tells.

use rune::{Align, Cx, El, ScrollSpec, TextStyle, Tx, col, row, text};
use rune_kit::{Dialog, Kit, Toast, ToastRegion};

use crate::layout::Width;
use crate::talk::Shown;
use crate::toolbar::HEIGHT;
use crate::{Act, Colors, Shell, ToastKind, icons, widgets};

/// How far messages stay from the bottom, so that the round button of a page
/// (44 high, 16 from the bottom) can be pressed.
const TOASTS_BOTTOM: f32 = 72.0;
/// How far messages stay from the other edges.
const EDGE: f32 = 16.0;
/// The most lines a message shows of its reason.
const DETAIL_LINES: usize = 8;

pub(crate) fn questions(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) {
    if let Some((ask, _)) = &s.talk.confirm {
        let yes = if ask.danger {
            widgets::danger(k, ask.yes.clone())
        } else {
            widgets::primary(ask.yes.clone())
        };
        Question {
            key: "confirm",
            title: &ask.title,
            text: &ask.text,
            yes,
            more: Vec::new(),
        }
        .build(s, k, layer);
    } else if s.talk.quitting {
        let checks: Vec<_> = s.quit_checks().copied().collect();
        Question {
            key: "quit",
            title: "Quit Application?",
            text: "Are you sure you want to quit?",
            yes: widgets::danger(k, "Quit"),
            more: checks.iter().map(|c| (c.view)(s, cx)).collect(),
        }
        .build(s, k, layer);
    }
}

/// A question with "Cancel" and one way forward. Its keys are
/// [`Shell::answer_key`].
struct Question<'a> {
    key: &'static str,
    title: &'a str,
    text: &'a str,
    yes: rune_kit::Button,
    /// What features add to it.
    more: Vec<El>,
}

impl Question<'_> {
    fn build(self, s: &Shell, k: &Kit, layer: &mut Vec<El>) {
        let danger = k.ext::<Colors>().destructive;
        let mark = row()
            .size(40.0, 40.0)
            .center()
            .radius(20.0)
            .fill(danger.alpha(0.12))
            .child(
                text("!")
                    .font(TextStyle::new(20.0, 700.0).lh(24.0))
                    .color(danger),
            )
            .a11y_hidden();
        let line = |line: &str, font, color| {
            text(line.to_owned())
                .font(font)
                .color(color)
                // The reason may hold a long path.
                .wrap_anywhere()
                .align(Align::Center)
                .w_full()
        };
        let mut body = col()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(mark)
            .child(line(
                self.title,
                TextStyle::new(16.0, 600.0).lh(24.0),
                k.c.text_base,
            ));
        if !self.text.is_empty() {
            body = body.child(line(self.text, k.ty.ui.lh(20.0), k.c.text_muted));
        }
        // Equally wide, and below each other where their words have no room.
        let wide = |button: El| button.grow(1.0).flex_basis(100.0);
        let selected = |button: El, on: bool| {
            let button = wide(button).no_focus_ring();
            if on {
                button.outline(2.0, 0.0, k.c.border_focus)
            } else {
                button
            }
        };
        // With more buttons than these two, the focus shows which one it is.
        let plain = self.more.is_empty();
        let answer = |yes: bool| move |s: &mut Shell, tx: &mut Tx| s.answer(yes, tx);
        let cancel = widgets::secondary("Cancel")
            .on_press(answer(false))
            .build(k)
            .key(format!("{}-no", self.key))
            .autofocus();
        let go_on = self
            .yes
            .on_press(answer(true))
            .build(k)
            .key(format!("{}-yes", self.key));
        let buttons = if plain {
            [selected(cancel, !s.talk.yes), selected(go_on, s.talk.yes)]
        } else {
            [wide(cancel), wide(go_on)]
        };
        // The buttons keep their place in a low window, and the rest scrolls.
        let words = col()
            .key(format!("{}-words", self.key))
            .w_full()
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .w_full()
                    .px(20.0)
                    .pt(20.0)
                    .gap(16.0)
                    .child(body)
                    .children(self.more),
            );
        let buttons = row()
            .w_full()
            .flex_wrap()
            .px(20.0)
            .pt(16.0)
            .pb(20.0)
            .gap(8.0)
            .children(buttons);
        Dialog::alert(self.key, self.title.to_owned())
            .open(true)
            .fit()
            .width(400.0)
            .header(false)
            .click_outside(true)
            .child(words)
            .child(buttons)
            .on_close_tx(answer(false))
            .build(k, layer);
    }
}

/// Where messages are: away from the round button of a page, and from the
/// buttons at the end of a dialog. A press or the pointer on one is for the
/// message alone, also over a dialog, which stays open.
pub(crate) fn toasts(s: &Shell, k: &Kit) -> El {
    let region = ToastRegion::new();
    let region = match (s.dialog_open(), s.width()) {
        (false, _) => region.pin(None, None, Some(EDGE), Some(TOASTS_BOTTOM)),
        (true, Width::Narrow) => region.pin(None, Some(HEIGHT + EDGE), Some(EDGE), None),
        (true, _) => region.pin(Some(EDGE), None, None, Some(EDGE)),
    };
    let toasts = s.talk.toasts.iter();
    toasts
        .fold(region, |region, shown| region.toast(toast(shown, k)))
        .build(k)
}

fn toast(shown: &Shown, k: &Kit) -> El {
    let id = shown.id;
    let toast = &shown.toast;
    let line = |line: &str, font, color| {
        let line = text(line.to_owned()).font(font).color(color);
        line.wrap_anywhere().w_full()
    };
    // The status itself has these words as its name and description.
    let mut words = col().w_full().gap(4.0).a11y_hidden().child(line(
        &toast.title,
        k.ty.ui_medium.lh(20.0),
        k.c.text_base,
    ));
    if !toast.detail.is_empty() {
        let detail = line(&toast.detail, k.ty.ui, k.c.text_muted);
        let detail = detail.max_lines(DETAIL_LINES);
        words = words.child(detail.help_when_truncated(toast.detail.clone()));
    }
    let mut el = Toast::custom(format!("toast-{id}"), words)
        .on_close(move |s: &mut Shell| s.close_toast(id));
    let mark = match toast.kind {
        ToastKind::Info => None,
        ToastKind::Warning => Some((&icons::TRIANGLE_ALERT, k.c.warning.icon)),
        ToastKind::Error => Some((&icons::CIRCLE_ALERT, k.c.danger.icon)),
    };
    if let Some((mark, color)) = mark {
        el = el.lead(rune::icon(mark, 16.0).color(color));
    }
    if let Some((label, run)) = &toast.action {
        let run: Act = *run;
        el = el.action(k, label, true, move |s: &mut Shell, tx: &mut Tx| {
            s.act_on_toast(id, run, tx);
        });
    }
    el.build(k)
        .label(toast.title.clone())
        .description(toast.detail.clone())
        .on_press(|_: &mut Shell, tx: &mut Tx| tx.live_only())
        .focusable(false)
        .modal_exempt(true)
        // A click on the text leaves the focus where it is.
        .preserve_focus_on_press(true)
}
