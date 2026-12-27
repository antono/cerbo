# Proposal

## Why

Clicking New session in the Agent tab can take several seconds before the
daemon answers `session_create` (preparing the agent's sandbox and login), and
during that time the old conversation stays on screen as if nothing happened.
The person needs to see the new chat at once and know that the agent is
initializing.

## What Changes

- Clicking New session (or picking another agent) immediately clears the feed
  and shows the new chat with a spinner and an "Initializing <Agent>…" label.
- The state remains while the daemon is still creating the session and while
  the new session is in the `starting` state.
- Sending is disabled until the session exists; once the session is created and
  starting, messages wait in the queue as before.
- If creation fails, the previous conversation returns and the error is shown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-agent-panel`: a new session shows immediately with an initializing
  state instead of leaving the previous feed on screen.

## Non-goals

- Changing the daemon's session creation speed or protocol.
- Showing a separate operating-system window for the new chat.
