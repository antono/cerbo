## ADDED Requirements

### Requirement: Clone progress

While "Add vault from git" clones a repository, the dialog SHALL show what the
clone is doing and how far it got, until it ends with the vault opened, a
question (credentials, an SSH passphrase, trusting a host, an empty
repository) or an error. It SHALL name the current stage: connecting to the
remote, receiving objects, resolving deltas, checking out files, downloading
attachments, registering the vault. For a stage whose total is known it SHALL
show a progress bar and the counts (objects received of the total and the
bytes received; files checked out of the total; attachments downloaded of the
total); for a stage whose total is not known yet it SHALL show a spinner. The
shown progress SHALL never go backwards within a stage. The dialog SHALL
show the same on a phone, with the progress on screen.

#### Scenario: Progress while receiving
- **WHEN** the person clones a repository and the remote has sent 137 of 1370 objects
- **THEN** the dialog SHALL show the stage "Receiving", a bar at about 10 % and "137 / 1370 objects" with the bytes received so far

#### Scenario: Spinner before the total is known
- **WHEN** the clone has started and the remote has not yet said how many objects it sends
- **THEN** the dialog SHALL show the stage "Connecting" with a spinner, not an empty bar

#### Scenario: Attachments are a stage of their own
- **WHEN** the repository's objects are received and checked out and 3 of 12 attachments are downloaded
- **THEN** the dialog SHALL show "Downloading attachments" with a bar and "3 / 12"

#### Scenario: A question ends the progress
- **WHEN** the remote wants credentials, a key passphrase or trust in a new host during the clone
- **THEN** the progress view SHALL give way to that question, and the progress SHALL start again from the first stage when the clone is retried

#### Scenario: Progress on a phone
- **WHEN** the person clones on a phone-sized window
- **THEN** the stage, the bar and the counts SHALL be on screen without scrolling the dialog
