## ADDED Requirements

### Requirement: An app for Android

The repository SHALL build `cerbo-rune` as an APK for 64-bit ARM phones with Android 8 or later, with one script in the Android development shell. The app SHALL have an application id of its own, so that it can be installed beside the Tauri app.

#### Scenario: Build
- **WHEN** a developer runs the script in the Android development shell
- **THEN** it SHALL leave a signed APK and print its path

#### Scenario: First start
- **WHEN** the person starts the app for the first time
- **THEN** it SHALL offer to make a vault and to add one from git

### Requirement: The daemon inside the app

On Android the app SHALL run `cerboid` in its own process, and it SHALL be the daemon that the app links to. Agilo SHALL be the only agent.

#### Scenario: Start
- **WHEN** the app starts
- **THEN** it SHALL connect to the daemon without another program

#### Scenario: Sent to the background and opened again
- **WHEN** the person leaves the app and opens it again while its process lives
- **THEN** there SHALL be one daemon, and the app SHALL be connected to it

### Requirement: Storage of the app

On Android config, cache and vaults SHALL be in the private storage of the app. A new or cloned vault SHALL go there without a question about a folder.

#### Scenario: New vault
- **WHEN** the person makes a vault on the phone
- **THEN** the dialog SHALL ask for the name only, and the vault SHALL be made in Cerbo's vault storage

#### Scenario: Clone over https
- **WHEN** the person adds a vault from an https address
- **THEN** the certificates of the system SHALL be used, and a password SHALL be kept in Android's key store

### Requirement: Nothing that a phone does not have

On a phone the client SHALL NOT offer to quit, to add or import a folder, to open a vault in a file manager or to allow the agent files outside the vault.

#### Scenario: Commands
- **WHEN** the person looks for commands on the phone
- **THEN** "Add vault", "Import vault…", "Open vault in file manager" and "Quit" SHALL NOT be among them

### Requirement: Files of other apps

On a phone the person SHALL choose files with the picker of the system. A file of the vault SHALL be handed to another app through the share sheet.

#### Scenario: Attach a file
- **WHEN** the person attaches a file to a message or to a table row
- **THEN** the picker of the system SHALL open, and the chosen file SHALL be attached under its own name

#### Scenario: Open an attachment
- **WHEN** the person opens an attachment that Cerbo cannot show
- **THEN** the share sheet SHALL offer it to other apps

### Requirement: Saved in the background

On a phone the client SHALL save what was typed as soon as the app loses the focus.

#### Scenario: Killed in the background
- **WHEN** the person types, switches to another app, and Android ends Cerbo
- **THEN** the text SHALL be in the page at the next start

#### Scenario: Unfinished word
- **WHEN** the person leaves the app before the keyboard has finished the last word
- **THEN** that word SHALL be saved too

### Requirement: Typing on the keyboard of the phone

A word that the keyboard has not finished SHALL count as typed: for the buttons that need text, for a search and for the lists that complete links and folders. Fields for a name, an address or a search SHALL ask the keyboard not to correct words.

#### Scenario: Name of a vault
- **WHEN** the person types one word as the name of a new vault
- **THEN** "Create" SHALL be enabled before the word is finished

#### Scenario: Message of one word
- **WHEN** the person types one word to the agent and presses "Send"
- **THEN** the message SHALL hold that word

#### Scenario: Link in a page
- **WHEN** the person types `[` and the first letters of a title, and taps the object in the list
- **THEN** the list SHALL have followed each letter, and the link SHALL take the place of what was typed
