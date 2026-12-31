# Parity: git

Commit and sync, remote changes, conflicts, history, setup, clone, sign-in.

Specs: `vault-git`, `vault-git-credentials`, `vault-git-lfs`,
`vault-history-view`, `desktop-history-panel`, `background-sync` (main), and
the deltas of the active change `add-vault-git`, whose code exists (all its
tasks are ticked except 6.4, a manual check against a real forge).
Neighbour included: `application-lifecycle` "Secure Application Exit", for the
exit commit only. Neighbours left to their own areas: `trash-view` (it shares
the main-view slot and `src/lib/vault-history.ts` with this area),
`vault-info` (rows that are not git), `vault-storage`, `vault-folder-name`,
`desktop-window-toolbar`, `vault-layout-migration` ("Create repository and
migrate").

A requirement that stands both in a main spec and in `add-vault-git` has one
entry, under the main text, which is newer. "Delta" marks a requirement that is
only in the change.

| Scope | Count | Entries |
|---|---|---|
| UI: cerbruno must implement it | 33 | git-01 to git-33 |
| SHARED: core or cerboid does it, cerbruno must not break it | 38 | git-34 to git-71 |
| OUT | 5 | git-72 to git-76 |

Paths are relative to the repository. `rpc` is `core/src/rpc/mod.rs`, `ops` is
`cerboid/src/ops.rs`. Test files are in `e2e/specs/vault/` unless noted; their
phone cases are out of scope. Line numbers are of the commit that added
cerbruno.

## What cerbruno has today

It links `cerbo-core` and has one worker thread that reads and saves a page
(`cerbruno/src/worker.rs`). It has no daemon client, dialog, toolbar, notice,
right panel, vault list or file watching. Nothing of this area exists yet.

## Rules for the whole area

- Git runs in cerboid. The app calls it with `Call::Git*` over
  `core/src/rpc/client.rs` (`Client::connect` :123, `call` :213,
  `call_with_timeout` :221, `next_event` :254), after `connect_or_replace` in
  `core/src/rpc/launch.rs:145`. Three things run in the app process instead:
  clone (git-23), the credentials overview (git-32) and the commit identity
  (git-05).
- Before asking the daemon for status, log or conflicts, check
  `cerbo_core::git::is_git_backed` (`core/src/git/mod.rs:412`). A vault without
  git has no status; it is not an error (`src-tauri/src/git_commit.rs:54`).
- Write the editor's pending save before every commit, sync, restore, discard
  and quit. If the save fails, stop and show that error.
- After every operation that can change files (sync, resolve, abort, restore,
  discard), reload the object list, the open object and the git status.
- Show the daemon's error text as it comes; it never holds credentials. Branch
  on the code, never on the text: `conflict`, `timed_out`, `client_timeout`,
  `not_fetched`, `auth_required`, `ssh_passphrase_required`,
  `ssh_host_unknown`, `unavailable`, `forbidden`. Some texts (`GitError`,
  `core/src/git/mod.rs:91`) name CLI commands, also in the old app.

---

## 1. Git indicator and Commit & sync

### git-01 Git indicator opens Commit & sync (`vault-git`)

Scope: UI.

- A toolbar button with a branch icon. It exists only while the vault's git
  status is known, so never in a vault without git.
- It shows a count pill (changed objects plus other vault files, hidden at 0),
  `↑n` (commits to push) and `↓n` (commits to pull), each hidden at 0.
- Accent colour when there is a remote and the branch is ahead, behind, or not
  on the remote yet (`ahead` and `behind` both null).
- Tooltip and accessible name, joined with ", ":
  `Git: 137 changes to commit` or `Git: no changes to commit`; `on main`; then
  `no remote`, or `not on the remote yet`, or `2 to push` / `3 to pull`, or
  `up to date with the remote`; with a remote also `last fetch 5 min ago`.
- Age words: `never`, `just now` (under 60 s), `N min ago`, `N h ago`,
  `1 day ago`, `N days ago`.
- A click opens the Commit & sync dialog and closes other dialogs; a second
  click closes it.
- Refresh: on a vault change, every 15 s, on window focus, and 400 ms after a
  save or a change of the object list. One request at a time, at most one more
  queued. A failed refresh keeps the last status.

Backend: `Call::GitStatus` rpc:1361, ops:1173.
Port: `src/lib/git-status.ts` (137 lines), `src/lib/git.svelte.ts` (56).
Tests: `vault-git-commit` "shows the changes to commit and how the branch
stands"; `vault-git-sync` "pushes local commits from the git indicator, on the
desktop and on a phone".

### git-02 Commit & sync dialog (`vault-git`)

Scope: UI. The mode comes from the status:

| Changes | Remote | Title | Buttons |
|---|---|---|---|
| yes | yes | Commit & sync | Cancel, Commit only, **Commit & sync** |
| yes | no | Commit | Cancel, **Commit** (or **Commit without description** when it is empty) |
| no | yes | Sync | Cancel, **Sync** |
| no | no | Commit | Cancel |

- Status line under the title: `main · ↑2 ↓3 · fetched 5 min ago`,
  `main · up to date · ...`, `main · not on the remote yet · ...`,
  `main · no remote`; `detached HEAD` in place of the branch.
- `Loading…` first. With nothing to commit: `Nothing to commit.` followed by
  `Sync pulls new commits from the remote and pushes yours.`, or, without a
  remote, `To sync with another device, add a remote in Vault info.`, where the
  last words are a link that opens Vault info (git-20).
- In the first mode, an explanation: `Sync moves commits, not loose edits:
  these changes are committed first, then Cerbo pulls new commits from the
  remote and pushes yours.`
- Fields: `Subject`, read-only, built by Cerbo, shown at once; `Description`,
  5 lines, editable. Trailers are committed but never shown.
- While running: `Committing…`, `Syncing…`, buttons disabled.
- Ctrl+Enter runs the primary button, Esc and a click outside close. The
  footer names both keys.
- Commit: ask for an identity if there is none (git-05), save the editor, send
  `GitCommit{body, expected}` with the `fingerprint` of the draft request,
  refresh, close, then sync if that button was used.
- Code `conflict` (the vault changed while the dialog was open): nothing was
  committed. Load the request again, keep the person's text, and show `The
  vault changed while this dialog was open (N new or different changes, M no
  longer there). Nothing was committed. Look at the changes below, check the
  description, and commit again.` When the counts are equal the bracket says
  `pages changed again`. When nothing is left: `The changes were committed or
  undone meanwhile: there is nothing to commit now.`

Not implemented by the old app: the spec says the dialog shows the changes, and
the text above says "the changes below", but the old dialog lists no objects,
only the subject. `GitStatus` gives the list; cerbruno should show it.

Backend: `Call::GitDraftRequest` rpc:1411, ops:1596; `Call::GitCommit`
rpc:1278, ops:1103.
Port: `src/lib/git-commit.ts` (195; modes, texts, change counting).
Tests: `vault-git-commit` "says there is nothing to commit in a clean vault";
`vault-git-commit-no-agent` "shows changes made while it was open instead of
committing them"; `vault-git-sync` "sync with uncommitted changes opens
Commit & sync, which commits, merges and pushes".

### git-03 Agent drafts the commit message (`vault-git`)

Scope: UI.

- When the dialog opens with changes, the agent chosen in the Agent tab drafts
  the description, if it is connected. The subject and the buttons do not wait.
- Placeholder: `Waiting for the agent’s draft… or write your own`, else `What
  changed and why (optional)`.
- Note under the field, by state: `The agent is drafting a description…`;
  `Drafted by the agent. Edit it as you like.`; `No agent is available.
  Describe the change yourself, or commit without a description.`; `The agent
  did not answer within 30 seconds. Commit without a description, or write
  one.`; `The agent could not draft a description (<error>). Commit without
  one, or write one.`
- A draft never overwrites typed text. It is offered: `The agent’s draft came
  after you started writing.` with the button `Use the draft`.
- Clean the draft: drop a code fence around it and any `Cerbo-` or
  `Co-authored-by:` line.

Backend: the prompt comes ready from `GitDraftRequest`. The draft session is
only in `src-tauri/src/git_commit.rs`: `draft_body` :185, `tried_tools` :206,
`run_draft` :219, `wait_for` :252. It is an ephemeral text-only session with a
30 s deadline, deleted afterwards unless the agent tried to use tools.
Tests: `vault-git-commit` "shows the subject at once, not the trailers, then
fills in the agent’s draft", "offers to commit without a body when the draft
takes more than 30 seconds"; `vault-git-commit-no-agent` "shows the subject, no
trailers and an empty body, and commits what the person wrote".

### git-04 Commit on request (`vault-git`, delta)

Scope: UI. Besides the indicator, the command `Commit changes` in command mode
opens the dialog, only for a git-backed vault. No key of its own. Cerbo never
commits by itself, except at quit (git-19) and for the operations that say so
(restore, enable git, migration).

Backend: `Call::GitCommit`. Port: action `src/lib/actions.ts:534-562`.
Tests: `vault-git-commit-no-agent` "offers Commit changes in command mode for a
git-backed vault".

### git-05 Commit author (`vault-git`, delta)

Scope: UI for "The app asks for an identity"; the lookup order is in core.

- Before a commit, a sync, the first commit (enable git) and a migration
  commit, check the identity. If there is none, open `Git name and email`.
- Hint: `Before the commit, give the name and email Cerbo puts on commits.
  Anyone who can see the repository sees them.` The words name the action:
  commit, sync, first commit, migration.
- Name must not be empty; email must match `^[^@\s]+@[^@\s]+$`. Button
  `Save and commit` (or the other action). Cancel or Esc: nothing runs.
- The command `Git name and email` opens the same dialog to change it: `The
  name and email Cerbo puts on commits. Git's own settings, where you have
  them, come first.`, button `Save`.

Deviation of the old app: the spec puts this in the menu, but it is reachable
only through command mode, not in the `⋯` menu.

Backend: `cerbo_core::git::current_identity` `core/src/git/commit.rs:84`,
`set_cerbo_identity` :55, called in the app process.
Tests: no e2e for the dialog; `vault-git-exit` covers the error without an
identity.

---

## 2. Sync, remote changes and conflicts

### git-06 Manual sync (`vault-git`)

Scope: UI.

- Starts from the dialog (git-02), a remote notice (git-07) or the command
  `Sync with remote`. One sync at a time in the app.
- With uncommitted changes it does not sync: it opens the Commit & sync dialog.
- Then identity (git-05), then `GitSync` with the sign-in questions (git-29 to
  git-31). Allow 600 s, on its own connection, so status keeps answering.
- The result is a card at the bottom right (git-07):
  - `Already up to date.`
  - `Synced: local commits pushed.`
  - `Synced: 137 new commits pulled.` or `... pulled and pushed.`
  - `Synced: 137 new commits merged.` or `... merged and pushed.`
  - appended when needed: ` 1 attachment is not downloaded yet; the next sync
    tries again.` / ` N attachments are not downloaded yet; ...`
  - an error: its text and `Try again`.
- Afterwards reload the vault, drop its remote notice and withdraw its desktop
  notification.

Backend: `Call::GitSync` rpc:1305, ops:1631; `core/src/git/sync.rs:1511`,
report types :179.
Port: `src/lib/git-sync.svelte.ts` (337), `src/lib/git-sync.ts` (222),
`src-tauri/src/git_sync.rs` (235; `long_call` :77, `ssh_answer` :120,
`typed_auth` :128).
Tests: `vault-git-sync` "announces new remote commits with their subjects and
syncs them on request", "pushes local commits from the git indicator, ...",
"sync with uncommitted changes opens Commit & sync, ...".

### git-07 Notify about remote changes (`vault-git`, delta)

Scope: UI.

- Cards at the bottom right, one per vault: `137 new commits on main`, prefixed
  with `<Vault>: ` when that vault is not the open one. Up to 5 subjects, then
  `and N more`. Buttons `Sync` and an X named `Later`.
- The same card shows `Syncing…`, the outcome, or an error. More buttons by
  state: `Try again`, `Resolve conflicts`, `Commit first…` (open vault only).
- One card per remote head: the same head again is not shown, also after
  `Later`. A newer head updates the card.
- Subscribe with `remote_changes: true` only once the window can show cards:
  the daemon counts a head as announced for the connection that got it.

Backend: events `RemoteAhead{vault,branch,head,count,subjects}` rpc:814 (at
most 20 subjects) and `SyncConflict` rpc:829; `cerboid/src/fetch.rs`.
Port: `src/lib/git-sync.ts`; late subscribe in `src-tauri/src/agent.rs:203-339`.
Tests: `vault-git-sync` "announces new remote commits ...", "does not announce
the same remote head again".

### git-08 One OS notification of remote changes per vault (`vault-git`)

Scope: UI. When a remote change is announced and the window has no focus, show
one desktop notification: title `Notes: 137 new commits on main`, up to 3 lines
`• subject`, `and N more`, `Open Cerbo to sync.` A newer head replaces it in
place. Withdraw it on sync, on `Later`, and when the change is announced or
read with the window focused.

Backend: only in `src-tauri/src/remote_notification.rs` (121 lines;
`notify_rust` handles kept per vault: `show` :63, `withdraw` :78).
Tests: unit test there, "a_vault_keeps_one_notification"; no e2e.

### git-09 Conflicts stop sync (`vault-git`)

Scope: UI. The largest screen of the area: dialog `Sync conflicts`, about 860
wide.

- Opens from `Resolve conflicts` and by itself when a sync stops. When a vault
  opens, ask `GitConflicts` once, so a sync stopped before a restart is shown.
- Intro: `The remote’s commit could not be merged into main by themselves.
  Nothing was committed or pushed. Resolve each conflict; the sync then goes
  on.` (`The remote’s N commits` for more than one).
- A row per conflict: object title and kind: `Text conflict`, `Title conflict`,
  `Other property conflict: <properties>`, `Deleted here, edited on the
  remote`, `Deleted on the remote, edited here`, `Deleted on one side`.
- Row buttons `Take mine` and `Take theirs`; for a deleted object `Keep the
  edited page` and `Trash it`, mapped to a side through `deleted_on`.
- A text conflict with both texts also shows the diff. Legend: this machine's
  text struck and red, the remote's green, `N of M decided`. Each place is
  `Conflict 1 of 2` with `Accept` (the remote's), `Reject` (keep this
  machine's), `Keep both` (this machine's, then the remote's); then
  `Accepted: the remote’s text`, `Rejected: this machine’s text kept` or `Both
  kept`, with `Undo`. 3 lines of context, `⋯ N unchanged lines` between.
  `Use this text` is enabled once all are decided; until then `Decide every
  conflict to use the text.` It sends the composed text.
- The marker parser accepts only whole `<<<<<<<` / `=======` / `>>>>>>>`
  blocks, drops a `|||||||` base, and otherwise treats the page as one place.
- `Merge with agent…`, only in the open vault with an agent connected: a
  comment field `Comment for the agent (optional): how should it merge this
  conflict?`, placeholder `For example: keep my wording, but take the remote’s
  new sections.`, `Cancel`, `Send to agent` (Ctrl+Enter). It opens the Agent
  tab and sends the prompt with the objects as context. Then `Asked the agent
  to merge. Each conflict it resolves leaves this list.`, or `The agent could
  not be asked.`
- The list is read again every 3 s while idle. Decisions survive, keyed by
  object and kind.
- After the last conflict the sync goes on by itself: `Making the merge commit
  and pushing…`, then the dialog closes. If that step fails: `Every conflict is
  resolved.` and `Finish sync`.
- Footer `Abort sync…`, then `Put the vault back as it was before this sync?`
  with `Abort sync` and `Keep`; and `Close`. Closing leaves the sync stopped.
  After an abort the card says `Sync aborted: the vault is as it was before.`
- Esc leaves the comment first, then the abort question, then the dialog.
- Other states: `Loading…`; `No sync is stopped on conflicts.`; `A step of this
  sync stopped half-way. Abort the sync to put the vault back as it was before
  it.` (state `updating`: only abort is possible).

Backend: `Call::GitConflicts` rpc:1420, ops:1881; `GitResolve` rpc:1324,
ops:1799; `GitAbort` rpc:1337, ops:2044; `core/src/git/sync.rs` `resolve`
:1131, `abort_sync` :1205; types from :60.
Port: `src/lib/conflict-hunks.ts` (141; parse, decide, compose), labels and
`agentMergePrompt` in `src/lib/git-sync.ts`.
Tests: `vault-git-sync` "stops on a text conflict without pushing, and abort
puts the vault back", "resolves a text conflict by deciding its disputed place,
then makes the merge commit and pushes", "resolves a text conflict by taking
the remote side", "merges with the agent, whose resolution leaves the list, and
then finishes the sync". No e2e for title, property and deleted conflicts or
for the half-way state.

---

## 3. History tab of the open object

### git-10 History entries offer Preview and Restore (`desktop-history-panel`)

Scope: UI. Tab `History` of the right panel, loaded only while visible.

- First, when the object has uncommitted changes, an amber dot and
  `Uncommitted: edited, renamed`.
- Then the commits that changed the object, newest first: subject, and `who ·
  when · changes`; a rename adds `Old → New`. A click opens an entry; several
  may be open. An open entry shows the body, `Preview` (only for types that can
  be shown as a diff) and `Restore`. It shows no diff itself.
- At most 200: then `Showing the latest 200 commits.`
- Empty: `No commits have changed this note yet.` Without git: `This vault is
  not in git, so it keeps no history.`
- Reload when HEAD, the branch, ahead/behind or the change count changes.

Backend: `Call::GitLog` rpc:1366, ops:1198; `core/src/git/log.rs:196`.
`diffable`: `ObjectType::table()` `core/src/object.rs:130`.
Tests: `vault-git-history-info` "lists the commits of the open page; an opened
one offers Preview and Restore, no diff"; `vault-git-object-history` "offers
only Restore for an attachment".

### git-11 Preview shows the commit's change in the main area (`desktop-history-panel`)

Scope: UI. The diff view, shared with git-15 and git-18.

- Replaces the editor in the main area. Bar: `Changes in abc1234 · <subject>`
  and `Close diff`, which returns to the object. Opening any object closes it.
- Word diff of the whole text, monospace, wrapped: removed words struck, red
  `#dc2626` (dark theme `#f87171`), added words green `#16a34a` (dark
  `#4ade80`), both on a tinted ground.
