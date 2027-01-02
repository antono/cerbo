//! The settings of the agents that belong to the tab: which one, and what its
//! new sessions start with.

use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::rpc::{AgentChoiceKind, AgentKind};
use cerbruno_shell::{Event, Lane, Shell, widgets};
use rune::{Cx, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, KitCx, Select, SelectAppearance, SelectOption};

use crate::chat::{self, Chat};
use crate::models::{self, For};
use crate::ui::{Panel, panel, quiet};
use crate::{choices, remember, status};

const ORDER: [AgentKind; 5] = [
    AgentKind::Opencode,
    AgentKind::Claude,
    AgentKind::Agilo,
    AgentKind::Codex,
    AgentKind::Antigravity,
];

/// What the agents may do in this vault, as the tooltip says it.
pub fn read_access(s: &mut Shell) {
    s.spawn_vault(
        Lane::Files,
        |backend, vault| {
            // The person's own settings, not the vault's.
            let dirs = backend.dirs();
            let host = agent::get_host(dirs, &vault.id);
            let level = match agent::get_permission(dirs, &vault.id) {
                AgentPermission::Read => "Read only",
                AgentPermission::Approve => "Ask first",
                AgentPermission::Auto => "Auto",
            };
            match host.paths.len() {
                _ if !host.enabled => level.to_owned(),
                1 => format!("{level}, 1 host path"),
                paths => format!("{level}, {paths} host paths"),
            }
        },
        |s, access, _| panel(s).access = Some(access),
    );
}

pub fn help(s: &Shell) -> String {
    match &s.get::<Panel>().access {
        Some(access) => format!("Agent settings · {access}"),
        None => "Agent settings".to_owned(),
    }
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let height = widgets::room(cx).1;
    let mut area = col()
        .key("agent-setup")
        .role("region")
        .label("Agent settings")
        .w_full()
        .max_h(height * 0.5)
        .scroll(ScrollSpec::default())
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base);
    if k.touch_controls() {
        // As for the list of sessions.
        area = area.shrink().min_h(0.0);
    }
    area.child(
        col()
            .w_full()
            .padding(12.0)
            .gap(10.0)
            .child(labelled(&k, "Agent", picker(s, &k, layer)))
            .child(
                row().child(
                    Button::new("Permission and access…")
                        .help("Permission, host access and MCP servers")
                        .variant(ButtonVariant::Outline)
                        .on_press(|s: &mut Shell, tx: &mut Tx| {
                            s.emit(Event::ShowAgentSettings, tx);
                        })
                        .build(&k)
                        .key("agent-access"),
                ),
            )
            .children(defaults(s, &k, layer)),
    )
}

fn labelled(k: &Kit, label: &str, field: El) -> El {
    row()
        .key(format!("agent-set-{}", label.to_lowercase()))
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(label)
                .w(56.0)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .a11y_hidden(),
        )
        .child(field)
}

fn picker(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> El {
    let chat = s.get::<Chat>();
    let agents = chat.agents.as_deref().unwrap_or_default();
    let listed = ORDER
        .iter()
        .filter_map(|kind| agents.iter().find(|a| a.agent == *kind));
    let options = listed.map(|a| {
        let (id, label) = (remember::name(a.agent), status::label(a.agent));
        if a.available {
            SelectOption::new(id, label)
        } else {
            SelectOption::new(id, format!("{label} · Not found")).disabled(true)
        }
    });
    let current = chat.agent().map(remember::name);
    Select::options("agent-picker", options)
        .current(current.as_deref())
        .label("Agent")
        .placeholder("No agent")
        .appearance(SelectAppearance::Field)
        .disabled(chat.agents.is_none())
        .fill()
        .match_trigger_width()
        .open_state(&s.get::<Panel>().picker, |s: &mut Shell| {
            &mut panel(s).picker
        })
        .on_choose(|s: &mut Shell, id: &str, _: &mut Tx| {
            if let Some(agent) = remember::agent(id) {
                remember::store(s, agent);
                chat::choose_agent(s, agent);
                chat::load_options(s);
            }
        })
        .build(k, layer)
}

/// What the agent's new sessions start with, once it is ready to start one.
fn defaults(s: &Shell, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let chat = s.get::<Chat>();
    let agent = chat.agent().filter(|agent| !chat.is_signed_out(*agent))?;
    let body = col()
        .w_full()
        .gap(8.0)
        .child(el().w_full().h(1.0).fill(k.c.border_base))
        .child(
            text("Model and effort of new sessions")
                .role("heading")
                .font(k.ty.small_medium)
                .color(k.c.text_base),
        );
    let Some((_, info)) = chat.options.as_ref().filter(|(of, _)| *of == agent) else {
        let words = quiet(k, "Loading…").role("status").key("agent-set-loading");
        return Some(body.child(words));
    };
    let of = For::New(agent);
    let list = |kind| choices::for_settings(info, kind);
    let stored = |kind| choices::stored(&info.defaults, kind);
    let model = models::pick_model(
        s,
        of,
        list(AgentChoiceKind::Model),
        stored(AgentChoiceKind::Model).to_owned(),
        k,
        layer,
    );
    let effort = models::pick_effort(
        s,
        of,
        list(AgentChoiceKind::Effort),
        stored(AgentChoiceKind::Effort),
        k,
        layer,
    );
    let mut body = body
        .child(labelled(k, "Model", model))
        .child(labelled(k, "Effort", effort));
    if !info.known {
        body = body.child(
            quiet(
                k,
                "The agent's models and effort levels are listed after its first session.",
            )
            .key("agent-set-unknown"),
        );
    }
    if chat.options_saved {
        let words = quiet(k, "Saved. New sessions start with these.").role("status");
        body = body.child(words.key("agent-set-saved"));
    }
    Some(body)
}
