# vault-git Specification

## Purpose

Lets a vault live in a git repository: add it by cloning, record changes as commits, see when the remote has new work, and sync with it by fetching, merging and pushing. The same behaviour holds on desktop, in the CLI and on Android.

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

### Requirement: One vault, one repository
A vault's git repository SHALL be rooted at the vault root, the folder holding `cerbo.toml`, and SHALL hold only that vault's data. A repository around the vault root SHALL NOT be the vault's repository, and two vaults SHALL NOT share a repository.

#### Scenario: Layout of a vault repository
- **WHEN** a vault with git enabled is pushed to a remote
- **THEN** the remote repository's root SHALL show `cerbo.toml`, `vault/`, `trash/`, `README.md` and `AGENTS.md`, where `vault/` and `trash/` show once they hold an object (git keeps no empty folders, and Cerbo commits no placeholder files)

#### Scenario: Vault files tracked by an outer repository
- **WHEN** the vault root is not a repository root, but its files are tracked by a repository around it (for example a code project)
- **THEN** the vault SHALL NOT be git-backed, Cerbo SHALL NOT run any git operation in that outer repository, and git commands SHALL fail with an error explaining the one-vault-one-repository rule

### Requirement: Git-backed vault
A vault SHALL be git-backed when its root is the top of a git working tree: a plain repository, a submodule, or a repository nested in an outer one. Git features SHALL be offered only for git-backed vaults. Cerbo SHALL work on one remote, `origin`, and one branch. Git SHALL work without a `git` program installed.

#### Scenario: Plain folder has no git features
- **WHEN** a vault's root is not a git working tree
- **THEN** commit, sync and history SHALL NOT be offered, and git commands SHALL fail with an error saying the vault is not a git repository

#### Scenario: Vault as a submodule of a code project
- **WHEN** a code project has the vault's repository as a submodule at `myproject/notes`
- **THEN** the vault at `myproject/notes` SHALL be git-backed, and Cerbo SHALL commit, fetch and push only in the submodule's repository

#### Scenario: No git program needed
- **WHEN** a git-backed vault is used on a system without the `git` program
- **THEN** status, commit, fetch, sync and clone SHALL still work

### Requirement: Detached HEAD is attached before work
When a git-backed vault opens with a detached HEAD, as a submodule update leaves it, Cerbo SHALL check out the vault branch if HEAD equals that branch's tip or is an ancestor of it. Otherwise commit and sync SHALL be refused, with an error saying the vault is not on its branch. Cerbo SHALL never commit on a detached HEAD.

#### Scenario: Fresh submodule update
- **WHEN** `git submodule update` leaves the vault detached at the tip of `origin/main`
- **THEN** opening the vault SHALL check out `main` at that commit, with no change to any file

#### Scenario: Detached on a foreign commit
- **WHEN** HEAD is detached at a commit that is not on the vault branch
- **THEN** Commit and Sync SHALL be refused with an error, and no commit SHALL be made

### Requirement: Outer repository is left alone
Cerbo SHALL NOT stage, commit or change anything in a repository around the vault. That includes the submodule pointer of a code project, which stays the user's to update.

#### Scenario: Submodule pointer moves
- **WHEN** Cerbo commits in a vault that is a submodule of a code project
- **THEN** the code project SHALL show the submodule as having new commits, and Cerbo SHALL NOT commit that change in the code project

### Requirement: Uninitialised submodule
When a registered vault's folder is an empty, uninitialised submodule of an outer repository, Cerbo SHALL say so and offer to initialise it. Initialising SHALL fetch only that submodule.

#### Scenario: Project cloned without recursion
- **WHEN** a code project was cloned without `--recursive` and its `notes` submodule, a registered vault, is empty
- **THEN** opening the vault SHALL show that the vault data is not fetched and offer to fetch it

### Requirement: Enable git on an existing vault
The user SHALL be able to turn an existing vault into a git-backed vault, optionally giving a remote URL. Cerbo SHALL create the repository at the vault root, make sure `.gitignore` (with `/cerbo/`) and `.gitattributes` are in place, and make a first commit of the vault data.

#### Scenario: Enable with a remote
- **WHEN** the user runs `cerbo git init --remote https://forge.example/u/notes.git` in a vault that is not git-backed
- **THEN** the vault root SHALL become a git repository with `origin` set to that URL, and one commit holding the vault data