- A heading per file when there is more than one: `tables/Tasks.csv` is
  `Tasks`, other files keep their name.
- No text change: `· no changes in the text` in the bar. A text over 256 KiB:
  `This file is too large to show its changes.`

Backend: `Call::GitObjectVersions` rpc:1384, ops:1240;
`core/src/git/show.rs:363`.
Port: `src/lib/word-diff.ts` (33 lines) uses `diffWordsWithSpace` of the
JavaScript package `diff`; Rust needs a word diff of its own.
Tests: `vault-git-history-info` "previews what a commit changed as a word diff
in the main area"; `vault-git-object-history` "previews a database commit as a
diff of the table it changed".

### git-12 Restore brings a version back as a new commit (`desktop-history-panel`)

Scope: UI.

- `Restore` (`Restoring…`): save the editor, refresh the status. If the object
  is clean, restore at once.
- If it has uncommitted changes, ask `Restore this version?`: `The note has
  uncommitted changes. Restoring abc1234 replaces them with the note as that
  commit left it, and commits it as a new commit. Committed history stays.`
  Buttons `Cancel`, `Replace and restore`. Cancel changes nothing.
- Then open the object again and refresh; the new commit is on top. Errors show
  in the entry.

Backend: `Call::GitRestore` rpc:1404, ops:1258.
Tests: `vault-git-history-info` "restores an older version as a new commit on
top", "asks before Restore replaces uncommitted changes; Cancel changes
nothing"; `vault-git-object-history` "restores a database with all its files as
a new commit".

