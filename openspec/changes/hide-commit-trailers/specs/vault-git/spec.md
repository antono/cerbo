## MODIFIED Requirements

### Requirement: Agent drafts the commit message
When the user presses Commit in the desktop app, the dialog SHALL show the subject at once. Next to it it SHALL show a body that an agent drafts, which the user can edit. The dialog SHALL NOT show the trailers: Cerbo builds and commits them as before, but they are data for tools and agents, not for the person committing. If no agent is available, or the draft does not arrive within 30 seconds, the dialog SHALL offer to commit without a body. A commit SHALL never wait on the agent without limit.

#### Scenario: Draft arrives
- **WHEN** the user presses Commit and an agent is configured
- **THEN** the dialog SHALL show the subject at once, and the body SHALL be filled in when the agent's draft arrives

#### Scenario: No agent
- **WHEN** the user presses Commit and no agent is available
- **THEN** the dialog SHALL show the subject, with an empty body the user can fill in or leave empty

#### Scenario: Trailers are hidden but committed
- **WHEN** the user commits an edited page from the dialog
- **THEN** the dialog SHALL show no `Cerbo-` or `Co-authored-by` line, and the commit's message SHALL carry the page's `Cerbo-Object` trailer
