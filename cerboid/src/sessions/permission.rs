//! Mapping an agent's tool permission requests to the vault's agent
//! permission (design D3, change `auto-mode-skips-approvals`).
//!
//! The agent asks permission for its own tools with `session/request_permission`.
//! Under `read` and `approve` every such request becomes an approval card for
//! the person. Under `auto` every request is allowed without asking, whatever
//! the tool: shell commands (in the sandbox or not), the web, the user's own
//! MCP servers, tools this code does not recognise. The person chose `auto`
//! knowing the agent holds their ssh-agent and MCP accounts; the switch to it
//! says so.
//!
//! What goes back to the agent is `allow_once` or `reject_once`, never an
//! `always` option: a permission is decided again each time, so a switch back
//! to `approve` holds from the next request.

use crate::acp::{PermissionKind, PermissionOption, ToolCallUpdate, ToolKind};
use cerbo_core::agent::AgentPermission;
use cerbo_core::rpc::ApprovalOutcome;

/// What to do with a tool permission request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Allow it without asking a person.
    Allow,
    /// Show a card and wait for a person.
    Ask,
}

/// The decision for `_tool` under the vault's `mode`: `auto` allows every
/// tool, `read` and `approve` ask for every tool.
pub fn decide(mode: AgentPermission, _tool: &ToolCallUpdate) -> Decision {
    if mode == AgentPermission::Auto { Decision::Allow } else { Decision::Ask }
}

/// The word shown in a card for a tool kind.
pub fn kind_word(kind: Option<&ToolKind>) -> String {
    kind.map_or("other", ToolKind::as_str).to_string()
}

/// The option to answer with for a person's (or the clock's) decision: the id
/// of the first `allow_once` option for an approval, of the first
/// `reject_once` for a rejection or a timeout. `None` means answer
/// `cancelled`: no suitable option is offered, or the session ended.
/// An `always` option is never chosen.
pub fn option_for(outcome: ApprovalOutcome, options: &[PermissionOption]) -> Option<String> {
    let wanted = match outcome {
        ApprovalOutcome::Approved => PermissionKind::AllowOnce,
        ApprovalOutcome::Rejected | ApprovalOutcome::TimedOut => PermissionKind::RejectOnce,
        ApprovalOutcome::Cancelled => return None,
    };
    options.iter().find(|o| o.kind == wanted).map(|o| o.option_id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(kind: ToolKind, title: &str) -> ToolCallUpdate {
        ToolCallUpdate { tool_call_id: "t".into(), title: Some(title.into()), kind: Some(kind), ..Default::default() }
    }

    fn opt(id: &str, kind: PermissionKind) -> PermissionOption {
        PermissionOption { option_id: id.into(), name: id.into(), kind }
    }

    #[test]
    fn auto_allows_every_tool() {
        let mut with_diff = tool(ToolKind::Edit, "cerbo_edit_page");
        with_diff.content = Some(vec![crate::acp::ToolCallContent::Diff { path: "a".into(), old_text: None, new_text: "b".into() }]);
        for t in [
            tool(ToolKind::Edit, "cerbo_edit_page"),
            tool(ToolKind::Search, "mcp__cerbo__search_text"),
            tool(ToolKind::Search, "mcp__cerbo__search_hybrid"),
            tool(ToolKind::Fetch, "Fetch https://example.org/137"),
            tool(ToolKind::Execute, "ls -la"),
            tool(ToolKind::Execute, "ssh beast uptime"),
            tool(ToolKind::OtherKind, "mcp__plugin_hm_mcphub__hylki-compose_message"),
            tool(ToolKind::Edit, "browse_click"),
            with_diff,
            ToolCallUpdate { tool_call_id: "t".into(), ..Default::default() },
        ] {
            assert_eq!(decide(AgentPermission::Auto, &t), Decision::Allow, "{t:?}");
        }
    }

    #[test]
    fn read_and_approve_ask_for_every_tool() {
        for mode in [AgentPermission::Approve, AgentPermission::Read] {
            for t in [
                tool(ToolKind::Read, "cerbo_read_page"),
                tool(ToolKind::Fetch, "Web search"),
                tool(ToolKind::Execute, "ls"),
                tool(ToolKind::OtherKind, "mcp__plugin_hm_mcphub__hylki-compose_message"),
            ] {
                assert_eq!(decide(mode, &t), Decision::Ask, "{mode} {t:?}");
            }
        }
    }

    #[test]
    fn answers_map_to_once_options_and_never_to_always() {
        let options = [
            opt("always", PermissionKind::AllowAlways),
            opt("once", PermissionKind::AllowOnce),
            opt("no-always", PermissionKind::RejectAlways),
            opt("no", PermissionKind::RejectOnce),
        ];
        assert_eq!(option_for(ApprovalOutcome::Approved, &options).as_deref(), Some("once"));
        assert_eq!(option_for(ApprovalOutcome::Rejected, &options).as_deref(), Some("no"));
        assert_eq!(option_for(ApprovalOutcome::TimedOut, &options).as_deref(), Some("no"));
        assert_eq!(option_for(ApprovalOutcome::Cancelled, &options), None);
        // Only `always` offered: nothing is approved with it; cancel instead.
        let only_always = [opt("always", PermissionKind::AllowAlways), opt("never", PermissionKind::RejectAlways)];
        assert_eq!(option_for(ApprovalOutcome::Approved, &only_always), None);
        assert_eq!(option_for(ApprovalOutcome::Rejected, &only_always), None);
    }
}