---

## 4. Vault history view

### git-13 The toolbar opens the vault history (`vault-history-view`)

Scope: UI. Toolbar button `Vault history`, only in a git-backed vault; it
toggles and looks pressed while open. The view replaces the editor and its mode
switch. Bar: `Vault history` and `Close`. Opening an object closes the view.
The main area shows one thing, in this order: diff, vault history, trash,
attachment viewer, editor.

Port: `src/lib/HistoryButton.svelte` (60), `src/routes/+page.svelte:97`.
Tests: `vault-git-vault-history` "opens the vault history from the toolbar and
closes it".

### git-14 Uncommitted changes head the vault history (`vault-history-view`)

Scope: UI. Section `Uncommitted changes`: a row per object with its type label,
title (`(untitled)` when empty) and changes joined with ", " (`changed` when
none is named). Other vault files are `File`, path and change, with no buttons.
Empty: `No uncommitted changes.` The list follows the git status.

Buttons: `View diff` when the type is diffable, the object is not deleted, and
it was created or edited. `Discard changes` except when the object was both
created and trashed since the last commit.

Backend: `Call::GitStatus`. Port: rules in `src/lib/vault-history.ts` (146).
Tests: `vault-git-vault-history` "shows the diff of an uncommitted edit and
comes back to the history".

