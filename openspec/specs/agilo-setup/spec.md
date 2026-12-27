# agilo-setup Specification

## Purpose

TBD - created by archiving change improve-agilo-setup. Update Purpose after archive.

## Requirements

### Requirement: Choosing an agent that is not set up

Picking an agent that is not signed in SHALL start no session. The panel
SHALL show that agent's set-up (Agilo's form, or the sign-in hint of another
agent), and no sign-in error SHALL stay on screen once the agent is signed in.

#### Scenario: Picking Agilo before it is set up

- **WHEN** the person picks Agilo in the panel settings and Agilo has no settings
- **THEN** the panel shows Agilo's set-up form and no "not signed in" error

#### Scenario: Setting Agilo up

- **WHEN** the person saves a working key in the form
- **THEN** the panel shows the chat at once, without an error and without a restart

### Requirement: The provider choice is clear

The form SHALL offer OpenRouter and Other API as a radio group; the chosen
one SHALL be drawn filled with a check mark, the other outlined.

#### Scenario: Switching to another API

- **WHEN** the person taps Other API
- **THEN** Other API is drawn chosen, OpenRouter is not, and the base URL and model fields show

### Requirement: A stored key is shown masked

When a key is stored for the chosen provider, the form SHALL show it masked
(its known prefix, an ellipsis and its last four characters; only dots for a
key under 12 characters) with a trash button instead of the key field. The
trash SHALL ask once; confirming removes the key. Removing the key of an
OpenRouter set-up SHALL remove Agilo's settings, so the form asks for a key
again. The app SHALL never receive the whole key.

#### Scenario: A saved key

- **WHEN** the form opens with an OpenRouter key stored
- **THEN** it shows `sk-or-v1-…` and the last four characters with a trash button, and no key field

#### Scenario: Removing the key

- **WHEN** the person taps the trash and confirms
- **THEN** the key is removed and the key field shows again

### Requirement: A new key is checked without spending tokens

Before a new key is saved, the app SHALL check it with a request that runs no
model: `GET <base>/key` for OpenRouter, `GET <base>/models` for other APIs. A
key the API refuses (401 or 403) SHALL not be saved and the form SHALL say the
key was refused. An API that cannot be reached SHALL not be saved either, with
the reason. Any other answer SHALL count as accepted (an API without
`/models`).

#### Scenario: A wrong key

- **WHEN** the person enters a key the API refuses
- **THEN** the form says the key was refused, nothing is saved and Agilo stays not set up

### Requirement: An OpenRouter key is set up on paste

With OpenRouter chosen, a pasted key, or a typed one once typing stops, SHALL
be checked and saved without pressing Save, showing "Checking the key…" while
it runs.

#### Scenario: Pasting a key

- **WHEN** the person pastes a working OpenRouter key
- **THEN** the form shows it checked and masked, and the panel shows the chat
