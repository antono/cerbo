# Design: model and effort for every agent, quick OpenRouter set-up for Agilo

## Context

Measured on 2026-12-18 with the installed agents, `session/new` answers:

- `claude-agent-acp`: `configOptions` `model` (category `model`, 14 values,
  `default` current), `effort` (category `thought_level`: default, low,
  medium, high, xhigh, max), plus `fast`, `ultracode`, `mode`.
- `opencode acp`: `configOptions` `model` only (about a hundred values).

Both use the ACP session config options (`type: "select"`, `currentValue`,
`options: [{value, name, description?}]`), changed with
`session/set_config_option {sessionId, configId, value}`, which answers with
the whole `configOptions`. Changes the agent makes itself come as the
`config_option_update` session update.

OpenRouter (docs read 2026-12-18): base URL `https://openrouter.ai/api/v1`;
`GET /api/v1/models` is public, a model may carry
`reasoning.supported_efforts`; effort goes as `reasoning: {effort}`. The
person chose API keys everywhere, no OAuth sign-in.

## Decisions

### D1 One shape for a choice

`core::rpc::AgentChoice { id, kind: model|effort, current, values:
[{value, name, description?}] }`, built from a config option of category
`model` (kind `model`) or `thought_level` (kind `effort`). Other categories
are dropped: the mode is the daemon's (`pin_mode`), the rest is agent
specific.

### D2 How the app learns and changes them

- `SessionEventBody::Options { choices }` is emitted after the start
  (defaults applied), after each `SessionOptionSet`, and on
  `config_option_update`. `SessionInfo.choices` carries the latest set for a
  live session, so a panel that opens later sees them too.
- `Call::SessionOptionSet { session, option, value }` → the new choices.
- `Call::AgentOptions { agent }` → `{ choices, defaults, remembered }` for
  the settings; `Call::AgentDefaultsSet { agent, model?, effort? }`.

### D3 Where things are kept

- Defaults: `agent-defaults.toml` in Cerbo's config directory, one table per
  agent (`[claude] model = "sonnet"`), TOML like Cerbo's other files.
- Remembered choices: `agent-choices.toml` in the same directory, written
  when a session reports its choices. Small, rewritten atomically.
- Applying defaults at start: after `pin_mode`, model first (the effort list
  may depend on it), then effort, each only when offered.

### D4 Agilo

- `openai::Client::models()` does `GET <base>/models` (10 s timeout) and
  reads `data[].id`, `name`, `reasoning.supported_efforts`. On failure the
  list is the configured model alone.
- Agilo's `session/new` answers `configOptions` `model` and `effort`;
  `session/set_config_option` changes them per session and answers the new
  options (the effort list follows the model).
- The effort goes as `reasoning: {effort}` when the base URL's host is
  `openrouter.ai`, else as `reasoning_effort`.
- `AgentOptions` for Agilo calls the same `models()` from the daemon.

### D5 Quick OpenRouter set-up

`core::agilo::OPENROUTER_BASE_URL`. The form's provider switch (OpenRouter /
Other API) only decides which fields show; OpenRouter saves the fixed base
URL and `openrouter/auto` unless Agilo was on OpenRouter with another model.
The model is then chosen like any agent's (D6). A link points to
`https://openrouter.ai/keys`.

### D6 UI

- `ModelChoice.svelte`: a combobox (shadcn-svelte `popover` + `command`)
  with a filter, used for the model; effort, a short list, uses
  `OptionSelect`.
- On a phone the panel is a sheet that Esc closes: an open popover or
  dropdown now takes Esc first, so Esc closes the model list and not the
  whole sheet (found by the phone e2e).
- The session header shows both when the session reports them; the
  settings get an "Model and effort" section for the selected agent.
- Agilo's form: a provider switch, OpenRouter (key only) first, "Other API"
  with the manual fields.

## Risks

- The remembered list can grow stale; it is refreshed by every session.

## Testing

- Rust: choice parsing, defaults applied at start (fake ACP agent with
  config options), `SessionOptionSet`, Agilo `models()`/effort bodies,
  the OpenRouter defaults of the form.
- vitest: the store and the choice helpers.
- e2e desktop and phone: header choices with the fake agent; the settings
  defaults; the OpenRouter form.
