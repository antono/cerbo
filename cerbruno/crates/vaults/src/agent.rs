//! The agent settings: what agents may do in the open vault, which files
//! outside it and which MCP servers they get, and the API of Agilo.

use cerbo_core::CerboContext;
use cerbo_core::agent::{self, AgentPermission};
use cerbo_core::agent_mcp::McpServerInfo;
use cerbo_core::host_access::HostSettings;
use cerbruno_backend::VaultSession;
use cerbruno_shell::{Confirm, Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx};
use rune_kit::{Kit, KitCx, RadioGroup, RadioItem};

use crate::{agilo, host, mcp, parts, slot};

#[derive(Default)]
pub(crate) struct Settings {
    /// Of the open vault; `None` while they are read.
    pub read: Option<Read>,
    /// The folder the person types to allow it.
    pub folder: TextEdit,
    pub folder_write: bool,
    /// About the last allowed folder, such as that it is very wide.
    pub warning: Option<String>,
    pub mcp_saved: bool,
    error: Option<String>,
}

pub(crate) struct Read {
    pub permission: AgentPermission,
    pub host: HostSettings,
    /// Or why the switches of the vault cannot be read.
    pub servers: Result<Vec<McpServerInfo>, String>,
}

pub(crate) fn show(s: &mut Shell, tx: &mut Tx) {
    slot::show(s, Settings::default(), tx);
    agilo::load(s);
    change(s, |_, _| Ok(()), |_, ()| {});
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    slot::hide::<Settings>(s);
}

fn read(dirs: &CerboContext, vault: &VaultSession) -> Read {
    Read {
        permission: agent::get_permission(dirs, &vault.id),
        host: agent::get_host(dirs, &vault.id),
        servers: mcp::list(&vault.root),
    }
}

/// Store something for the open vault, then show what is stored now, also
/// when that failed.
pub(crate) fn change<T: Send + 'static>(
    s: &mut Shell,
    store: impl FnOnce(&CerboContext, &VaultSession) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(&mut Settings, T) + Send + 'static,
) {
    if s.vault().is_none() {
        return;
    }
    if let Some(settings) = slot::get_mut::<Settings>(s) {
        settings.error = None;
        settings.mcp_saved = false;
    }
    s.spawn_vault(
        Lane::Files,
        move |b, vault| {
            let stored = store(b.dirs(), vault);
            (stored, read(b.dirs(), vault))
        },
        move |s, (stored, now), _| {
            let Some(settings) = slot::get_mut::<Settings>(s) else {
                return;
            };
            settings.read = Some(now);
            match stored {
                Ok(answer) => done(settings, answer),
                Err(e) => settings.error = Some(e),
            }
        },
    );
}

// The permission.

const LEVELS: [AgentPermission; 3] = [
    AgentPermission::Read,
    AgentPermission::Approve,
    AgentPermission::Auto,
];

fn level_label(level: AgentPermission) -> &'static str {
    match level {
        AgentPermission::Read => "Read only",
        AgentPermission::Approve => "Ask first",
        AgentPermission::Auto => "Auto",
    }
}

fn level_hint(level: AgentPermission) -> &'static str {
    match level {
        AgentPermission::Read => "The agent can read pages but not change them.",
        AgentPermission::Approve => "The agent asks you before each change.",
        AgentPermission::Auto => {
            "The agent changes pages, runs commands and uses your tools without asking."
        }
    }
}

/// What to know before the agent gets this level, if it is more than `now`.
fn widening(now: AgentPermission, level: AgentPermission) -> Option<&'static str> {
    let rank = |level| LEVELS.iter().position(|l| *l == level);
    if rank(level) <= rank(now) {
        return None;
    }
    match level {
        AgentPermission::Read => None,
        AgentPermission::Approve => Some(
            "The agent will be able to propose changes to pages. Each change waits for your approval.",
        ),
        AgentPermission::Auto => Some(
            "Edits, commands and calls of your own tools (ssh and your MCP servers included) will run without asking. You can review what happened afterwards in the feed.",
        ),
    }
}

fn choose_level(s: &mut Shell, level: AgentPermission) {
    let read = slot::get::<Settings>(s).and_then(|settings| settings.read.as_ref());
    let Some(now) = read.map(|read| read.permission).filter(|now| *now != level) else {
        return;
    };
    let store = move |s: &mut Shell| {
        change(
            s,
            move |dirs, vault| agent::set_permission(dirs, &vault.id, level),
            |_, ()| {},
        );
    };
    let Some(warning) = widening(now, level) else {
        return store(s);
    };
    let ask = Confirm {
        title: "Let the agent do more?".into(),
        text: format!("{} to {}. {warning}", level_label(now), level_label(level)),
        yes: "Allow".into(),
        danger: false,
    };
    s.confirm(ask, move |s, _| store(s));
}

fn permission_view(now: AgentPermission, k: &Kit) -> El {
    let mut group = RadioGroup::new()
        .key("vaults-agent-may")
        .label("Agent may")
        .hide_label();
    for level in LEVELS {
        let item = RadioItem::new(level_label(level), now == level)
            .key(format!("vaults-agent-may-{level:?}").to_lowercase())
            .description(level_hint(level))
            .on_select(move |s: &mut Shell| choose_level(s, level));
        group = group.item(item);
    }
    parts::section("Agent may", None, k).child(group.build(k))
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(settings) = slot::get::<Settings>(s) else {
        return;
    };
    let k = cx.kit();
    let mut body = Vec::new();
    match (&settings.read, s.vault()) {
        (Some(read), Some(_)) => {
            body.push(permission_view(read.permission, &k));
            // An app on a phone sees no files but its own.
            if !s.is_mobile() {
                body.push(host::view(settings, &read.host, &k));
            }
            body.push(mcp::view(settings, &read.servers, &k));
        }
        (None, Some(_)) => body.push(parts::hint(&k, "Loading…")),
        _ => body.push(parts::hint(
            &k,
            "Open a vault to say what agents may do in it.",
        )),
    }
    body.extend(settings.error.as_ref().map(|e| parts::error(&k, e)));
    body.push(agilo::view(s, true, &k));
    let close_button = widgets::primary("Close")
        .on_press(close)
        .build(&k)
        .key("vaults-agent-close");
    widgets::dialog("vaults-agent", "Agent settings")
        .width(600.0)
        .body_scrollable(true)
        .child(parts::body(body).gap(22.0))
        .footer(widgets::footer(&k, "Esc to close", [close_button]))
        .on_close_tx(close)
        .build(&k, layer);
}

#[cfg(test)]
mod tests {
    use AgentPermission::{Approve, Auto, Read};

    use super::*;

    #[test]
    fn only_more_rights_are_asked_about() {
        assert!(widening(Read, Approve).is_some());
        assert!(widening(Read, Auto).is_some());
        assert!(widening(Approve, Auto).is_some());
        for (now, level) in [(Auto, Approve), (Auto, Read), (Approve, Read), (Read, Read)] {
            assert_eq!(widening(now, level), None);
        }
    }
}
