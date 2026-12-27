# desktop-agent-panel Delta

## MODIFIED Requirements

### Requirement: Header controls

The tab header SHALL show the name of the chosen agent, the connection state, a New session action, a Sessions list and an Agent settings button. Agent settings SHALL hold the agent picker (OpenCode, Claude Agent, and Cerbo's built-in agent Agilo) together with the other settings of the agent, the permission control among them. Picking another agent SHALL start a new session with it, unless that agent is not set up or signed in, in which case the tab SHALL show how to do that.

#### Scenario: Switch agent
- **WHEN** the user opens Agent settings and picks Claude Agent
- **THEN** a new session SHALL start with Claude Agent

