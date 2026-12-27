# Spec Delta

## MODIFIED Requirements

### Requirement: Header controls

The tab header SHALL show the name of the chosen agent, the connection state, a New session action, a Sessions list and an Agent settings button. Agent settings SHALL hold the agent picker (OpenCode, Claude Code, Cerbo's built-in agent Agilo, Codex and Antigravity) together with the other settings of the agent, the permission control among them. Picking another agent SHALL start a new session with it, unless that agent is not set up or signed in, in which case the tab SHALL show how to do that.

#### Scenario: Switch agent
- **WHEN** the user opens Agent settings and picks Claude Code
- **THEN** a new session SHALL start with Claude Code

#### Scenario: Pick Codex or Antigravity
- **WHEN** Codex or Antigravity is available and the user picks it
- **THEN** the chosen agent is remembered and a new session starts with it, or the sign-in hint is shown when it is not signed in

### Requirement: Empty and error states

With no agent available the tab SHALL explain how to install one and which commands Cerbo looks for, including `codex-acp` and `agy`. With the chosen agent not signed in the tab SHALL say how to sign in; for Agilo it SHALL show the form for its settings instead. With the daemon unreachable it SHALL show the daemon-unavailable message with Retry.

#### Scenario: No agent installed
- **WHEN** no agent is found
- **THEN** the tab SHALL explain what to install and offer a recheck action

#### Scenario: Agilo not set up
- **WHEN** Agilo is chosen and has no settings yet
- **THEN** the tab SHALL show the form for its base URL, model and API key
