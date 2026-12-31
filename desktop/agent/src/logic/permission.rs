//! What the agent may do in a vault and outside it, and how approvals read.

use cerbo_core::agent::AgentPermission;
use cerbo_core::agent_mcp::{McpServerInfo, McpSource};
use cerbo_core::host_access::{HostPath, HostSettings};
use cerbo_core::rpc::{ApprovalInfo, ApprovalOutcome, SessionInfo};

/// The most restricted first.
pub const ALL: [AgentPermission; 3] = [AgentPermission::Read, AgentPermission::Approve, AgentPermission::Auto];

pub fn label(level: AgentPermission) -> &'static str {
    match level {
        AgentPermission::Read => "Read Only",
        AgentPermission::Approve => "Ask First",
        AgentPermission::Auto => "Auto",
    }
}

pub fn hint(level: AgentPermission) -> &'static str {
    match level {
        AgentPermission::Read => "The agent can read pages but not change them.",
        AgentPermission::Approve => "The agent asks you before each change.",
        AgentPermission::Auto => "The agent changes pages, runs commands and uses your tools without asking.",
    }
}

/// What to tell before the agent may do more; `None` when it may do less.
pub fn widening(from: AgentPermission, to: AgentPermission) -> Option<&'static str> {
    let rank = |level| ALL.iter().position(|l| *l == level);
    (rank(to) > rank(from)).then_some(match to {
        AgentPermission::Auto => {
            "Edits, commands and calls of your own tools (ssh and your MCP servers included) will run without asking. \
             You can review what happened afterwards in the feed."
        }
        _ => "The agent will be able to propose changes to pages. Each change waits for your approval.",
    })
}

// ── Files outside the vault ────────────────────────────────────────────────

pub const HOST_ON: &str = "The agent will be able to read, and where you allow it write, files outside this vault. \
    Paths on your list open without asking; any other path asks you for each action. \
    Your credentials (~/.ssh, ~/.gnupg, ~/.aws) and Cerbo’s own files stay closed.\n\n\
    This reduces isolation: keep the list short.";
pub const HOST_OFF: &str = "Off: the agent can only reach this vault. \
    Turn it on to let it read, and where you allow it write, files elsewhere.";

pub fn write_warning(path: &str) -> String {
    format!("The agent will be able to create and replace files under {path} without asking.")
}

pub fn mode(path: &HostPath) -> &'static str {
    if path.write { "read and write" } else { "read only" }
}

/// `None` while it is off.
pub fn host_summary(host: &HostSettings) -> Option<String> {
    host.enabled.then(|| match host.paths.len() {
        0 => "Host access on: every path asks".into(),
        1 => "Host access on: 1 allowed path, others ask".into(),
        n => format!("Host access on: {n} allowed paths, others ask"),
    })
}

/// "Agent Settings · Ask First, 2 host paths", for the button's tooltip.
pub fn settings_hint(level: AgentPermission, host: &HostSettings) -> String {
    let paths = host.enabled.then(|| match host.paths.len() {
        1 => ", 1 host path".into(),
        n => format!(", {n} host paths"),
    });
    format!("Agent Settings · {}{}", label(level), paths.unwrap_or_default())
}

// ── MCP servers ────────────────────────────────────────────────────────────

pub fn mcp_source(server: &McpServerInfo) -> String {
    let from = match &server.source {
        McpSource::ClaudeUser => "Claude user".into(),
        McpSource::ClaudePlugin { plugin } => format!("Claude plugin {plugin}"),
        McpSource::Opencode => "OpenCode".into(),
    };
    format!("{from} · {}", server.transport)
}

/// "1 of 2 on"; empty without servers, which the description of the group says.
pub fn mcp_summary(servers: &[McpServerInfo]) -> String {
    match (servers.iter().filter(|s| s.enabled).count(), servers.len()) {
        (_, 0) => String::new(),
        (0, all) => format!("All {all} off"),
        (on, all) => format!("{on} of {all} on"),
    }
}

// ── The sandbox ────────────────────────────────────────────────────────────

/// What a session without its full protection says over the chat.
pub fn exposed(session: &SessionInfo) -> Option<&str> {
    // A sandbox with a warning has a title of its own: the warning.
    let title = if session.sandboxed { session.warning.as_deref() } else { Some("The agent runs without a sandbox") };
    title.filter(|t| !t.is_empty())
}

/// The whole of it for the settings: what it means and where it is set.
pub fn exposure(session: &SessionInfo) -> Option<&str> {
    let told = session.warning.as_deref().filter(|w| !w.is_empty());
    let known = "The agent runs without a sandbox: it can read and write every file you can.";
    told.or((!session.sandboxed).then_some(known))
}

// ── Approvals ──────────────────────────────────────────────────────────────

