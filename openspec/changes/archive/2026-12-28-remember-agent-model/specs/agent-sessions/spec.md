# Spec Delta

## ADDED Requirements

### Requirement: A chosen model or effort becomes the default

Changing the model or effort of a session SHALL also store the choice as that agent's default, merged with its other stored defaults, so every new session of the agent starts with the last chosen model and effort. The session SHALL be changed first, and a choice the agent did not offer SHALL NOT be stored as a default.

#### Scenario: Switch the model and keep it

- **WHEN** the person picks another model in the header of a session whose agent default effort is "high"
- **THEN** the session SHALL use the new model, and the agent's default model SHALL become it while its default effort stays "high"

#### Scenario: Switch the effort

- **WHEN** the person picks another effort in the header of a session
- **THEN** the session SHALL use it, and it SHALL be the agent's default effort for new sessions

#### Scenario: The session change fails

- **WHEN** the agent refuses the change of the session's model
- **THEN** the panel SHALL show the error and no default SHALL be stored
