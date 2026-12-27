# agilo-agent Specification

## Purpose

TBD - created by archiving change add-agilo-agent. Update Purpose after archive.

## Requirements

### Requirement: Agilo is a built-in agent

Cerbo SHALL ship an agent named Agilo as the binary `cerbo-agilo`, installed
beside `cerboid`. The agent registry SHALL list it as the agent `agilo`, found
at `[agent] agilo` of `agents.toml` when set (an absolute path), else beside
the daemon's own executable, else on `PATH`. Agilo SHALL speak ACP v1 over
stdio and run in the same sandbox and session machinery as the other agents.

#### Scenario: Agilo is found beside the daemon

- **WHEN** `cerbo-agilo` is in the same directory as the running `cerboid`
- **THEN** `agent_list` reports `agilo` as available, with its path and version

#### Scenario: Agilo is missing

- **WHEN** `cerbo-agilo` is neither configured, beside the daemon nor on `PATH`
- **THEN** `agent_list` reports `agilo` as not available, with a reason

### Requirement: Agilo settings

Agilo's settings SHALL be stored in `agilo.toml` in Cerbo's config directory,
with `base_url`, `model` and an optional `api_key`, written with mode 0600.
The file SHALL count as Agilo's login: without it `agent_list` reports
`logged_in: false` for `agilo`. A session SHALL see the file read-only in its
agent home and never the rest of the config directory. The desktop app SHALL
never send the stored API key back to the web view; it SHALL only say whether
a key is set.

#### Scenario: Not set up

- **WHEN** `agilo.toml` does not exist
- **THEN** `agent_list` reports `agilo` with `logged_in: false`

#### Scenario: Settings saved without changing the key

- **WHEN** the person saves a new model and leaves the key field empty while a key is stored
- **THEN** `agilo.toml` has the new model and still the old key

### Requirement: Agilo talks to an OpenAI-compatible API

For each prompt Agilo SHALL send the session's conversation to
`<base_url>/chat/completions` with the configured model, its system prompt and
its tools, with `Authorization: Bearer <api_key>` when a key is set, and SHALL
stream the model's text to the client as `agent_message_chunk` updates.

#### Scenario: A plain answer

- **WHEN** the person sends "Hello" and the API answers with text
- **THEN** the panel shows the text as Agilo's message and the turn ends

### Requirement: Agilo runs the model's tool calls

When an answer has tool calls, Agilo SHALL run each, add the results to the
conversation and ask the API again, up to 25 rounds per prompt.

#### Scenario: Too many rounds

- **WHEN** the model still calls tools after 25 rounds
- **THEN** the turn ends with a message saying the round limit was reached

### Requirement: API errors end the turn, not the agent

An HTTP or API error SHALL end the turn with the error shown as Agilo's text,
and the session SHALL stay usable.

#### Scenario: The API refuses the key

- **WHEN** the API answers 401
- **THEN** the panel shows Agilo's message naming the HTTP status and the API's error message, and the next prompt is sent normally

### Requirement: Agilo's tools are the session's MCP servers

Agilo SHALL start the stdio MCP servers given in `session/new`, list their
tools and offer each to the model as a function named
`<server>__<tool>`. Each call SHALL be reported as `tool_call` and
`tool_call_update` with its input and result. A call that waits for an
approval SHALL wait as long as the approval does. Agilo SHALL have no tools of
its own for files or commands.

#### Scenario: The model searches the vault

- **WHEN** the model calls `cerbo__search_text`
- **THEN** Agilo runs `search_text` on the session's `cerbo` server, the panel shows the tool call, and the result goes back to the model

### Requirement: Agilo knows the vault

Agilo's system prompt SHALL say that it is Agilo, the agent built into Cerbo,
working in a vault through the `cerbo` tools, and SHALL include the vault's
`AGENTS.md` when the session's directory has one.

#### Scenario: AGENTS.md is read

- **WHEN** the vault root has an `AGENTS.md`
- **THEN** its text is part of the system message of every request

### Requirement: Cancel stops an Agilo turn

On `session/cancel` Agilo SHALL stop waiting for the API or the tool, end the
turn with stop reason `cancelled` and keep the conversation up to the last
complete message.

#### Scenario: Cancel during a slow answer

- **WHEN** the person presses Stop while the API has not answered
- **THEN** the turn ends as cancelled at once

### Requirement: Agilo in the agent panel

The agent picker SHALL list Agilo beside OpenCode and Claude Code. When Agilo is
chosen and not set up, the panel SHALL show a form with base URL (pre-filled
with `https://api.openai.com/v1`), model and API key, and saving it SHALL make
Agilo ready without a restart. The panel settings SHALL offer the same form to
change them later. The form SHALL be usable on a phone-sized window.

#### Scenario: Setting up Agilo

- **WHEN** the person picks Agilo, fills in a model and a key and saves
- **THEN** the panel shows the chat and a new session runs Agilo

#### Scenario: Phone

- **WHEN** the window is phone-sized
- **THEN** every field and the Save button of the form can be reached

### Requirement: Agilo shows pictures to the model

Agilo SHALL declare that it takes images. A picture of a message SHALL be sent to the model as an image when the model list says the model reads images or does not say. When the model list says the model does not read images, Agilo SHALL give the model a text line with the picture's name and its `file://` link instead. When the model list does not say and the API refuses a request that holds pictures, Agilo SHALL ask once more with the pictures replaced by those text lines and SHALL keep doing so for that model in the session. A conversation summary SHALL NOT hold picture bytes.

#### Scenario: Vision model
- **WHEN** the session's model lists `image` among its input modalities and a message carries a picture
- **THEN** the request to the model SHALL hold the message's text and the picture as an image part

#### Scenario: Text-only model
- **WHEN** the session's model lists only `text` as input and a message carries `shot.png`
- **THEN** the request SHALL hold a line that names `shot.png` and its link, and no image part

#### Scenario: Unknown model refuses
- **WHEN** the model list gives no modalities, a message carries a picture and the API answers the request with HTTP 400
- **THEN** Agilo SHALL ask again with the picture as a text line, and the turn SHALL go on