/// What the agent asks to do.
pub fn heading(asked: &ApprovalInfo) -> String {
    match asked.action.as_str() {
        "tool" => return format!("Use tool: {}", asked.tool_title.as_ref().unwrap_or(&asked.summary)),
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
    }
    .into()
}

/// The end of an approval in words, and its style class.
pub fn outcome(outcome: ApprovalOutcome) -> (&'static str, &'static str) {
    match outcome {
        ApprovalOutcome::Approved => ("Applied", "approved"),
        ApprovalOutcome::Rejected => ("Rejected", "rejected"),
        ApprovalOutcome::TimedOut => ("Timed out", "timed-out"),
        ApprovalOutcome::Cancelled => ("Cancelled", "cancelled"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentPermission::{Approve, Auto, Read};
    use cerbo_core::rpc::{AgentKind, SessionState};

    #[test]
    fn only_more_freedom_is_asked_about() {
        for (from, to) in [(Read, Auto), (Read, Approve), (Approve, Auto)] {
            assert!(widening(from, to).is_some());
            assert!(widening(to, from).is_none());
        }
        assert!(ALL.iter().all(|l| widening(*l, *l).is_none()));
        let auto = widening(Read, Auto).unwrap();
        assert!(["without asking", "commands", "ssh"].iter().all(|w| auto.contains(w)));
        assert!(widening(Read, Approve).unwrap().contains("approval"));
    }

    fn host(enabled: bool, paths: &[(&str, bool)]) -> HostSettings {
        let paths = paths.iter().map(|(p, write)| HostPath { path: p.into(), write: *write }).collect();
        HostSettings { enabled, paths }
    }

    #[test]
    fn host_access_is_told_while_it_is_on() {
        assert_eq!(host_summary(&host(false, &[("/a", true)])), None);
        assert_eq!(host_summary(&host(true, &[])).unwrap(), "Host access on: every path asks");
        assert_eq!(host_summary(&host(true, &[("/a", false)])).unwrap(), "Host access on: 1 allowed path, others ask");
        assert_eq!(settings_hint(Read, &host(false, &[])), "Agent Settings · Read Only");
        let two = host(true, &[("/a", false), ("/b", true)]);
        assert_eq!(settings_hint(Auto, &two), "Agent Settings · Auto, 2 host paths");
        assert_eq!(two.paths.iter().map(mode).collect::<Vec<_>>(), ["read only", "read and write"]);
        assert!(write_warning("/data/137").contains("/data/137"));
    }

    #[test]
    fn mcp_servers_are_counted() {
        let server = |enabled| McpServerInfo {
            name: "s".into(),
            source: McpSource::ClaudePlugin { plugin: "p137".into() },
            transport: "stdio".into(),
            claude_name: "s".into(),
            enabled,
        };
        assert_eq!(mcp_summary(&[]), "");
        assert_eq!(mcp_summary(&[server(false), server(false)]), "All 2 off");
        assert_eq!(mcp_summary(&[server(true), server(false)]), "1 of 2 on");
        assert_eq!(mcp_source(&server(true)), "Claude plugin p137 · stdio");
    }

    #[test]
    fn a_session_without_protection_is_told_in_short_and_whole() {
        let session = |sandboxed, warning: Option<&str>| SessionInfo {
            id: "s137".into(),
            vault: "v1".into(),
            agent: AgentKind::Opencode,
            title: String::new(),
            state: SessionState::Idle,
            created_at: String::new(),
            updated_at: String::new(),
            resumable: false,
            sandboxed,
            warning: warning.map(Into::into),
            choices: vec![],
        };
        let told = |s: SessionInfo| (exposed(&s).map(str::to_owned), exposure(&s).map(str::to_owned));
        assert_eq!(told(session(true, None)), (None, None));
        let (short, whole) = told(session(false, Some("No sandbox (agents.toml): it can read every file.")));
        assert_eq!(short.as_deref(), Some("The agent runs without a sandbox"));
        assert_eq!(whole.as_deref(), Some("No sandbox (agents.toml): it can read every file."));
        assert!(told(session(false, None)).1.unwrap().contains("every file you can"));
        // Any other warning is never kept back.
        let odd = Some("The sandbox lets port 137 through".to_owned());
        assert_eq!(told(session(true, odd.as_deref())), (odd.clone(), odd));
    }

    #[test]
    fn an_approval_says_what_it_is_about() {
        let mut asked = ApprovalInfo {
            id: 137,
            vault: String::new(),
            vault_name: String::new(),
            agent: String::new(),
            action: "host read".into(),
            session: None,
            tool_title: Some("rm x".into()),
            tool_kind: None,
            page: None,
            summary: "s".into(),
            diff: None,
            requested: 0,
            deadline: 0,
        };
        assert_eq!(heading(&asked), "Read a file outside the vault");
        asked.action = "tool".into();
        assert_eq!(heading(&asked), "Use tool: rm x");
        asked.action = "new one".into();
        assert_eq!(heading(&asked), "new one");
    }
}
