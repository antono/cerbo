# agilo-openrouter Specification

## Purpose

TBD - created by archiving change add-agent-model-choice. Update Purpose after archive.

## Requirements

### Requirement: Quick OpenRouter set-up

Agilo's set-up form SHALL offer the providers "OpenRouter" and "Other
API". With OpenRouter it SHALL ask only for the API key and save base URL
`https://openrouter.ai/api/v1` and model `openrouter/auto` (or the stored
model when Agilo was on OpenRouter already). "Other API" SHALL keep the
manual fields. Keys SHALL be pasted on desktop and Android alike.

#### Scenario: Set up with an OpenRouter key

- **WHEN** the person picks OpenRouter, pastes a key and saves
- **THEN** Agilo is set to OpenRouter with model `openrouter/auto`, and the panel is ready

#### Scenario: Another API

- **WHEN** the person picks "Other API"
- **THEN** the form shows the base URL, model and key fields as before

### Requirement: Agilo offers its models

Agilo SHALL offer a `model` config option in `session/new`: the models of
the API's `GET <base>/models`, with the configured model among them and as
the current value. When the list cannot be had, it SHALL offer the
configured model alone. Agilo SHALL answer `session/set_config_option` for
the model of a session.

#### Scenario: OpenRouter models

- **WHEN** an Agilo session starts on OpenRouter
- **THEN** its model choice lists OpenRouter's models, with `openrouter/auto` current

### Requirement: Agilo offers effort

Agilo SHALL offer a `thought_level` option "Effort" with "Default" and the
effort levels of the current model (OpenRouter's `reasoning.supported_efforts`
when the API gives them, else low, medium and high). "Default" SHALL send no
effort; another level SHALL be sent as `reasoning: {"effort": <level>}` to
OpenRouter and as `reasoning_effort` to other APIs.

#### Scenario: High effort on OpenRouter

- **WHEN** the person sets Agilo's effort to "high" on OpenRouter and sends a message
- **THEN** the request carries `"reasoning": {"effort": "high"}`
