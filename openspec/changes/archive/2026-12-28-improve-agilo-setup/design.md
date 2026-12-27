# Design: A clearer Agilo set-up

## Context

Agilo's settings are `agilo.toml` in the config directory (`core::agilo`);
the app reads a view without the key (`agilo_settings_get`) and saves through
`agilo_settings_set`. The daemon counts Agilo as signed in when the file
exists. The panel store starts a session in `chooseAgent`.

## Goals / Non-Goals

Goals: the state of the set-up is always visible; a wrong key is caught
before it is saved; no tokens are spent on the check.

Non-goals: credits and limits, several keys, re-checking a key later.

## Decisions

### D1 Masked key from the core

`AgiloSettingsView` gains `key_hint: Option<String>`, made in `core::agilo`:
the first known prefix of `sk-or-v1-`, `sk-proj-`, `sk-ant-`, `sk-` (else the
first 3 characters), `…` and the last 4 characters; `••••` for a key under 12
characters. The whole key still never leaves the core, as before.

### D2 Checking a key without tokens

`core::agilo::check_key(base_url, key)` makes one GET with
`Authorization: Bearer <key>` and a 10 s timeout:

```
OpenRouter base ──▶ GET <base>/key     (key info: label, limit, usage)
other base      ──▶ GET <base>/models  (model list, no model runs)

401 / 403      ──▶ "The API refused this key"     (not saved)
no answer      ──▶ "Could not reach <host>: …"     (not saved)
anything else  ──▶ accepted                        (saved)
```

Neither request runs a model, so neither spends tokens. `GET /api/v1/key` is
OpenRouter's documented way to read the key that authenticates the request.
`GET /models` is part of the OpenAI-compatible API Agilo already uses for
its model choice. A 404 counts as accepted because some gateways have no
`/models`.

`agilo_settings_set` checks only a new key, and becomes an async command that
runs the check and the write with `spawn_blocking`, so the window never waits
on the network.

### D3 No key, no OpenRouter set-up

An OpenRouter set-up cannot work without a key, so removing the key of an
OpenRouter base removes `agilo.toml`: Agilo is not signed in again and the
form shows. An Other API set-up keeps its settings without a key (a local
server).

### D4 Instant OpenRouter set-up

The key field with OpenRouter chosen saves on paste, or 800 ms after typing
stops once the text is 20 or more characters (OpenRouter keys are about 73).
The pure function `autoSaveKey(provider, key)` decides; Save stays for Enter
and for Other API.

### D5 Picking an agent starts no session while it is signed out

`chooseAgent` saves the choice, and starts a session only when the agent list
says the agent is available and signed in. A sign-in error of the store is
cleared when `refreshAgents` finds the chosen agent signed in, so a message
left from an earlier attempt does not outlive the set-up.

### D6 Provider radio group

The two provider buttons become `role="radio"` with `aria-checked` in a
`role="radiogroup"`; the chosen one is filled with the accent colour and
shows a check icon, the other is outlined.

## Risks / Trade-offs

- A gateway that answers 401 on `/models` but accepts chat calls would be
  refused. Mitigation: only Other API keys hit `/models`; the error names the
  request, so the person knows what was checked.
- Auto-save on paste could save a half-pasted key. Mitigation: the check
  runs first, so a broken key is refused, not saved.

## Sources

- [OpenRouter: Get current API key](https://openrouter.ai/docs/api/api-reference/api-keys/get-current-key)
- [OpenRouter: Limits (checking a key with GET /api/v1/key)](https://openrouter.ai/docs/api/reference/limits)
