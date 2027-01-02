//! Which of this computer's MCP servers the agents get in the open vault.

use std::path::Path;

use cerbo_core::agent_mcp::{self, McpHostPaths, McpServerInfo, McpSource};
use cerbo_core::rpc::AgentKind;
use cerbruno_shell::Shell;
use rune::{El, col, row, text};
use rune_kit::{ControlSize, Kit, Switch};

use crate::agent::{Settings, change};
use crate::parts;

/// The servers of every agent that has a setup of its own on this computer. A
/// name has one switch in the vault, so it is listed once.
pub(crate) fn list(vault: &Path) -> Result<Vec<McpServerInfo>, String> {
    let paths = McpHostPaths::from_env();
    let mut servers = agent_mcp::list(AgentKind::Claude, &paths, vault)?;
    for server in agent_mcp::list(AgentKind::Opencode, &paths, vault)? {
        if servers.iter().all(|s| s.name != server.name) {
            servers.push(server);
        }
    }
    Ok(servers)
}

fn source(source: &McpSource) -> String {
    match source {
        McpSource::ClaudeUser => "Claude user".to_owned(),
        McpSource::ClaudePlugin { plugin } => format!("Claude plugin {plugin}"),
        McpSource::Opencode => "OpenCode".to_owned(),
    }
}

fn summary(servers: &[McpServerInfo]) -> String {
    let on = servers.iter().filter(|s| s.enabled).count();
    match (servers.len(), on) {
        (0, _) => "None in this computer’s setup".to_owned(),
        (all, 0) => format!("All {all} off"),
        (all, on) => format!("{on} of {all} on"),
    }
}

pub(crate) fn view(
    settings: &Settings,
    servers: &Result<Vec<McpServerInfo>, String>,
    k: &Kit,
) -> El {
    let title = "MCP servers";
    let servers = match servers {
        Ok(servers) => servers,
        Err(e) => return parts::section(title, None, k).child(parts::error(k, e)),
    };
    let section = parts::section(title, Some(summary(servers)), k);
    if servers.is_empty() {
        return section.child(parts::hint(
            k,
            "The Claude Code and OpenCode setups of this computer have no MCP servers. Cerbo’s own is always there.",
        ));
    }
    let note = if settings.mcp_saved {
        parts::hint(k, "Saved in the vault. New sessions get these.").role("status")
    } else {
        parts::hint(
            k,
            "Kept in the vault’s mcp.toml. New sessions get the ones that are on.",
        )
    };
    let rows = servers.iter().map(|server| server_row(server, k));
    section
        .child(
            col()
                .role("list")
                .label(title)
                .w_full()
                .gap(6.0)
                .children(rows),
        )
        .child(note)
}

fn server_row(server: &McpServerInfo, k: &Kit) -> El {
    let name = server.name.clone();
    let on = !server.enabled;
    let from = format!("{} · {}", source(&server.source), server.transport);
    let toggle = move |s: &mut Shell| {
        let name = name.clone();
        change(
            s,
            move |_, vault| agent_mcp::set_switch(&vault.root, &name, on),
            |settings, ()| settings.mcp_saved = true,
        );
    };
    row()
        .key(format!("vaults-mcp-{}", server.name))
        .role("listitem")
        .label(format!("{}, {from}", server.name))
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            // Where it is from goes below a name that leaves no room.
            row()
                .grow(1.0)
                .min_w(0.0)
                .flex_wrap()
                .gaps(2.0, 8.0)
                .center_y()
                .child(
                    text(server.name.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    text(from)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .grow(1.0)
                        .min_w(120.0),
                ),
        )
        .child(
            Switch::new(server.enabled)
                .key(format!("vaults-mcp-switch-{}", server.name))
                .label(format!("Give the agent {}", server.name))
                .hide_label()
                .control_size(ControlSize::Small)
                .on_toggle(toggle)
                .build(k),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(enabled: bool) -> McpServerInfo {
        McpServerInfo {
            name: "notes".into(),
            source: McpSource::Opencode,
            transport: "stdio".into(),
            claude_name: "notes".into(),
            enabled,
        }
    }

    #[test]
    fn the_summary_counts_what_is_on() {
        assert_eq!(summary(&[]), "None in this computer’s setup");
        assert_eq!(summary(&[server(false), server(false)]), "All 2 off");
        assert_eq!(summary(&[server(true), server(false)]), "1 of 2 on");
    }

    #[test]
    fn a_plugin_is_named() {
        let plugin = McpSource::ClaudePlugin {
            plugin: "tools".into(),
        };
        assert_eq!(source(&plugin), "Claude plugin tools");
    }
}
