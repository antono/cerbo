# agent-model-choice Specification

## Purpose

TBD - created by archiving change add-agent-model-choice. Update Purpose after archive.

## Requirements

### Requirement: Sessions report their model and effort

When an agent offers config options of category `model` or `thought_level`
in `session/new`, `session/load`, a `set_config_option` answer or a
`config_option_update`, the daemon SHALL report the current value and the
offered values of each to the app as a session event. `thought_level` SHALL
be shown as "Effort". Other categories SHALL NOT be shown.

#### Scenario: Claude offers model and effort

- **WHEN** a Claude session starts and the agent offers a `model` and a `thought_level` option
- **THEN** the session header shows the current model and effort with their choices

#### Scenario: An agent offers no effort

- **WHEN** an agent offers a `model` option and no `thought_level` option
- **THEN** the header shows the model choice and no effort choice

### Requirement: Change model or effort of a session

The person SHALL be able to change the model or effort of an open session
from its header. The daemon SHALL send `session/set_config_option` and
report the options the agent answers with. The change SHALL apply to that
session, and SHALL also be kept as the agent's default for its new sessions
(change `remember-agent-model`). A refusal SHALL be shown as an error and
leave the shown value as the agent reports it.

#### Scenario: Switch the model mid-session

- **WHEN** the person picks another model in the header of an idle session
- **THEN** the agent is told, the header shows the new model, and the next turn uses it

### Requirement: Default model and effort per agent

The panel settings SHALL let the person choose a default model and effort
for each agent, or "the agent's default". The daemon SHALL store them in
`agent-defaults.toml` in Cerbo's config directory. When a session starts or
resumes, the daemon SHALL set the model first and then the effort to the
stored defaults, each only when the agent offers that value; a value not
offered SHALL be skipped without failing the start.

#### Scenario: A default model is applied

- **WHEN** Claude's default model is "sonnet" and a new Claude session starts
- **THEN** the session runs on "sonnet" and its header shows it

#### Scenario: A default the agent no longer offers

- **WHEN** the stored default model is not among the models the agent offers
- **THEN** the session starts on the agent's own model, and the start does not fail

### Requirement: Remembered choices for the settings

The daemon SHALL remember, per agent, the last model and effort choices the
agent offered, and the settings SHALL list them. Before an agent has had a
session, the settings SHALL offer only "the agent's default". For Agilo the
daemon SHALL ask Agilo's API for the model list instead.

#### Scenario: Settings before any session

- **WHEN** the person opens the settings of an agent that never ran a session
- **THEN** the model and effort choices show only "the agent's default", with a note that the full list appears after a first session

### Requirement: A searchable model list

The model choice SHALL be a list the person can filter by typing, because
agents offer up to hundreds of models. It SHALL be reachable on a
phone-sized window.

#### Scenario: Filter on a phone

- **WHEN** the person opens the model choice on a phone and types "137"
- **THEN** only models whose name or id contain "137" are listed, and each is on screen to tap

### Requirement: Flexible model search

The model choice SHALL filter its options by every word of the query in any
order and any case, matching words, word prefixes, substrings, joined words
and fuzzy subsequences across the option's name, id and hint, and order the
results with the closest matches first.

#### Scenario: Service and model in any order
- **WHEN** the list has `OpenCode Go / DeepSeek V4.1 Flash` with id
  `opencode-go/deepseek-v4.1-flash` and the person types `go deepseek` or
  `deeps go`
- **THEN** that model is listed, before any looser match from another service

#### Scenario: Other services
- **WHEN** the person types `router deep` or `go claude`
- **THEN** the OpenRouter DeepSeek or OpenCode Go Claude models are listed

#### Scenario: Typo and joined words
- **WHEN** the person types `deepsek go` or `gpt5`
- **THEN** the fuzzy match finds OpenCode Go DeepSeek, or `gpt5` finds `gpt-5`

#### Scenario: Filter on a phone
- **WHEN** the person types `go deeps` in the model picker on a phone
- **THEN** the matching DeepSeek model is on screen to tap
