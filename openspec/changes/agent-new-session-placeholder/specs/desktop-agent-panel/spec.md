# Spec Delta

## ADDED Requirements

### Requirement: New session shows immediately

When the person starts a new session (the header's New session button or by
picking another agent), the Agent tab SHALL immediately leave the previous
conversation and show an empty new chat with a spinner and a label saying that
the chosen agent is initializing. This SHALL appear before the daemon answers
the create request and SHALL remain while the session is in the `starting`
state. Sending SHALL be disabled until the session exists; after it exists and
is starting, messages SHALL queue as before. If creating the session fails, the
previous conversation SHALL return and the error SHALL be shown.

#### Scenario: Click New session while creation is slow
- **WHEN** the person clicks New session and the daemon takes several seconds to answer
- **THEN** the old feed disappears at once and the panel shows a spinner with "Initializing OpenCode…"

#### Scenario: Agent still starting
- **WHEN** the create request has answered but the agent has not become ready
- **THEN** the spinner and initializing label remain until the session is idle

#### Scenario: Creation fails
- **WHEN** the create request is refused
- **THEN** the previous conversation is shown again and the error appears