### git-15 View diff shows an object's uncommitted change (`vault-history-view`)

Scope: UI. `View diff` (`Opening…`) saves the editor, then opens the diff view
(git-11), titled `Uncommitted changes · <title>`: the last commit against the
files on disk. `Close diff` returns to the vault history as it was.

Backend: `Call::GitObjectVersions` without a commit; `object_changes`
`core/src/git/show.rs:412`. Port: `src/lib/stores.svelte.ts:1440-1496`.
Tests: as git-14.

### git-16 Discard changes puts an object back as committed (`vault-history-view`)

Scope: UI. Always asks: `Discard changes to “<title>”?`

| State | Text | Button |
|---|---|---|
| created | This note was created after the last commit. It will be moved to the trash, where it can be restored. | Move to trash |
| trashed or deleted | This note will come back as the last commit has it. Changes made to it since then will be lost. This cannot be undone. | Bring back |
| restored | The last commit has this note in the trash. It will be moved back there, and changes made to it since then will be lost. This cannot be undone. | Discard changes |
| other | The note will go back to the last commit. Its uncommitted changes will be lost. This cannot be undone. | Discard changes |

Save the editor first, then discard (`Discarding…`); this keeps a late save from
writing the text back. Makes no commit. Then reload the lists, the open object,
the status and the trash; if the open object left the vault, open the first
page. An error shows in the row.

