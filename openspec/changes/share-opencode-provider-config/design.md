# Design

## Context

See `proposal.md`. The daemon writes an agent home per session and starts the
agent in bubblewrap with only the home, vault, system paths and selected
shares mounted. `opencode_auth::prepare_login` already brings OpenCode 2
database credentials into that home via `opencode auth export` / `auth import`.
OpenCode 2.5.1 also reads provider credentials from
`$XDG_CONFIG_HOME/opencode/opencode.json`; the flake's config uses:

```json
"providers": {
  "opencode-go": { "settings": { "apiKey": "{file:/home/antono/.config/opencode/opencode-go-api-key}" } },
  "opencode": { "settings": { "apiKey": "{file:...}" } }
}
```

The file path points into a secret symlink under the host home, which the
sandbox does not mount. The agent home has an empty `.config/opencode`, so
OpenCode ignored the providers and fell back to the old expired `opencode`
credential in its private `opencode.db`.

## Goals / Non-Goals

**Goals:**

- The agent sees the same provider definitions and credentials as the user's
  OpenCode CLI, without mounting the user's home.
- Provider configuration alone is enough for `agent_list` and session start to
  treat OpenCode as signed in.
- Secrets are written owner-only into the per-agent home and never into the
  session feed or environment.

**Non-Goals:**

- Sharing plugins, commands, skills, agents or the unrestricted host `mcp`
  table (MCP switches still filter the table separately).
- Copying or binding the host `opencode.db`.
- Resolving references outside provider sections, or environment expansion
  (OpenCode's config parser does not expand env vars).

## Decisions

### D1: Copy only `provider` / `providers` into the agent home's config

`opencode_auth::host_provider_config_raw(host)` reads
`$XDG_CONFIG_HOME/opencode/opencode.json` (falling back to
`~/.config/opencode/opencode.json`), parses it as JSON and keeps only the
top-level `provider` and `providers` values. `host_provider_config(host)`
recursively replaces `{file:PATH}` occurrences in strings by the referenced
file's trimmed content; an unreadable file leaves the token untouched.
`write_provider_config(agent_home, config)` writes the object to
`<home>/.config/opencode/opencode.json` with mode 0600 and creates the
directory 0700. If there are no non-empty provider sections it removes the
file, so switching providers or removing keys does not leave stale secrets
behind.

This file is in the agent home, which is already bound writable at
`/home/agent` in the sandbox (and used as HOME without the sandbox), so it
works in both modes and the host home is never mounted. Inline secrets were
chosen over rewriting paths or copying key files next to config because it
keeps the config self-contained and avoids needing new bind mounts; the file
is already as private as the imported `opencode.db` (0600/0700).

### D2: Provider config is a login source

`has_provider_config(host)` is true when either section is a non-empty JSON
object. `AgentEntry::logged_in` returns true for OpenCode when `auth.json`
exists, `opencode.db` is non-empty, or `provider_config` is true. Detection
sets `provider_config` only for OpenCode.

`prepare_login` writes the provider config first and then chooses the login
file:
1. non-empty exported database credentials: import them and return `None`;
2. legacy `auth.json`: return it for bind/link;
3. otherwise, if provider configuration exists, return `None` (the agent reads
   the written config);
4. otherwise fail with the standard "not signed in" message.

This preserves all existing OpenCode 2 database and OpenCode 1 auth.json flows
while making a provider-only install usable.

### D3: A configured provider key beats an old credential in the agent store

OpenCode 2 prefers a credential row in its database over a provider's
`settings.apiKey` in `opencode.json`. An agent home may still hold an old row
for the same integration (the expired `opencode` key of an earlier login).
After writing the provider config and importing any host credentials, the
daemon lists the agent home's credentials with `opencode auth export
--standalone` (when its `opencode.db` exists) and removes, with `opencode auth
logout <integration> <credential> --standalone`, every credential whose
integration has an explicit non-empty API key in the configured provider
sections. Providers configured without a key (local Ollama) keep their stored
credentials. Failures removing a stale credential are reported as the session
start error rather than silently leaving a broken login.

### D4: Leave the rest of the user's OpenCode config out

Only `provider` and `providers` are read. `mcp`, `plugin`, `command`, `agents`,
`skills` and other keys stay behind. The existing `HostShares::opencode_mcp`
extraction and `agent-mcp-switches` filtering remain the only path for MCP
servers, and `OPENCODE_DISABLE_PROJECT_CONFIG=1` still keeps vault
configuration out.

## Risks / Trade-offs

- [Secret copied into the agent home] → File is 0600 in the daemon-owned 0700
  agent home inside the sandbox; same boundary as the imported credential DB,
  and host file tools already refuse the agent home/opencode data directories.
- [A `{file:...}` missing on the host] → The placeholder stays visible to
  OpenCode, whose error names that provider when used; other providers still
  work.
- [User has provider config with no key] → It still counts as a login source
  (for example local Ollama), so the agent starts and lets OpenCode report any
  model error instead of falsely saying "not signed in".
