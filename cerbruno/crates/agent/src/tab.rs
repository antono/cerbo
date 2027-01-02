//! The Agent tab from its header down to the composer.

use cerbo_core::rpc::{AgentInfo, AgentKind};
use cerbruno_shell::{LinkStatus, Shell, icons, selectable, widgets};
use rune::{Cx, El, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, KitCx, Spinner};

use crate::chat::{self, Chat};
use crate::ui::{self, Panel, panel, quiet, tool};
use crate::{feed_view, field, models, sessions, settings, status};
use status::Screen;

/// The tab shows less over the keyboard in a window with less height than this.
const CRAMPED: f32 = 500.0;

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let chat = s.get::<Chat>();
    let panel = s.get::<Panel>();
    let screen = status::screen(s.link(), chat.agents.as_deref(), chat.chosen);
    let mut body = col()
        .key("agent-tab")
        // What comes in moves the rest at once, never over it.
        .instant_changes()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .on_drop_files(|s: &mut Shell, files: &[std::path::PathBuf], _: &mut Tx| {
            field::attach(s, files.to_vec());
        });
    // An on-screen keyboard leaves a small phone room for the feed and the
    // field only.
    let typing = chat.composer.edit.focused && cx.keyboard_inset() > 0.0;
    if typing && screen == Screen::Chat && widgets::room(cx).1 < CRAMPED {
        return body
            .child(feed_view::view(s, cx, layer))
            .children(chat.error.as_deref().map(|e| error(&k, e)))
            .child(field::view(s, cx, layer));
    }
    body = body.child(header(s, &k));
    if let LinkStatus::Connected {
        note: Some(note), ..
    } = s.link()
    {
        body = body.child(band(&k, note.clone()).role("status"));
    }
    if panel.sessions {
        body = body.child(sessions::view(s, cx));
    }
    if panel.settings {
        body = body.child(settings::view(s, cx, layer));
    }
    match &screen {
        Screen::Chat => body
            .children(models::row_of(s, cx, layer))
            .children(sandbox_warning(chat, &k))
            .child(feed_view::view(s, cx, layer))
            .children(chat.error.as_deref().map(|e| error(&k, e)))
            .child(field::view(s, cx, layer)),
        Screen::Unreachable => body.child(empty(s, &screen, cx)),
        _ => body
            .child(empty(s, &screen, cx))
            .children(chat.error.as_deref().map(|e| error(&k, e))),
    }
}

fn header(s: &Shell, k: &Kit) -> El {
    let chat = s.get::<Chat>();
    let panel = s.get::<Panel>();
    let agent = chat.agent().map_or("No agent", status::label);
    let (words, dot) = match s.link() {
        LinkStatus::Connected { .. } => ("Connected", rune::Color::srgb(0x22c55e)),
        LinkStatus::Connecting => ("Connecting…", k.c.icon_muted),
        LinkStatus::Unavailable(_) => ("Not connected", k.c.icon_muted),
    };
    let ready = matches!(
        status::screen(s.link(), chat.agents.as_deref(), chat.chosen),
        Screen::Chat
    );
    row()
        .key("agent-header")
        .w_full()
        // The line below belongs to the height.
        .h(widgets::target(k, 39.0) + 1.0)
        .pl(12.0)
        .pr(6.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(
            text(agent)
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .truncate(),
        )
        .child(
            row()
                .role("status")
                .label(words)
                .gap(5.0)
                .center_y()
                .shrink()
                .min_w(0.0)
                .child(el().size(7.0, 7.0).radius(3.5).fill(dot))
                .child(
                    text(words)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .a11y_hidden(),
                ),
        )
        .child(el().grow(1.0))
        .child(
            tool(k, &icons::PLUS, "New session")
                .disabled(!ready || chat.is_creating())
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    chat::new_session(s, None);
                    tx.focus_when_shown(field::FIELD, true);
                })
                .build(k)
                .key("agent-new"),
        )
        .child(
            tool(k, &icons::HISTORY, "Sessions")
                .expanded(panel.sessions)
                .on_press(|s: &mut Shell| {
                    let panel = ui::panel(s);
                    panel.sessions = !panel.sessions;
                    if panel.sessions {
                        chat::refresh_sessions(s);
                    }
                })
                .build(k)
                .key("agent-sessions"),
        )
        .child(
            tool(k, &icons::SETTINGS, "Agent settings")
                .help(settings::help(s))
                .expanded(panel.settings)
                .on_press(|s: &mut Shell| {
                    let panel = ui::panel(s);
                    panel.settings = !panel.settings;
                    if panel.settings {
                        chat::load_options(s);
                    }
                })
                .build(k)
                .key("agent-settings"),
        )
}