Backend: `Call::GitDiscard` rpc:1395, ops:1376 (`revert_object` ops:1311).
Tests: `vault-git-vault-history` "discards an edit only after a yes, and makes
no commit", "discards a new object into the trash, and the trash restores it",
"brings a trashed object back when its changes are discarded".

### git-17 Commits are listed newest first (`vault-history-view`)

Scope: UI. Section `Commits`: subject (`(no message)` when empty) and `Author ·
when`, or `Author with agent X · when`. The tooltip is the short id and date.
50 at first; `Show more` adds 50, up to 1000. Empty: `No commits yet.` Reload
when HEAD, the branch or the limit changes.

When: `just now`, `N min ago`, `N h ago`, `yesterday`, `N days ago` (under 7),
then the date as `2026-12-30`.

Backend: `Call::GitLog`. Tests: `vault-git-vault-history` "lists commits newest
first and previews an object of an opened commit"; no e2e for `Show more`.

### git-18 An opened commit shows its objects (`vault-history-view`)

Scope: UI. A click opens a commit, one at a time: 10 characters of the id, the
body, and the objects it changed, with type, title and changes. The title is a
link when the object can still be opened. `Preview` for a diffable object that
was created or edited opens the diff view titled `<title> in abc1234 ·
<subject>`; closing it returns with the same commit open. No objects: `This
commit changed no vault objects.` No Restore here.

Backend: `Call::GitShow` rpc:1375, ops:1233; `Call::GitObjectVersions`.
Tests: as git-17.

---

## 5. Quit

### git-19 Secure Application Exit (`application-lifecycle`, delta)

Scope: UI, for the exit commit. Ctrl+Q and the close button open the same
dialog: `Quit Application?`, `Are you sure you want to quit?`, `Quit`,
`Cancel`. The list of temporary objects in it belongs to `temporary-objects`.

- `Quit`: save the editor, save the settings and window size, commit the open
  vault's changes if it is git-backed, then exit. No agent, no push, and no
  identity question.
- While it runs: `Committing the vault’s uncommitted changes…`, button
  `Quitting…`, and the dialog cannot be closed.
- Failure: title `Changes not committed`, `Cerbo could not commit the vault’s
  changes: <error>. They stay uncommitted in the vault.` Buttons `Cancel` and
  `Quit anyway`.
- No answer in time: title `Commit not confirmed`, `Cerbo could not confirm the
  commit of the vault’s changes: <error>. Cancel to see the vault’s git status
  before quitting.` Same buttons.

Backend: `Call::GitCommit` with trigger `exit` and `deadline_ms`. The budget is
only in `src-tauri/src/git_commit.rs:143` `exit_commit`: 10 s, 2 s of grace,
code `commit_unknown`.
Tests: `vault-git-exit` "shows the error and keeps running when the exit commit
fails and the person cancels", "commits the changes with Cerbo-Trigger: exit,
then quits".

---

## 6. Setup, clone and fetch

### git-20 Git setup in Vault info (`vault-git`)

Scope: UI. The git part of the Vault info dialog:

- Rows: Branch; Commits; Last commit (short id, subject, author, date); First
  commit (when there is more than one); Uncommitted; Remote (`N to push, N to
  pull`) and the URL; Repository (`submodule, <git dir>`) for a submodule.
- Without git: `This vault is not in git.` and `Enable git`. With `origin`:
  `Change`. Without: Remote `none` and `Add remote`.
- Each button opens a URL field with an HTTPS/SSH switch. The switch follows
  the typed URL; flipping it rewrites the URL (ssh to https drops the user and
  port). Placeholders `https://forge.example/you/notes.git` and
  `git@forge.example:you/notes.git`.
- Enter confirms, `Working…` while it runs, Esc leaves the field first and the
  dialog second. An error shows beside the field.

Backend: `cerbo_core::vault_stats::vault_stats` (`src-tauri/src/info.rs:81`).
Port: `src/lib/remote-url.ts` (76), `src/lib/vault-info.ts` (327).
Tests: `vault-git-setup` "enables git on a vault that is not in git", "sets the
switch from a pasted URL and rewrites the URL when flipped", "adds a remote,
shows it and syncs to it at once"; `vault-git-history-info` "shows the vault
path, objects and commit count".

### git-21 Set the remote (`vault-git`)

Scope: UI. `Add remote` or `Change remote` in Vault info. Label `Remote URL`,
hint `An https URL without a user name or token (Cerbo asks for credentials when
the remote needs them), or an SSH URL that signs in with your SSH key. The
vault syncs right away.` The app starts a sync (git-06) itself, and only when
the URL changed; the daemon call alone neither fetches nor pushes.

Backend: `Call::GitRemote` rpc:1356, ops:2074; `set_remote`
`core/src/git/remote.rs:42`; `check_remote_url` `core/src/git/mod.rs:977`.
Tests: `vault-git-setup` "adds a remote, ...". The CLI and Android scenarios are
out of scope.

### git-22 Enable git on an existing vault (`vault-git`, delta)

Scope: UI. `Enable git`, with `Remote URL (optional)` and the hint `Makes a git
repository in the vault folder and commits the vault. With a URL, the vault
syncs with it right away.` Asks for an identity first (git-05, "first commit").
An empty field means no remote. Afterwards the indicator and the history button
appear without a restart.

Backend: `Call::GitInit` rpc:1346, ops:2057; `core/src/git/init.rs:106`.
Tests: `vault-git-setup` "enables git on a vault that is not in git".

### git-23 Add a vault by cloning (`vault-git`)

Scope: UI. Dialog `Add vault from git`, from the vault menu.

