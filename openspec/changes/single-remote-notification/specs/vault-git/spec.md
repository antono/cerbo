## ADDED Requirements

### Requirement: One OS notification of remote changes per vault
The app SHALL keep at most one OS notification of remote changes per vault, on Linux desktops and on Android. A newer remote head SHALL update the notification shown before with the latest number of commits and their subjects, instead of adding another. The notification SHALL be withdrawn when the app syncs the vault, when the user dismisses the in-app notice, and when a newer remote head is shown only in the app because the window is focused.

#### Scenario: More commits arrive
- **WHEN** a notification says a vault has 3 new commits, and a later fetch finds 5
- **THEN** that notification SHALL say 5 new commits, and no second one SHALL be shown for the vault

#### Scenario: Android after a restart of the app
- **WHEN** a notification of the vault is still shown on Android, the app restarts, and a fetch finds a newer remote head
- **THEN** the notification SHALL be replaced, not joined by another

#### Scenario: Two vaults
- **WHEN** two vaults both have new remote commits
- **THEN** each vault SHALL have its own single notification

#### Scenario: Synced
- **WHEN** the user syncs the vault in the app
- **THEN** its notification SHALL be withdrawn
