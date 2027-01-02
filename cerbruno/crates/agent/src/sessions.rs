//! The list of the vault's sessions under the header.

use cerbo_core::rpc::SessionInfo;
use cerbruno_shell::{Colors, Shell, icons, widgets};
use chrono::Utc;
use rune::{Cx, El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Kit, KitCx};

use crate::chat::{self, Chat};
use crate::ui::{panel, quiet, tool};
use crate::{message, status};

pub fn view(s: &Shell, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let chat = s.get::<Chat>();
    let mut list = col()
        .key("agent-session-list")
        .role("menu")
        .label("Sessions")
        .w_full()
        .max_h(260.0)
        .padding(4.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .scroll(ScrollSpec::default());
    if k.touch_controls() {
        // The sheet of a phone is low, and the field below must stay in it.
        list = list.shrink().min_h(0.0);
    }
    if chat.sessions.is_empty() {
        return list.child(quiet(&k, "No sessions yet.").px(8.0).py(6.0));
    }
    let shown = chat.open.as_deref();
    list.children(chat.sessions.iter().map(|info| entry(info, shown, &k)))
}

fn entry(info: &SessionInfo, shown: Option<&str>, k: &Kit) -> El {
    let title = match message::title(&info.title) {
        title if title.is_empty() => "New session".to_owned(),
        title => title,
    };
    let is_shown = shown == Some(info.id.as_str());
    let about = format!(
        "{} · {} · {}",
        status::label(info.agent),
        status::state_word(info.state),
        status::age(&info.updated_at, Utc::now()),
    );
    let accent = k.ext::<Colors>().accent;
    let id = info.id.clone();
    let mut open = row()
        .key(format!("agent-session-{id}"))
        .role("menuitem")
        .label(format!("{title}, {about}"))
        .checked(is_shown)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .px(8.0)
        .py(5.0)
        .min_h(widgets::target(k, 0.0))
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(accent)
        .focusable(true)
        .on_press(move |s: &mut Shell| {
            panel(s).sessions = false;
            s.get_mut::<Chat>().error = None;
            chat::show_session(s, id.clone());
        })
        .child(
            col()
                .shrink()
                .min_w(0.0)
                .child(
                    text(title.as_str())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .truncate()
                        .a11y_hidden(),
                )
                .child(
                    text(about)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .a11y_hidden(),
                ),
        );
    if is_shown {
        open = open.fill(accent);
    }
    let line = row().w_full().gap(4.0).center_y().child(open);
    if status::is_live(info.state) {
        return line;
    }
    let id = info.id.clone();
    line.child(
        tool(k, &icons::TRASH2, format!("Delete session {title}"))
            .help("Delete")
            .on_press(move |s: &mut Shell, _: &mut Tx| chat::delete_session(s, id.clone()))
            .build(k)
            .key(format!("agent-session-delete-{}", info.id)),
    )
}
