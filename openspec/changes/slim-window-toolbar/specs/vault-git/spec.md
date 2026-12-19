# Spec Delta

## ADDED Requirements

### Requirement: Git indicator opens Commit & sync

The toolbar's git indicator SHALL show the git icon, the number of uncommitted changes and the ↑/↓ counts, and nothing else; the time of the last fetch SHALL be in its tooltip. The toolbar SHALL have no separate Sync button. Clicking the indicator SHALL open the Commit & sync dialog.

#### Scenario: Indicator content
- **WHEN** the vault has 2 changes and was fetched 5 minutes ago
- **THEN** the indicator SHALL show the icon and "2", and its tooltip SHALL say "last fetch 5 min ago"

### Requirement: Commit & sync dialog

The dialog SHALL show the branch, the changes, ↑/↓ and the last fetch. With changes and a remote, its main action SHALL be "Commit & sync", with "Commit only" beside it and a line saying sync moves commits only, so the changes are committed first. With changes and no remote it SHALL offer "Commit"; without changes but with a remote, "Sync"; with neither, a way to Vault info to add a remote.

#### Scenario: Commit and sync in one step
- **WHEN** the vault has 2 changes and a remote, and the user clicks the git indicator and then "Commit & sync"
- **THEN** one commit SHALL be made, then the vault SHALL sync, and the dialog SHALL close

#### Scenario: Nothing to commit
- **WHEN** the vault has no changes, its remote is 3 commits ahead, and the user clicks the git indicator
- **THEN** the dialog SHALL show "↓3" and offer Sync

#### Scenario: Phone
- **WHEN** the window is 390px wide
- **THEN** the git indicator and every button of the dialog SHALL be on screen

## MODIFIED Requirements

### Requirement: Manual sync
Sync SHALL run only on request. It SHALL fetch `origin`, merge the remote branch into the local branch (fast-forward when possible), and push. If the push is rejected because the remote moved, sync SHALL fetch and merge once more before giving up. Sync SHALL refuse to start while there are uncommitted changes. Sync requested in the desktop app for the open vault with uncommitted changes SHALL open the Commit & sync dialog instead.

#### Scenario: Fast-forward
- **WHEN** the local branch has no commits that the remote lacks, and the user syncs
- **THEN** the local branch SHALL fast-forward to the remote head and nothing SHALL be pushed

#### Scenario: Both sides have commits
- **WHEN** both sides have new commits that merge cleanly, and the user syncs
- **THEN** a merge commit SHALL be made in the commit message format and pushed

#### Scenario: Uncommitted changes
- **WHEN** sync is requested from command mode while status reports changes
- **THEN** sync SHALL NOT fetch or merge, and the Commit & sync dialog SHALL open