/// A strip across the tab with something to know.
fn band(k: &Kit, words: String) -> El {
    row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .items_start()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(quiet(k, words).shrink().grow(1.0))
}

fn sandbox_warning(chat: &Chat, k: &Kit) -> Option<El> {
    let info = chat.info()?;
    if info.sandboxed && info.warning.is_none() {
        return None;
    }
    let words = info.warning.clone();
    let words = words.unwrap_or_else(|| "The agent runs without a sandbox.".to_owned());
    let colors = k.ext::<cerbruno_shell::Colors>().temporary;
    Some(
        row()
            .key("agent-sandbox")
            .role("alert")
            .w_full()
            .px(12.0)
            .py(6.0)
            .gap(8.0)
            .items_start()
            .fill(colors.bg)
            .border_sides([0.0, 0.0, 1.0, 0.0], colors.border)
            .child(
                icon(&icons::TRIANGLE_ALERT, 14.0)
                    .color(colors.fg)
                    .a11y_hidden(),
            )
            .child(
                text(words)
                    .font(k.ty.small)
                    .color(colors.fg)
                    .wrap()
                    .shrink()
                    .grow(1.0),
            ),
    )
}

fn error(k: &Kit, words: &str) -> El {
    let words = text(words.to_owned())
        .key("agent-error")
        .role("alert")
        .w_full()
        .px(12.0)
        .py(6.0)
        .font(k.ty.small)
        .color(k.c.danger.fg)
        .wrap()
        .wrap_anywhere();
    selectable(words, k)
}

// ── In place of the chat ─────────────────────────────────────────────────────

fn empty(s: &Shell, screen: &Screen, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let body = match screen {
        Screen::Chat => col(),
        Screen::Connecting => col()
            .center()
            .gap(10.0)
            .child(Spinner::new().size(18.0).build(&k))
            .child(quiet(&k, "Connecting to the Cerbo daemon…").role("status")),
        Screen::Unreachable => unreachable(s, &k),
        Screen::NoAgent => no_agent(s.get::<Chat>(), &k),
        Screen::SignedOut(AgentKind::Agilo) => (s.services().agent_setup)(s, cx),
        Screen::SignedOut(agent) => signed_out(*agent, &k),
    };
    col()
        .key("agent-empty")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().px(16.0).py(24.0).gap(10.0).child(body))
}

fn heading(k: &Kit, words: String) -> El {
    text(words)
        .role("heading")
        .font(k.ty.ui_medium)
        .color(k.c.text_base)
        .wrap()
}

fn button(k: &Kit, key: &str, label: &str, act: fn(&mut Shell)) -> El {
    row().child(
        Button::new(label)
            .variant(ButtonVariant::Outline)
            .on_press(act)
            .build(k)
            .key(key),
    )
}

fn unreachable(s: &Shell, k: &Kit) -> El {
    let reason = match s.link() {
        LinkStatus::Unavailable(reason) => reason.clone(),
        _ => String::new(),
    };
    col()
        .w_full()
        .gap(10.0)
        .child(heading(k, "The Cerbo daemon is not reachable".to_owned()))
        .child(quiet(
            k,
            "The agent runs in the background daemon, cerboid. Cerbo tried to start it and could not connect.",
        ))
        .child(quiet(k, reason).color(k.c.danger.fg).wrap_anywhere())
        .child(button(k, "agent-retry", "Retry", |s| s.retry_link()))
}

/// Look again for agents and for who is signed in.
fn check_again(s: &mut Shell) {
    panel(s).models = None;
    chat::load_agents(s);
}

fn no_agent(chat: &Chat, k: &Kit) -> El {
    let agents = chat.agents.iter().flatten().map(|a: &AgentInfo| {
        let command = status::command(a.agent);
        let reason = a.reason.clone().unwrap_or_default();
        col()
            .role("listitem")
            .label(command)
            .gap(2.0)
            .child(text(command).font(k.ty.mono).color(k.c.text_base))
            .child(quiet(k, reason).wrap_anywhere())
    });
    col()
        .w_full()
        .gap(10.0)
        .child(heading(k, "No agent installed".to_owned()))
        .child(quiet(
            k,
            "Install one of these, then check again. Cerbo looks for the command on your PATH.",
        ))
        .child(col().role("list").w_full().gap(8.0).children(agents))
        .child(button(k, "agent-check", "Check again", check_again))
}

fn signed_out(agent: AgentKind, k: &Kit) -> El {
    let name = status::label(agent);
    let hint = status::sign_in_hint(agent);
    col()
        .w_full()
        .gap(10.0)
        .child(heading(k, format!("{name} is not signed in")))
        .child(quiet(
            k,
            format!("Sign in from a terminal: {hint}. Then check again."),
        ))
        .child(button(k, "agent-check", "Check again", check_again))
}