#### Scenario: Outer repository tracks the vault files
- **WHEN** the user enables git while the vault's files are tracked by an outer repository
- **THEN** the command SHALL fail with an error that says to remove the vault from the outer repository first (or make it a submodule), and SHALL change nothing

#### Scenario: Vault root holds other files
- **WHEN** the user enables git in a vault whose root also holds `notes.txt`
- **THEN** the repository SHALL be created, the first commit SHALL NOT contain `notes.txt`, and status SHALL list it as not vault data

#### Scenario: Already git-backed
- **WHEN** the user enables git on a vault that is already git-backed
- **THEN** the command SHALL fail and SHALL NOT change the repository

### Requirement: Cloning a repository that is not a vault
Clone SHALL refuse a repository whose root has no `cerbo.toml` and is not an old-layout vault. The cloned files SHALL be removed, and the error SHALL say that a vault repository holds only vault data. An empty repository SHALL be accepted: Cerbo SHALL initialise a new vault in it and leave the init changes uncommitted.

#### Scenario: Not a vault
- **WHEN** the user clones a repository with files but neither `cerbo.toml` nor `.cerbo/vault.toml` at its root
- **THEN** clone SHALL fail with that error, and the target folder SHALL be left as it was before

#### Scenario: Empty repository
- **WHEN** the user clones a freshly created empty repository
- **THEN** a new vault SHALL be initialised at the target folder and registered

### Requirement: Cloning an old-layout vault
A cloned repository whose root holds `.cerbo/vault.toml` and no `cerbo.toml` SHALL be kept and SHALL be offered migration, as the desktop migration dialog or a pointer to `cerbo migrate --git` in the CLI. After migration, the migration commit SHALL be pushed by the next sync.

#### Scenario: Clone a vault pushed by an older Cerbo
- **WHEN** the user clones a repository in the old layout
- **THEN** the checkout SHALL be kept, the vault SHALL NOT be opened, and migration SHALL be offered

### Requirement: Cloning a vault that is already registered
Clone SHALL refuse a vault whose id is already registered on this machine. The error SHALL name the folder where that vault is registered, and the cloned folder SHALL be removed.

#### Scenario: Second copy of the same vault
- **WHEN** a vault with id `X` is registered at `~/notes` and the user clones a repository whose `cerbo.toml` has id `X` into `~/notes2`
- **THEN** clone SHALL fail with an error naming `~/notes`, `~/notes2` SHALL be left as it was before, and the registry SHALL be unchanged

### Requirement: Status in vault terms
Status SHALL list uncommitted changes as Cerbo objects: each with its uuid, kind (page, attachment, view, ontology), title and change (created, edited, renamed, moved, retyped, annotated, trashed, restored, deleted). Other vault files (`cerbo.toml`, `README.md`, `AGENTS.md`, `.gitignore`, `.gitattributes`) SHALL be listed by path.

#### Scenario: Edited and renamed page
- **WHEN** page `Shopping` is renamed to `Groceries` and its text is edited, and nothing is committed
- **THEN** status SHALL list one page object titled `Groceries` with changes `renamed` (from `Shopping`) and `edited`

#### Scenario: Trashed page
- **WHEN** page `Old note` is moved from `vault/` to `trash/`
- **THEN** status SHALL list one page object `Old note` with change `trashed`, not a deletion and a creation

#### Scenario: Clean vault
- **WHEN** the working tree matches the last commit
- **THEN** status SHALL report no changes

### Requirement: Commit on request
A commit SHALL happen only when the user or an agent asks for one, or when the app exits with uncommitted changes. A commit SHALL hold every uncommitted change to vault data and SHALL use the commit message format. With nothing to commit, no commit SHALL be made.

#### Scenario: Commit button
- **WHEN** the user presses Commit in a vault with uncommitted changes and confirms the message
- **THEN** one commit SHALL be made holding all of those changes, and status SHALL then report no changes

#### Scenario: Nothing to commit
- **WHEN** commit is requested in a vault with no changes
- **THEN** no commit SHALL be made and the request SHALL report that there was nothing to commit