- `Repository URL` with the switch of git-20; `Folder` (optional, `Choose…`)
  with `Leave empty to keep the vault in <storage>, as <slug>.cerbo`; `Name`,
  by default from the folder or the URL.
- Problems before cloning: `Enter the repository URL.`; `Remove the user name or
  token from the URL; Cerbo asks for credentials and keeps them in the system
  credential store.`; `Remove the password from the URL; Cerbo signs in with
  your SSH key.`; `The folder name must end in .cerbo.` A repository not named
  `<slug>.cerbo.git` only gets a warning.
- `Clone`. If the server wants credentials, the dialog itself shows the fields,
  with `Back` and `Sign in and clone`. SSH questions use the dialogs of git-30
  and git-31, with `... and clone`.
- Then the vault is in the list and open. A notice names what is missing: `N
  attachments were not downloaded; the next sync downloads them.`

Backend, in the app process: `clone_vault` `core/src/git/clone.rs:310`,
`clone_vault_to_storage` :338. The answer type and the credential prompt are
only in `src-tauri/src/git.rs:62-212`.
Port: also `src/lib/clone-vault.ts` (231).
Tests: `clone-vault` "clones a vault repository, registers it with its id and
opens it", "sets the switch from a pasted URL ...", "clones over SSH after
asking whether to trust the host".

### git-24 Clone progress (`vault-git`)

Scope: UI. While cloning, the dialog cannot be closed and shows the stage:
`Connecting…`, `Receiving…`, `Resolving…`, `Checking out…`, `Downloading
attachments…`, `Registering the vault…`. A spinner while the total is unknown,
else a bar with counts: `137 / 1370 objects · 1.2 MiB`, `deltas`, `files`;
attachments have no unit. The bar never goes back within a stage.

Backend: `ProgressSink` `core/src/git/progress.rs:51`; core sends every update.
The throttle (100 ms, and every change of stage) is only in
`src-tauri/src/clone_progress.rs` (121 lines).
Tests: `clone-vault` "shows a spinner, then a bar with counts, while it clones"
(slowed by `CERBO_TEST_CLONE_PROGRESS_DELAY_MS`).

### git-25 Cloning a repository that is not a vault (`vault-git`, delta)

Scope: UI. The refusal shows in the dialog, and the form stays filled. An empty
repository is a question: `The repository is empty. Cerbo can create a new vault
in <folder> with this repository as its remote. Nothing is committed until you
commit.` with `Back` and `Create vault`.

Backend: `CloneOptions.init_empty`, `CloneOutcome::EmptyRepository`
(`core/src/git/clone.rs`). Tests: `clone-vault` "asks before making a new vault
in an empty repository"; no e2e for the refusal.

### git-26 Cloning an old-layout vault (`vault-git`, delta)

Scope: UI. The clone is kept and registered; opening it shows the migration
dialog of `vault-layout-migration`. The next sync pushes the migration commit.

Backend: `CloneOptions.register_old_layout = true`. Tests: no desktop e2e;
`migration/migration-git` covers the migration.

### git-27 Cloning a vault that is already registered (`vault-git`, delta)

Scope: UI. The error, with the folder the vault is registered at, shows in the
dialog; the form stays filled. Core removes the clone.

Tests: `clone-vault` "refuses a second copy of the same vault, naming the folder
it is registered at".

### git-28 Uninitialised submodule (`vault-git`, delta)

Scope: UI. Check before opening a vault, after the migration check. Dialog
`Vault data not fetched`: `<name> is a submodule of a code project that was
cloned without its submodules, so its folder is empty. Fetch downloads this
vault only; the project itself is not changed.`, the path, `Project: <path>`.
Buttons `Cancel` (Esc) and `Fetch` (Enter), `Fetching…`. Errors show in the
dialog; sign-in as in git-29 to git-31. After it the vault opens by the id in
the fetched `cerbo.toml`. With attachments missing: `The vault was fetched, but
N attachments were not downloaded; the next sync downloads them.` Cancel leaves
the vault closed.

Backend: `Call::VaultFetch` rpc:913, `cerboid/src/server.rs:1205`;
`fetch_submodule` `core/src/git/init.rs:299`. The check is only in
`src-tauri/src/vault.rs:81-98` (over `layout::detect` and `git::detect`).
Port: `src/lib/vault-fetch.ts` (46), `src/lib/stores.svelte.ts:1020`.
Tests: `vault-git-submodule` "says the vault data is not fetched and offers to
fetch it", "Cancel fetches nothing and leaves the vault closed", "Fetch checks
out only that submodule and opens the vault".

---

## 7. Sign-in and credentials

Sync, fetch and clone share one loop: run; on a sign-in code ask the person; run
again with the answer; on cancel end with the first error. Port:
`src/lib/git-auth.ts` (165 lines). These dialogs open above any other.

### git-29 Asking for credentials (`vault-git-credentials`, delta)

Scope: UI, on `auth_required`. Title `Sign in to <host>` (`the remote` when
unknown), the remote URL without any user info, the server's message, and after
a refusal `The server refused that user name and token.` Fields `User name`
(remembered until the window closes) and `Personal access token` (masked). Note
`Stored in the system credential store once the sync works.` Button `Sign in and
sync` (or `fetch`); Esc cancels. Never log the token or keep it in app state
after the call.

Backend: `GitAuth` rpc:159; `person_credentials` ops:1728.
Tests: no e2e for the dialog; the daemon side is in
`cerboid/tests/git_sync_auth.rs`.

### git-30 Key passphrase (`vault-git-credentials`)

