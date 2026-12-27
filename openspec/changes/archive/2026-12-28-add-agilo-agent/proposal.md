# Proposal: Agilo, the built-in agent

## Why

The agent panel runs only agent CLIs that the person installs and signs in to
themselves: OpenCode and Claude Code. Without one of them the panel is empty,
and someone who only has an API key (OpenAI, OpenRouter, a company gateway, a
local Ollama or llama.cpp server) cannot use an agent in Cerbo at all.

## What Changes

- New agent **Agilo**, shipped with Cerbo as the binary `cerbo-agilo` next to
  `cerboid`. It speaks ACP over stdio like the other agents, so sessions,
  sandbox, approvals, chat context and the panel work for it unchanged.
- Agilo talks to any OpenAI-compatible Chat Completions API
  (`POST <base_url>/chat/completions`) with an API key, and uses function
  calling for tools.
- Agilo's only tools are the MCP servers the daemon gives each session (the
  vault's `cerbo` server and the user's shared ones): it lists their tools,
  offers them to the model and runs the calls the model makes. It has no file
  or shell tools of its own; every vault change goes through `cerbo` and so
  through the vault's agent permission.
- Agilo reads the vault's `AGENTS.md` into its system prompt.
- Settings live in `agilo.toml` in Cerbo's config directory (mode 0600):
  `base_url`, `model`, `api_key` (optional, for local servers). This file is
  Agilo's "login": without it Agilo shows as not set up.
- The agent registry knows a third agent, `agilo`: found beside the daemon's
  own executable, else on `PATH`, else at `[agent] agilo` of `agents.toml`.
- Desktop: Agilo appears in the agent picker. When it is not set up, the
  panel shows a form (base URL, model, API key) instead of a sign-in hint;
  the same form is reachable from the panel settings to change them.
- CLI: `cerbo agent ... --agent agilo` accepts the new agent.

## Capabilities

### New Capabilities

- `agilo-agent`: the built-in agent, its settings, its tools and how it appears
  in the agent panel.

### Modified Capabilities

None (the agent session and agent panel specs are still in their open
changes; Agilo adds a third agent kind beside them without changing their
requirements).

## Impact

- `cerboid`: new binary `cerbo-agilo` (`src/bin/agilo.rs`, `src/agilo/`), the
  registry, sandbox and session code learn the third kind.
- `core`: `AgentKind::Agilo`, `agilo` settings module, `[agent] agilo`.
- `src-tauri`: commands to read and write Agilo's settings.
- Frontend: agent types, labels, picker, the set-up form.
- CLI: `--agent agilo`, man page.
- Nix: the `cerboid` package keeps `cerbo-agilo`.
- No new crate dependencies: HTTP through `ureq` (already used by core).