### Requirement: Only vault data is committed
A commit SHALL include only vault data: `cerbo.toml`, `vault/`, `trash/`, `README.md`, `AGENTS.md`, `.gitignore` and `.gitattributes`. Any other file in the repository SHALL be listed by status as not vault data, SHALL NOT be committed, and SHALL NOT block commit or sync.

#### Scenario: Stray file
- **WHEN** a file `notes.txt` is placed at the vault root and the user commits
- **THEN** the commit SHALL NOT contain `notes.txt`, and status SHALL list it as not vault data

### Requirement: Commit author
A commit SHALL use the user's identity as author and committer, taken from git's configured `user.name` and `user.email` or else from Cerbo's settings. If neither exists, commit SHALL fail and ask the user to set an identity. Agent involvement SHALL be recorded in the message, not by changing the author.

#### Scenario: No identity
- **WHEN** a commit is requested and no git identity or Cerbo identity is set
- **THEN** the commit SHALL fail with an error that says how to set one

#### Scenario: The app asks for an identity
- **WHEN** a person commits, syncs, enables git or migrates with git in the app and no git identity or Cerbo identity is set (as on a phone, which has no git config)
- **THEN** the app SHALL ask for a name and email before the operation, save them as Cerbo's identity (`[user]` in `git.toml`, keeping the file's other settings) and then run the operation; Cancel SHALL run nothing
- **AND** "Git name and email" in the menu SHALL change Cerbo's identity at any time

### Requirement: Background fetch
While a git-backed vault is open in the desktop app or watched by cerboid, Cerbo SHALL fetch `origin` when the vault opens and then every 15 minutes. The interval SHALL be configurable, and 0 SHALL turn background fetch off. Fetch SHALL NOT change the working tree, the local branch or the index.

#### Scenario: Fetch leaves the vault alone
- **WHEN** a background fetch brings new remote commits
- **THEN** no vault file and no local branch SHALL change

#### Scenario: Offline
- **WHEN** a background fetch fails because the remote cannot be reached
- **THEN** no error dialog SHALL appear, and the git status indicator SHALL show the time of the last successful fetch

### Requirement: Notify about remote changes
When a fetch finds commits on the remote branch that the local branch does not contain, the user SHALL be notified once for each new remote head. The notification SHALL give the number of commits and their subjects, and SHALL offer Sync.

#### Scenario: New commits upstream
- **WHEN** a fetch finds 3 remote commits that are not in the local branch
- **THEN** one notification SHALL say there are 3 new commits, list their subjects, and offer Sync

#### Scenario: Same remote head again
- **WHEN** a later fetch finds the same remote head that was already announced
- **THEN** no new notification SHALL be shown

### Requirement: Pushed history is kept
Cerbo SHALL NOT force-push, and SHALL NOT rewrite commits that are reachable from the remote branch.

#### Scenario: Push rejected twice
- **WHEN** the push is rejected again after the second fetch and merge
- **THEN** sync SHALL stop with an error, SHALL NOT force-push, and the local merge commits SHALL be kept

### Requirement: Triple-level merge of Turtle files
`meta.ttl` and `annotations.ttl` SHALL be merged as sets of triples, not as lines. A triple added or removed on one side SHALL be applied. When both sides changed a single-valued property, `schema:dateModified` SHALL take the later value. Other single-valued properties with different values on the two sides SHALL be a conflict. The merged file SHALL be written in Cerbo's normal serialization.

#### Scenario: Both sides edited the page
- **WHEN** the same page was edited on two machines, so both changed `schema:dateModified`
- **THEN** the merged `meta.ttl` SHALL hold the later `dateModified`, with no conflict

#### Scenario: Different properties added
- **WHEN** one side added a type and the other side changed the title
- **THEN** the merged `meta.ttl` SHALL hold both the new type and the new title

#### Scenario: Renamed differently on both sides
- **WHEN** both sides changed `schema:name` of the same page to different values
- **THEN** sync SHALL report a conflict on that page's title

### Requirement: Git operations do not race vault writes
Git operations that change the working tree or the branch SHALL NOT run at the same time as page writes in the same vault. A write requested during such an operation SHALL wait until the operation ends.

#### Scenario: Edit during sync
- **WHEN** an agent writes a page while a sync is merging
- **THEN** the write SHALL be applied after the merge finishes and SHALL NOT be lost or committed into the merge commit