Scope: UI, on `ssh_passphrase_required` (data: key file, wrong or not). `Unlock
SSH key <name>`, `Key file` and its path, after a wrong one `That passphrase was
wrong.`, field `Passphrase` (masked), button `Unlock and sync` (or `clone`).
Hint: `Kept in memory until Cerbo's background service stops, never written to
disk. Loading the key into ssh-agent avoids this question.`

Note: core keeps passphrases in the memory of the process that asked
(`core/src/git/ssh.rs:139`). Clone runs in the app, so cerboid may ask once more
at the first sync, against the hint. This follows from the code and was not
tried. Cloning in the daemon would remove it.

Tests: `vault-git-setup` "asks for an encrypted key’s passphrase, again when it
was wrong".

### git-31 SSH host key check (`vault-git-credentials`)

Scope: UI, on `ssh_host_unknown`. `New SSH host <host>[:port]`: `Cerbo has not
connected to this server before. Check that the fingerprint matches the one your
forge publishes before you trust it.`, `<type> key fingerprint` and the value,
`Trusting it adds the key to ~/.ssh/known_hosts. If the key later changes, Cerbo
refuses to connect.` Buttons `Cancel` and `Trust and sync` (focused; or
`clone`). The answer carries the fingerprint shown. A changed or revoked key is
an error and is never asked about.

Backend: `check_host` `core/src/git/ssh.rs:309`, `add_host` :426.
Tests: `vault-git-setup` "asks once whether to trust a new host, showing its
fingerprint"; `clone-vault` "clones over SSH after asking ...".

### git-32 Forget credentials (`vault-git-credentials`, delta)

Scope: UI. `Git credentials`, from the `⋯` menu and command mode.

- Intro: `Tokens for git remotes live in the system credential store, one per
  host. Forget one to sign in again, for example with a new token; the next push
  or fetch asks for it.`
- A row per host: host, vault names, `Token stored` or `No token stored`,
  `Forget` (disabled when none). Field `Other host` (`forge.example`) with its
  own `Forget`.
- Notes: `No vault has a remote yet.`; `No credential store is available
  (<why>): tokens are used for one operation and not remembered.`; `The
  credential store could not be read: <why>`.
- After: `Forgot the credentials for <host>. The next push or fetch asks
  again.` or `No credentials were stored for <host>.`
- `Done`, Esc.

Backend, in the app process: `overview` `core/src/git/credentials.rs:668`,
`forget` :637, `os_store` :209.
Tests: `git-credentials` "opens from the ⋯ menu, explains the store and closes
with Escape"; nothing is forgotten in e2e.

---

## 8. Attachments without content

### git-33 Missing attachment content (`vault-git-lfs`, delta)

Scope: UI. An attachment whose file is still an LFS pointer is never shown as a
broken image:

- in a page, muted italic text in place of the image: `<name>: not downloaded`;
  a link to it is muted; tooltip `Not downloaded: its bytes are still on the LFS
  server; the next sync downloads it`;
- in the attachments list, a tag `not downloaded`, and Open is disabled with
  `Not downloaded yet: sync to download it`;
- opened itself: `<title> is not downloaded: its bytes are still on the LFS
  server; the next sync downloads it.`

After a sync that downloads it, the page shows the image without being opened
again.

Backend: `not_downloaded` in the object list (`core/src/vault.rs:42`), in
attachments (`core/src/object.rs:1220`); `attachment_not_downloaded` :1192.
Tests: `vault-git-lfs-offline` "shows as not downloaded after a merge while the
LFS server is unreachable", "is downloaded by the next successful sync, and the
page shows the image".

---

## 9. SHARED

Rust tests of these are in `core/tests/vault_git*.rs` and
`cerboid/tests/git_*.rs`. The last column says what cerbruno must take care of.

