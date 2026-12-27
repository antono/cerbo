## MODIFIED Requirements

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
