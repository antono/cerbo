# agent-vault-git Specification

## Purpose

Gives an agent the git tools it needs to see what changed, read history, commit with a message it writes, sync, and resolve merge conflicts. Each tool is gated by the vault's agent permission (`read`, `auto`, `approve`), the same way page writes are.

## Requirements

### Requirement: Read tools
In a git-backed vault, an agent at any permission level SHALL have these tools:
- `git_status`: uncommitted changes in vault terms; commits ahead of and behind the remote; time of the last fetch.
- `git_log`: commits with subject, body and parsed `Cerbo-*` trailers, optionally limited to one object uuid.
- `git_show`: one commit's objects, with the text diff of each changed `page.md` labelled by page title.

#### Scenario: History of a page
- **WHEN** an agent calls `git_log` with the uuid of page `Berlin trip`
- **THEN** the result SHALL list only commits whose trailers name that uuid, newest first, each with its subject and that object's changes

#### Scenario: Not git-backed
- **WHEN** the vault is not git-backed
- **THEN** no git tool SHALL be offered to the agent

### Requirement: Commit tool
An agent with `auto` or `approve` permission SHALL have `git_commit(body)`. It SHALL commit all uncommitted changes with the subject and trailers Cerbo builds and the body the agent gives, with `Cerbo-Trigger: agent`. Under `auto` it SHALL run at once. Under `approve` it SHALL wait for an approval that shows the full message and the list of objects.

#### Scenario: Auto commit
- **WHEN** an agent at `auto` calls `git_commit` with a body
- **THEN** a commit SHALL be made at once, and the tool result SHALL give its id and subject

#### Scenario: Read permission
- **WHEN** an agent at `read` calls `git_commit`
- **THEN** the call SHALL fail with a permission error and no commit SHALL be made

### Requirement: Sync tool
An agent with `auto` or `approve` permission SHALL have `git_sync`. It runs the manual sync, including push. Under `auto` it SHALL run, push included, without asking. Under `approve` it SHALL ask once before pushing, showing the commits that would be pushed. If sync stops on conflicts, the result SHALL list them for the agent to resolve.

#### Scenario: Auto sync pushes
- **WHEN** an agent at `auto` calls `git_sync` and the merge is clean
- **THEN** the merge (if any) and the push SHALL happen without an approval request

#### Scenario: Approve sync
- **WHEN** an agent at `approve` calls `git_sync`
- **THEN** an approval SHALL list the commits to push, and nothing SHALL be pushed until it is approved

#### Scenario: Conflicts reported to the agent
- **WHEN** an agent's sync stops on a text conflict in page `Berlin trip`
- **THEN** the tool result SHALL name the page, the conflict kind, and the base, local and remote texts

### Requirement: Resolve conflict tool
An agent with `auto` or `approve` permission SHALL have `git_resolve(object, resolution)`. A resolution is `ours`, `theirs`, or full new content. Under `approve`, each resolution SHALL wait for an approval that shows the diff against both sides. The resolution SHALL be recorded as resolved by that agent.

#### Scenario: Agent merges both texts
- **WHEN** an agent at `approve` resolves a text conflict with new content and the user approves
- **THEN** the page SHALL hold that content, and the merge commit SHALL carry `Cerbo-Resolved: <uuid> text edited by <agent>`

### Requirement: Drafting a commit message
When the desktop Commit dialog asks for a draft, Cerbo SHALL send an agent the subject, the `Cerbo-Object` trailers, and the text diff of each changed page. Diffs SHALL be cut to 64 KiB in total, with a note naming the pages that were left out. The agent SHALL return only a body. Drafting SHALL NOT commit and SHALL NOT need write permission.

#### Scenario: Large change
- **WHEN** 137 pages changed and their diffs exceed 64 KiB
- **THEN** the draft request SHALL hold diffs up to 64 KiB plus a note listing the remaining pages by title

### Requirement: Agent writes are attributed
Cerbo SHALL record which agent wrote to which object since the last commit, so commits can mark those objects with `by <agent>` and add a `Co-authored-by` trailer. The record SHALL survive a cerboid restart, SHALL be kept outside the vault, and SHALL be cleared for an object once that object is committed.

#### Scenario: Restart before commit
- **WHEN** agent `claude` edits page `Berlin trip`, cerboid restarts, and the user then commits
- **THEN** the commit SHALL mark `Berlin trip` as `by claude`

### Requirement: No credentials or raw git for agents
Git tools SHALL run in cerboid's process, with credentials the agent never sees. No tool SHALL take a remote URL, refspec, branch name or force flag from the agent. Agents SHALL NOT be able to change the remote, switch branches, reset or rewrite history through Cerbo's tools.

#### Scenario: Agent asks to push elsewhere
- **WHEN** an agent tries to call `git_sync` with a remote URL argument
- **THEN** the call SHALL be rejected as an invalid argument and nothing SHALL be fetched or pushed