| Id | Requirement | Where | For cerbruno |
|---|---|---|---|
| git-34 | `vault-git` Git-backed vault (delta) | `core/src/git/mod.rs:371`, :412 | Hide every git control in a vault without git |
| git-35 | `vault-git` Detached HEAD is attached before work (delta) | `attach_head` `core/src/git/mod.rs:510`, `require_on_branch` :604 | Show `detached HEAD` and the refusal; opening may check files out, so read files after it |
| git-36 | `vault-git` Status in vault terms (delta) | `core/src/git/status.rs:404` | Show these words, compute nothing |
| git-37 | `vault-git` The status names HEAD | ops:1173 | Reload histories when `head` changes, not only the counts |
| git-38 | `vault-git` Git operations do not race vault writes (delta) | cerboid's write queue per vault | See the note below |
| git-39 | `vault-git` Fetches of one vault do not break each other | `core/src/git/fetch.rs:96` | Nothing |
| git-40 | `vault-git` Background fetch (delta) | `cerboid/src/fetch.rs`; `git.fetch_interval_minutes`, default 15, 0 off | Keep the vault open in the daemon; offline shows no error, only an older fetch age |
| git-41 | `vault-git` Restoring an object from a commit | ops:1258 | Through git-12 |
| git-42 | `vault-git` An object's versions around a commit | `core/src/git/show.rs:363` | Through git-11 and git-18 |
| git-43 | `vault-git` An object's uncommitted versions | `core/src/git/show.rs:412` | Through git-15 |
| git-44 | `vault-git` Discarding an object's uncommitted changes | ops:1376 | Through git-16 |
| git-45 | `vault-git` One vault, one repository (delta) | `core/src/git/mod.rs:371` | Show the refusal in git-22 |
| git-46 | `vault-git` Outer repository is left alone (delta) | `core/src/git/init.rs` | Never run git elsewhere |
| git-47 | `vault-git` Only vault data is committed (delta) | `core/src/git/mod.rs:645`, :622 | Do not count other files as changes |
| git-48 | `vault-git` Pushed history is kept (delta) | `core/src/git/push.rs:145` | Offer no force push |
| git-49 | `vault-git` Triple-level merge of Turtle files (delta) | `core/src/git/ttl_merge.rs:220` | Nothing |
| git-50 | `vault-git-credentials` HTTPS token authentication (delta) | `core/src/git/credentials.rs` | Through git-29 |
| git-51 | `vault-git-credentials` SSH key authentication | `key_plan` in `core/src/git/ssh.rs` | Nothing |
| git-52 | `vault-git-credentials` Token storage (delta) | `core/src/git/credentials.rs:209` | Write no token to settings or logs |
| git-53 | `vault-git-lfs` LFS transfer | `core/src/git/lfs.rs:499`, `core/src/git/push.rs:145`, :240 | Show the counts of git-06 |
| git-54 | `vault-git-lfs` Which files go to LFS (delta) | `core/src/git/lfs.rs:99` | Nothing |
| git-55 | `vault-git-lfs` gitattributes (delta) | `core/src/git/init.rs:61` | Nothing |
| git-56 | `vault-git-lfs` Compatible with git-lfs (delta) | `core/src/git/lfs.rs` | Nothing |
| git-57 | `vault-git-lfs` Attachments already in git history (delta) | `core/src/git/lfs.rs` | Nothing |
| git-58 | `vault-git-commit-message` Message layout (delta) | `core/src/git/message.rs` | Send only the body |
| git-59 | `vault-git-commit-message` Subject line (delta) | `core/src/git/message.rs:632` | Show it as it comes |
| git-60 | `vault-git-commit-message` Subject shortening (delta) | same | Nothing |
| git-61 | `vault-git-commit-message` Body (delta) | `sanitize_body` `core/src/git/message.rs:321` | Core cleans it again |
| git-62 | `vault-git-commit-message` Format and trigger trailers (delta) | `core/src/git/message.rs` | Trigger `exit` at quit |
| git-63 | `vault-git-commit-message` Object trailers (delta) | same | Do not show trailers |
| git-64 | `vault-git-commit-message` Object trailer fields (delta) | same | Nothing |
| git-65 | `vault-git-commit-message` Files outside objects (delta) | same | Nothing |
| git-66 | `vault-git-commit-message` Agent co-authors (delta) | same | `with agent X` in git-17 |
| git-67 | `vault-git-commit-message` Merge commit message (delta) | `core/src/git/message.rs:245` | Nothing |
| git-68 | `agent-vault-git` Agent writes are attributed (delta) | cerboid's agent journal | Nothing |
| git-69 | `vault-git-credentials` Credentials never reach agents (delta) | cerboid | Put no sign-in data in prompts or context |
| git-70 | `agent-vault-git` No credentials or raw git for agents (delta) | cerboid | As git-69 |
| git-71 | `agent-vault-git` Drafting a commit message (delta) | `core/src/git/show.rs` (`DraftRequest`, 64 KiB of diffs) | Through git-03 |

Note on git-38: the guarantee holds for writes that go through cerboid. The old
desktop editor writes with `cerbo_core::page::page_write` in its own process
(`src-tauri/src/page.rs:52`), outside that queue, and cerbruno's worker does the
same. cerbruno compares the file with the text it knew before it saves, which
catches most cases but does not make the save wait. To meet the scenario "Edit
during sync", cerbruno has to save through the daemon, or hold saves back while
its own git operation runs.

## 10. OUT

| Id | Requirement | Reason |
|---|---|---|
| git-72 | `agent-vault-git` Read tools (delta) | MCP |
| git-73 | `agent-vault-git` Commit tool (delta) | MCP |
| git-74 | `agent-vault-git` Sync tool (delta) | MCP |
| git-75 | `agent-vault-git` Resolve conflict tool (delta) | MCP |
| git-76 | `background-sync` Headless watching | CLI. Not implemented at all: neither `cli/src` nor the man page has `cerbo watch` |

## 11. In the code, in no spec read here

Every point is part of the id it names, so none has an id of its own.

- The status is read every 15 s, on focus and after saves (git-01).
- A late draft is offered with `Use the draft` (git-03), and a draft session is
  kept when the agent tried to use tools.
- `Commit not confirmed`, the uncertain end of the exit commit (git-19).
- A stopped sync is shown again when the vault opens, and the half-way state
  offers only abort (git-09).
- `Try again` and `Commit first…` on the cards (git-07).
- `Other host` in the credentials dialog (git-32); the user name is remembered
  for the window (git-29).
- Limits: 200 commits in the History tab (git-10), 1000 in the vault history
  (git-17).

## 12. Where the old app falls short of the specs

- git-02: the dialog does not list the changes.
- git-05: `Git name and email` is not in the menu.
- git-38: the editor's saves bypass the daemon's queue.
- git-76: not implemented.
- No e2e: the identity and HTTPS sign-in dialogs, Forget with a stored token,
  the desktop notification, `Show more`, title, property and deleted conflicts,
  the half-way sync, the refused clone. cerbruno should cover these too.

## 13. For the tests

`e2e/session.ts` and `vault-git-helpers.ts` hold what a cerbruno suite needs
again: a vault in its own repository, Cerbo's identity in a temporary
`git.toml`, a bare repository as `origin`, a second clone as another device, a
scripted fake agent, and `CERBO_TEST_FETCH_INTERVAL_MS`, `CERBO_SSH_DIR`,
`CERBO_TEST_CLONE_PROGRESS_DELAY_MS`. Opening a page may rewrite its
`dateModified`, so the old tests commit leftovers before a sync; cerbruno's
will meet the same. `cerbruno/tests/app.rs` already drives the app headless
through roles, clicks and typed text, and fits these screens once a daemon can
run beside it.
