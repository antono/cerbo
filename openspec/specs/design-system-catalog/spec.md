# design-system-catalog Specification

## Purpose

Shows every widget of the design system in one place, in both themes and all
its states, so a look can be inspected visually before a change ships.

## Requirements

### Requirement: Every design system widget is cataloged

The catalog SHALL have an entry for every component of the design system's UI
kit, for the app's own dropdown wrapper, and for the shared dialog widgets
(the dialog frame, its header, body and footer, the field label, the primary
and secondary buttons and the text input). A component added to the kit SHALL
get an entry in the same change that adds it.

#### Scenario: A new component

- **WHEN** a component is added to the UI kit
- **THEN** the catalog lists it next to the others, and a missing entry is visible at a glance

#### Scenario: The shared dialog widgets

- **WHEN** the catalog is opened
- **THEN** it shows the dialog frame with its header, body and footer, and the buttons and fields used inside dialogs

### Requirement: An entry shows every variant, size and state

Each entry SHALL show all variants and sizes of its widget, and the states
that apply to it: default, hover, focus, active, disabled and invalid. A state
that only appears through interaction SHALL be reachable in the entry without
leaving the catalog.

#### Scenario: Button entry

- **WHEN** the person opens the button entry
- **THEN** every variant is shown in every size, each disabled and enabled, and the focus ring is visible on one of them

#### Scenario: Input entry

- **WHEN** the person opens the input entry
- **THEN** it shows an empty input, one with a value, a disabled one, an invalid one and one with the focus ring

### Requirement: Both themes

The catalog SHALL render in the light and the dark theme and SHALL let the
viewer switch between them, so a widget can be judged in both.

#### Scenario: Switching theme

- **WHEN** the viewer switches to the dark theme
- **THEN** every entry is shown on the dark background with the dark tokens, without reloading

### Requirement: Runs on its own

The catalog SHALL run with the project's development command, in a browser,
without the desktop backend and without a vault.

#### Scenario: Starting the catalog

- **WHEN** the person runs the catalog's command in the development shell
- **THEN** it serves a page listing the entries, and no Tauri API or vault is needed

### Requirement: Not part of the app bundle

The catalog and its dependencies SHALL NOT be part of the desktop app's build
output or its runtime.

#### Scenario: App build

- **WHEN** the desktop app is built
- **THEN** no catalog page or Storybook code is included in the bundle
