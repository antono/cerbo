# vault-git Specification

## Purpose
TBD - created by archiving change history-preview-restore. Update Purpose after archive.

## Requirements

### Requirement: Restoring an object from a commit

The daemon SHALL answer `git_restore` for an object and a commit by bringing back the object as the commit left it: its title and folder through the same writes as a person's rename and move, its `page.md` through the page write, and every other file of its folder (except `meta.ttl` and `annotations.ttl`) as stored in the commit, removing files the object has now but did not have then; then it SHALL sync the object's index and commit only that object as a new commit whose body names the restored commit. It SHALL refuse an object the commit does not hold, a detached HEAD and a sync waiting on conflicts, and SHALL make no commit when nothing changed.

#### Scenario: Restore makes a new commit
- **WHEN** `git_restore` restores a page from an older commit
- **THEN** the page SHALL be as that commit left it, a new commit SHALL name only that page, and the older commits SHALL stay in the history

#### Scenario: Restore removes a table added later
- **WHEN** `git_restore` restores a database from a commit before the table "Bugs" was added
- **THEN** `tables/Bugs.csv` SHALL be gone and `schema.toml` SHALL be as in that commit

### Requirement: The status names HEAD

The daemon's `git_status` answer SHALL carry `head`, the id of the commit HEAD is at (null before the first commit), so a client sees a new commit even when the counts of uncommitted changes read the same before and after it.

#### Scenario: A commit outside Cerbo
- **WHEN** a page is edited and committed with git outside Cerbo
- **THEN** the next `git_status` SHALL carry the new commit's id as `head`, and the History tab SHALL list that commit first

### Requirement: An object's versions around a commit

