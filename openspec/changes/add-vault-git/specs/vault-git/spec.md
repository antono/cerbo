# Spec Delta

## Purpose

Lets a vault live in a git repository: add it by cloning, record changes as commits, see when the remote has new work, and sync with it by fetching, merging and pushing. The same behaviour holds on desktop, in the CLI and on Android.

## ADDED Requirements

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

### Requirement: Add a vault by cloning
The user SHALL be able to add a vault by giving a repository URL and, optionally, a target folder that is missing or empty. Cerbo SHALL clone the repository into that folder, fetch the vault's LFS attachments, and register the vault with the id from `cerbo.toml`. Without a target folder the vault SHALL go into the vault storage, as defined by the `vault-storage` capability (change `add-vault-storage`, "Clone into storage"); the checks of this capability apply the same way.

#### Scenario: Clone a vault
- **WHEN** the user runs `cerbo vault clone https://forge.example/u/notes.git ~/notes`
- **THEN** `~/notes` SHALL hold the checked-out vault, registered with the id from `~/notes/cerbo.toml`

#### Scenario: Target folder not empty
- **WHEN** the target folder exists and is not empty
- **THEN** clone SHALL fail before contacting the remote and SHALL NOT change the folder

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

### Requirement: Agent drafts the commit message
When the user presses Commit in the desktop app, the dialog SHALL show the subject and trailers at once. Next to them it SHALL show a body that an agent drafts, which the user can edit. If no agent is available, or the draft does not arrive within 30 seconds, the dialog SHALL offer to commit without a body. A commit SHALL never wait on the agent without limit.

#### Scenario: Draft arrives
- **WHEN** the user presses Commit and an agent is configured
- **THEN** the dialog SHALL show the subject and trailers at once, and the body SHALL be filled in when the agent's draft arrives

#### Scenario: No agent
- **WHEN** the user presses Commit and no agent is available
- **THEN** the dialog SHALL show the subject and trailers, with an empty body the user can fill in or leave empty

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

### Requirement: Manual sync
Sync SHALL run only on request. It SHALL fetch `origin`, merge the remote branch into the local branch (fast-forward when possible), and push. If the push is rejected because the remote moved, sync SHALL fetch and merge once more before giving up. Sync SHALL refuse to start while there are uncommitted changes, and SHALL offer to commit them first.

#### Scenario: Fast-forward
- **WHEN** the local branch has no commits that the remote lacks, and the user syncs
- **THEN** the local branch SHALL fast-forward to the remote head and nothing SHALL be pushed

#### Scenario: Both sides have commits
- **WHEN** both sides have new commits that merge cleanly, and the user syncs
- **THEN** a merge commit SHALL be made in the commit message format and pushed

#### Scenario: Uncommitted changes
- **WHEN** sync is requested while status reports changes
- **THEN** sync SHALL NOT fetch or merge, and SHALL offer to commit first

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

### Requirement: Conflicts stop sync
If a merge leaves conflicts, sync SHALL stop before committing or pushing and SHALL list the conflicted objects by title and conflict kind (text, title, other property, deleted on one side). The user SHALL be able to resolve each conflict by taking one side, editing the result, or asking an agent. The merge commit SHALL be made only when every conflict is resolved, and sync SHALL then push. Aborting SHALL restore the vault to its state before sync.

#### Scenario: Text conflict
- **WHEN** both sides changed the same lines of `page.md` in page `Berlin trip` and the user syncs
- **THEN** sync SHALL stop, list `Berlin trip` with a text conflict, and SHALL NOT push

#### Scenario: Abort
- **WHEN** the user aborts a sync that stopped on conflicts
- **THEN** the working tree and local branch SHALL be exactly as they were before sync started

#### Scenario: Trashed on one side, edited on the other
- **WHEN** a page was trashed on one side and edited on the other
- **THEN** sync SHALL report a deleted-on-one-side conflict, offering to keep the edited page or to trash it

### Requirement: Git operations do not race vault writes
Git operations that change the working tree or the branch SHALL NOT run at the same time as page writes in the same vault. A write requested during such an operation SHALL wait until the operation ends.

#### Scenario: Edit during sync
- **WHEN** an agent writes a page while a sync is merging
- **THEN** the write SHALL be applied after the merge finishes and SHALL NOT be lost or committed into the merge commit
