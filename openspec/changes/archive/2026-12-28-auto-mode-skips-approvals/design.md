# Design

## Decisions

**D1. `auto` allows every agent tool permission request.**
`permission::decide` returns `Allow` for any request under `auto` and `Ask`
otherwise. The tool classification (`is_vault_tool`, `is_cerbo_tool_name`)
is no longer needed for the decision and is removed with its tests.
The answer sent back is still `allow_once`, never an `always` option, so a
switch back to `approve` takes effect on the next request.

**D2. `ontology_import` follows the mode.** `Call::always_asks` and its use in
`server.rs` go: under `auto` the import applies at once like any write, under
`approve` it waits for a person, under `read` it is refused.

**D3. What stays.** Refusals are not approvals and stay: text-only sessions,
never-reachable paths, the vault-config lock, the denied built-in file tools,
the per-agent cap on pending cards (only reached under `approve` now). Host
access is a separate per-vault list the user keeps; its "ask for an unlisted
path" is a scope choice, not the mode, and is unchanged.

## Risks

- [The agent can reach other machines and the user's accounts unattended] →
  accepted by the user; the switch to `auto` keeps its confirmation, with a
  warning that names commands and the user's tools.