The daemon SHALL answer `git_object_versions` for an object and a commit with `diffable` (the object type's flag) and `files`: for each text file of the object's type whose text differs between the commit's parent and the commit, `path`, `before` and `after` (`""` when the file is absent on that side), in the type's file order. It SHALL read only and need no write permission.

#### Scenario: A file too large
- **WHEN** a commit changed a text file larger than 256 KiB
- **THEN** that file SHALL be listed with `tooLarge: true` and no texts

#### Scenario: An attachment has no files
- **WHEN** `git_object_versions` is asked about an attachment
- **THEN** it SHALL answer `diffable` false and no files

#### Scenario: Versions of a note edit
- **WHEN** a commit changed a note from "a" to "b"
- **THEN** `git_object_versions` SHALL answer one file `page.md` with `before` "a" and `after` "b"

#### Scenario: Versions of a database edit
- **WHEN** a commit changed only the table "Tasks" of a database
- **THEN** `git_object_versions` SHALL answer one file `tables/Tasks.csv`

### Requirement: An object's uncommitted versions

The daemon SHALL answer `git_object_versions` for an object and no commit with `diffable` (the object type's flag) and `files`: for each text file of the object's type whose text in the working tree differs from HEAD, `path`, `before` (the text in HEAD, `""` when HEAD lacks the file or the object) and `after` (the text now, `""` when the file is gone), in the type's file order, under the same size limit as for a commit. A trashed object SHALL be read where it lies in the trash. It SHALL read only and need no write permission.

#### Scenario: An uncommitted edit
- **WHEN** HEAD has a note as "a", the note now reads "b", and `git_object_versions` is asked without a commit
- **THEN** it SHALL answer one file `page.md` with `before` "a" and `after` "b"

#### Scenario: A new object
- **WHEN** a note created since the last commit reads "hello"
- **THEN** it SHALL answer `page.md` with `before` "" and `after` "hello"

#### Scenario: Nothing changed
- **WHEN** the object's files match HEAD
- **THEN** it SHALL answer no files

### Requirement: Discarding an object's uncommitted changes

The daemon SHALL answer `git_discard` for an object by putting it back as HEAD has it, without making a commit:

- an object HEAD holds in the vault: its title and folder through the same writes as a person's rename and move, its `page.md` through the page write, every other file of its folder as stored in HEAD, removing files it has now but HEAD lacks; when it lies in the trash or is gone it SHALL first be brought back to its place;
- an object HEAD does not hold: moved to the vault trash, as a person's delete does;
- an object HEAD holds in the trash: back in the trash as HEAD has it, whether it is now in the vault, changed in the trash or gone.

Then it SHALL sync the object's index. It SHALL answer what it did (`reverted`, `trashed` or `restored`), or that nothing changed when the object already matches HEAD. It SHALL be a person's call only, refused to agents; it SHALL refuse a vault that is not git-backed, an object neither HEAD nor the vault knows, and a sync waiting on conflicts. Other objects and files SHALL NOT be touched.

#### Scenario: Discard an edit
- **WHEN** HEAD has a page as "old", it now reads "new", and `git_discard` is called for it
- **THEN** the page SHALL read "old", `git_status` SHALL no longer list it, and HEAD SHALL be the same commit

#### Scenario: Discard a rename
- **WHEN** a page titled "Plan" in HEAD was renamed to "Plan B" and `git_discard` is called for it
- **THEN** its title SHALL be "Plan" and links to it SHALL read as before the rename

#### Scenario: Discard a table added to a database
- **WHEN** the table "Bugs" was added to a database since the last commit and `git_discard` is called for it
- **THEN** `tables/Bugs.csv` SHALL be gone and `schema.toml` SHALL be as in HEAD

#### Scenario: Discard a new object
- **WHEN** `git_discard` is called for a page created since the last commit
- **THEN** the page SHALL be in the vault trash and the answer SHALL say `trashed`

#### Scenario: Discard a trashed object
- **WHEN** a page HEAD holds was moved to the trash and `git_discard` is called for it
- **THEN** the page SHALL be back in the vault as HEAD has it and the answer SHALL say `restored`

#### Scenario: Only that object
- **WHEN** two pages have uncommitted edits and `git_discard` is called for one
- **THEN** the other SHALL keep its edits and stay in `git_status`

#### Scenario: Refused to an agent
- **WHEN** an agent's connection calls `git_discard`
- **THEN** the daemon SHALL refuse it and change nothing

#### Scenario: Refused during conflicts
- **WHEN** a sync is waiting on conflicts and `git_discard` is called
- **THEN** the daemon SHALL refuse it and change nothing

### Requirement: Fetches of one vault do not break each other
When a fetch finds a remote-tracking ref locked by another process, Cerbo SHALL wait and try again, for about 2 seconds in all, before it reports an error. It SHALL NOT delete the lock file, and SHALL NOT ask for credentials again. A failure to reach the remote or to sign in SHALL be reported at once.

#### Scenario: Sync while the daemon fetches
- **WHEN** the user runs `cerbo git sync` while cerboid fetches the same vault
- **THEN** both fetches SHALL succeed

#### Scenario: A lock that stays
- **WHEN** the lock file of a remote-tracking ref was left behind by a process that crashed
- **THEN** the fetch SHALL fail after about 2 seconds with an error that names the lock file, and the lock file SHALL stay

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

### Requirement: Set the remote
The user SHALL be able to set the `origin` remote of a git-backed vault, through `cerbo git remote URL` or the desktop app. The URL SHALL pass the same checks as `cerbo git init --remote`: on the desktop an `https://` URL with no user name or token in it, or an SSH URL (`user@host:path` or `ssh://[user@]host[:port]/path`), whose user name is allowed because it names the SSH account, not a secret; on Android only `https://`. When `origin` already points elsewhere, Cerbo SHALL replace its URL and drop the remote-tracking refs of the old remote. Setting the remote SHALL NOT push or fetch by itself. Agents SHALL NOT be able to set the remote.

#### Scenario: Add a remote
- **WHEN** the user runs `cerbo git remote https://forge.example/u/notes.git` in a git-backed vault without `origin`
- **THEN** `origin` SHALL be set to that URL, and nothing SHALL be pushed

#### Scenario: Add an SSH remote
- **WHEN** the user runs `cerbo git remote git@forge.example:u/notes.git` on the desktop
- **THEN** `origin` SHALL be set to that URL as given, and nothing SHALL be pushed

#### Scenario: Change the remote
- **WHEN** `origin` points to `https://old.example/u/notes.git` and the user sets `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL point to the new URL, and no ref under `refs/remotes/origin/` from the old remote SHALL remain

#### Scenario: Show the remote
- **WHEN** the user runs `cerbo git remote` without a URL
- **THEN** it SHALL print the `origin` URL, or `none` when there is no `origin`

#### Scenario: Refused URL
- **WHEN** the user sets `https://token@forge.example/u/notes.git`
- **THEN** the command SHALL fail with the same error as `cerbo git init --remote`, and `origin` SHALL be unchanged

#### Scenario: SSH on Android
- **WHEN** the user sets `git@forge.example:u/notes.git` in the Android app
- **THEN** the app SHALL refuse it with an error saying SSH remotes are desktop-only for now, and `origin` SHALL be unchanged

#### Scenario: Not git-backed
- **WHEN** the user sets a remote on a vault that is not git-backed
- **THEN** the command SHALL fail and tell the user to enable git first

#### Scenario: Agent asks
- **WHEN** an agent's client sends the `git_remote` or `git_init` call
- **THEN** the daemon SHALL refuse it as forbidden and change nothing

### Requirement: Git setup in Vault info
The desktop Vault info dialog SHALL let the user enable git on a vault that is not git-backed, with an optional remote URL, add a remote to a git-backed vault without `origin`, and change the URL of `origin`. Every remote URL field (here and in Clone vault) SHALL have a small HTTPS / SSH switch: the switch SHALL follow the type of the URL typed or pasted, and flipping it SHALL rewrite a URL of a known form into the other form (`https://host/owner/repo.git` ↔ `git@host:owner/repo.git`). After a remote is set or changed, the app SHALL start Sync for the vault, asking for credentials, a key passphrase or trust in a new host when the remote needs them. The dialog and the git indicator SHALL show the new state without reopening the vault.

#### Scenario: Enable git from Vault info
- **WHEN** the user opens Vault info for a vault that is not git-backed and chooses Enable git without a URL
- **THEN** the vault SHALL become git-backed with one commit, and the dialog SHALL show its branch and one commit

#### Scenario: Enable git with a remote
- **WHEN** the user chooses Enable git and gives `https://forge.example/u/notes.git`
- **THEN** the vault SHALL become git-backed with `origin` set to that URL, and Sync SHALL start

#### Scenario: Add a remote from Vault info
- **WHEN** the vault is git-backed without `origin` and the user adds `https://forge.example/u/notes.git`
- **THEN** `origin` SHALL be shown with that URL, and Sync SHALL start

#### Scenario: Pasted URL sets the switch
- **WHEN** the user pastes `git@forge.example:u/notes.git` into the URL field
- **THEN** the switch SHALL show SSH

#### Scenario: Flipping the switch
- **WHEN** the field holds `https://forge.example/u/notes.git` and the user flips the switch to SSH
- **THEN** the field SHALL hold `git@forge.example:u/notes.git`, and flipping back SHALL give `https://forge.example/u/notes.git`

#### Scenario: Flipping an unknown form
- **WHEN** the field holds `ssh://git@forge.example:2222/u/notes.git` and the user flips the switch to HTTPS
- **THEN** the field SHALL become `https://forge.example/u/notes.git`, dropping the SSH user and port

#### Scenario: Remote needs credentials
- **WHEN** Sync after adding a remote is refused for missing credentials
- **THEN** the app SHALL show its sign-in prompt, and the remote SHALL stay set whether or not the user signs in

#### Scenario: Refused URL in the dialog
- **WHEN** the user enters an `https://` URL holding a token
- **THEN** the dialog SHALL show the error next to the field, and SHALL NOT change the vault

### Requirement: Conflicts stop sync
If a merge leaves conflicts, sync SHALL stop before committing or pushing and SHALL list the conflicted objects by title and conflict kind (text, title, other property, deleted on one side). The user SHALL be able to resolve each conflict by taking one side. A text conflict SHALL be shown as the merged page with each disputed place marked, this machine's text against the remote's, and the user SHALL be able to decide each place on its own: accept the remote's text, reject it and keep this machine's, or keep both; the text SHALL be usable as the resolution only when every place is decided. The user SHALL be able to ask the vault's agent, with one action for the whole sync and an optional comment, to resolve every open conflict. The merge commit SHALL be made only when every conflict is resolved, and sync SHALL then push. Aborting SHALL restore the vault to its state before sync.

#### Scenario: Text conflict
- **WHEN** both sides changed the same lines of `page.md` in page `Berlin trip` and the user syncs
- **THEN** sync SHALL stop, list `Berlin trip` with a text conflict, and SHALL NOT push

#### Scenario: Abort
- **WHEN** the user aborts a sync that stopped on conflicts
- **THEN** the working tree and local branch SHALL be exactly as they were before sync started

#### Scenario: Trashed on one side, edited on the other
- **WHEN** a page was trashed on one side and edited on the other
- **THEN** sync SHALL report a deleted-on-one-side conflict, offering to keep the edited page or to trash it

#### Scenario: Deciding each disputed place
- **WHEN** a text conflict has two disputed places and the user accepts the remote's text in the first and rejects it in the second
- **THEN** the resolved page SHALL hold the remote's text in the first place, this machine's text in the second, and everything git merged by itself unchanged

#### Scenario: Undecided place
- **WHEN** one disputed place of a text conflict is not decided yet
- **THEN** the text SHALL NOT be offered as the resolution

#### Scenario: Undoing a decision
- **WHEN** the user undoes the decision of a disputed place
- **THEN** the place SHALL show both texts again and SHALL count as not decided

#### Scenario: Merge with the agent
- **WHEN** a sync stopped on three conflicts and the user chooses to merge with the agent, writing "prefer the remote's wording"
- **THEN** the vault's agent SHALL be asked once to resolve all three conflicts, with that comment, and each conflict the agent resolves SHALL leave the list

#### Scenario: Merge with the agent without a comment
- **WHEN** the user chooses to merge with the agent and writes no comment
- **THEN** the agent SHALL still be asked to resolve every open conflict

#### Scenario: No agent
- **WHEN** the vault has no connected agent
- **THEN** merging with the agent SHALL NOT be offered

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

### Requirement: Add a vault by cloning
The user SHALL be able to add a vault by giving a repository URL, `https://` or, on the desktop, SSH, and, optionally, a target folder that is missing or empty. Cerbo SHALL clone the repository into that folder, fetch the vault's LFS attachments, and register the vault with the id from `cerbo.toml`. Without a target folder the vault SHALL go into the vault storage, as defined by the `vault-storage` capability (change `add-vault-storage`, "Clone into storage"); the checks of this capability apply the same way.

#### Scenario: Clone a vault
- **WHEN** the user runs `cerbo vault clone https://forge.example/u/notes.git ~/notes`
- **THEN** `~/notes` SHALL hold the checked-out vault, registered with the id from `~/notes/cerbo.toml`

#### Scenario: Clone over SSH
- **WHEN** the user runs `cerbo vault clone git@forge.example:u/notes.git ~/notes` with a key in ssh-agent that the forge accepts
- **THEN** `~/notes` SHALL hold the checked-out vault with its attachments, and its `origin` SHALL be the SSH URL

#### Scenario: Target folder not empty
- **WHEN** the target folder exists and is not empty
- **THEN** clone SHALL fail before contacting the remote and SHALL NOT change the folder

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
