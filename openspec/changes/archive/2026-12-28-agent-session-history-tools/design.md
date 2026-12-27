## Context

The daemon stores each session's feed under
`$XDG_DATA_HOME/cerbo/sessions/<vault-id>/<session>.jsonl`, with an index
entry per session. `Call::SessionList { vault }` lists sessions and
`Call::SessionEvents { session, after_seq, limit }` replays one feed. Agent
connections bound to a vault currently have every session call refused
(`server::agent_refusal`, `Call::is_session_call`), because session calls
include sending, ending and deleting and because `SessionList` without a vault
would list every vault.

## Decisions

### D1: Reuse the daemon calls, widen only the two reads

No new RPC call is needed. `agent_refusal` lets an agent connection make
`SessionList { vault: Some(v) }` only when `v` resolves to its bound vault, and
`SessionEvents` only when `sessions.vault_of(session)` is the bound vault.
`SessionList { vault: None }` stays refused for agents, as do every other
session operation (`SessionCreate`, `SessionSend`, `SessionCancel`,
`SessionEnd`, `SessionDelete`, `SessionOptionSet`, `SessionList` with another
vault, and `SessionEvents` for an unknown or foreign session). The daemon's
check is the boundary; the MCP server only forwards.

### D2: Two read-only MCP tools named `<object>_<verb>`

`session_list` takes no arguments and returns the `SessionInfo` array for the
current vault, newest first. `session_read` takes `session` (the id from the
list), optional `after_seq` (the last `seq` already read) and optional `limit`
(default 100, at most 1000), and returns the `SessionEvent` array of that
session's stored feed: `{seq, at, body}` with user messages, agent text and
thoughts, tool calls and updates, approvals, page changes, state and usage.
Both are read tools listed at every permission level; neither changes
anything.

### D3: Same format as the session store and the daemon API

The tools return the daemon's own JSON so an agent can rely on the same
fields as `cerbo agent run --json` and `cerbo agent list --json`. Paging uses
the event `seq`; when an answer is empty there are no more events. The stored
feed is already the vault's session history, and the vault boundary keeps
other vaults out.

### D4: Guides and man page

The `usage` guide gets a paragraph about reading other sessions of the vault,
so `guide` teaches the tools; the skill file is regenerated from the same
source and the man page's MCP tools list names them.

## Risks / Trade-offs

- A large feed can be expensive to read: default and maximum limits plus
  `after_seq` paging bound one call; the guide says to page.
- Session histories hold everything said in this vault, including drafts and
  page diffs; access is limited to agents already trusted with the vault.
