# Proposal: model and effort for every agent, quick OpenRouter set-up for Agilo

## Why

The agent panel gives no say in which model an agent uses, nor how hard it
thinks: Claude starts on its default model and effort, opencode on whatever
its own config names, Agilo on the one model typed into its form. Agents
already offer these choices over ACP (`configOptions` of `session/new`, with
the categories `model` and `thought_level`), the panel just never shows them.

Setting Agilo up asks for a base URL, a model name and an API key. For
OpenRouter, the most likely provider for a person without their own
gateway, only the key is the person's: the base URL is fixed, a model can
start as `openrouter/auto`, and the model list is public. The person chose
API keys everywhere, no browser sign-in.

## What Changes

- **Model and effort per session.** The daemon reads an agent's
  `configOptions` of category `model` and `thought_level` (shown as
  "Effort"), reports them with the session, and lets the app change them
  (`session/set_config_option`). The panel shows both in the header of an
  open session; a change applies to that session and is kept as the agent's
  default for new ones.
- **Defaults per agent.** The panel settings choose a default model and
  effort for each agent, stored by the daemon in `agent-defaults.toml` in
  Cerbo's config directory. A new or resumed session is set to them when the
  agent offers those values; a value it does not offer is left alone.
- **Remembered choices.** An agent tells its choices only within a session,
  so the daemon remembers the last ones each agent offered and the settings
  list them. Before an agent's first session the settings offer only "the
  agent's default". Agilo's model list comes straight from its API.
- **Agilo offers model and effort** like the other agents: the models of the
  API's `GET /models` (the configured model when the API lists none) and
  effort levels, sent as `reasoning: {effort}` to OpenRouter and as
  `reasoning_effort` to other APIs; "Default" sends neither.
- **Quick OpenRouter set-up.** Agilo's form offers "OpenRouter" (only the
  key is asked; base URL and model `openrouter/auto` are filled in) and
  "Other API" (the manual fields). Desktop and Android alike.

## Capabilities

### New Capabilities

- `agent-model-choice`: model and effort of agent sessions, defaults per
  agent, remembered choices.
- `agilo-openrouter`: quick OpenRouter set-up for Agilo, Agilo's model list
  and effort.

### Modified Capabilities

None (Agilo's own spec is still in change `add-agilo-agent`).

## Impact

- `core/src/rpc`: `SessionOptionSet`, `AgentOptions`, `AgentDefaultsSet`
  calls; a `SessionEventBody::Options` event.
- `cerboid`: `AcpClient::set_config_option`, defaults applied at session
  start, `agent-defaults.toml`, remembered options; Agilo's `GET /models`,
  `session/set_config_option` and effort.
- `core/src/agilo`: the OpenRouter base URL.
- `src-tauri`: commands for the new calls.
- UI: a searchable model picker (shadcn-svelte combobox: `popover` +
  `command`), the header controls, the settings section, the Agilo form.
- e2e: desktop and phone specs with the fake ACP agent and a fake
  OpenAI-compatible API.
