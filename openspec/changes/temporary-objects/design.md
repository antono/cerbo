# Design

## Context

See proposal.md for the motivation. What shapes the approach:

- An object is a folder `vault/<uuid>/` with `meta.ttl` and its type's files (`core/src/layout.rs`, `core/src/object.rs`). Git commits whatever `layout::is_vault_data` accepts; the index and the watcher scan only `vault/`.
- Each vault has a cache directory outside the vault (`core/src/paths.rs` `cache_dir`), which already holds the index and the git journal.
- The agent's create tools (`cerboid/src/mcp/mod.rs`) forward a `Call::*Create` to the daemon. The window learns of changes through `Event::PageChanged` and has no "open this object" request from the agent.
- The quit prompt is `src/lib/ExitConfirmation.svelte` (`Ctrl+Q` and the toolbar close button). Android has no quit prompt and the OS kills the app.
- The MCP server instructions are the one text that reaches every agent (Agilo, Claude, Codex); ACP agents get no system prompt from Cerbo.

## Goals / Non-Goals

**Goals:**

- A temporary object is a real object in every way but its place on disk, so editors, viewers and the agent's read / update / edit tools need no second implementation.
- Nothing in git, sync, index or search has to learn to skip something: temporary objects are simply not where those look.
- Saving keeps the UUID, so links written before the save stay valid.

**Non-Goals:**

- A second kind of storage (in memory, in a database), or a second implementation of the object operations.
- Any change to the commit rules or to `.gitignore`.
- Temporary views, memories, attachments; an agent tool to save; headless use (see proposal.md, Non-goals).

## Decisions

### 1. A store in the cache directory, shaped like a vault

A vault's temporary objects live in `<cache>/temporary/<vault-id>/vault/<uuid>/`, with the same files as a vault object. The store's root has a `vault/` folder but no `cerbo.toml`.

```
<vault>/                          <cache>/temporary/<vault-id>/
  cerbo.toml                        (no cerbo.toml)
  vault/<uuid>/   <-- Save ---      vault/<uuid>/
    meta.ttl                          meta.ttl
    page.md                           page.md
  trash/
```

```mermaid
flowchart LR
  A[agent: page_create temporary=true] --> D[cerboid]
  D --> T[(cache/temporary/vault-id/vault/uuid)]
  D -- Event::TemporaryChanged created --> W[window]
  W -- opens --> M[main area + bar]
  M -- Save to Vault --> D
  D -- move folder --> V[(vault/uuid)]
  W -- quit / start --> C[Call::TemporaryClear]
  C --> T
```

Why this shape: every object function in core takes a context whose `config_dir` is a root with `vault/` in it. Given the store's root, the same functions create, read and change temporary objects with no change of their own, and because the root is not a vault (no `cerbo.toml`) the index sync and the guide files do nothing there. Git, Syncthing and the watcher never see the cache directory, so "never committed, never indexed" holds without a filter anywhere.

Alternatives: `<vault>/temp/` with a `.gitignore` line (the person chose against it: it shows up in the vault's folder and in Syncthing); the daemon's memory (every editor and tool reads files, so each would need a second path); a resolver inside core's `object_path` (about 187 call sites reach an object's folder, many of them enumerations that must not see temporary objects).

### 2. The daemon picks the store by UUID

`VaultHandle::temporary()` gives a second handle for the store: the vault's id, the store's root as its context, its own write queue, no watcher and no fetch timer. Before a call goes to the vault's read or write path, the daemon (`begin_temporary` in `cerboid/src/server.rs`) sends it to that handle when it is a create with `temporary: true` or when the object it names by UUID is in the store. The ordinary operations then run unchanged, and the answer gains `temporary: true`.

That path does none of what belongs to the vault: no permission level, no approval, no agent change log, no commit journal. Everything that enumerates (`*_list`, search, backlinks, SPARQL, git) keeps its vault handle and so never sees the store. `page_delete` of a temporary object deletes it at once; `page_add_link` from one is refused.

A UUID is never in both places: a save moves the folder.

Alternative: a separate set of `temporary_*` MCP tools. That doubles the tool list and breaks `<object>_<verb>` naming; a flag on create is enough because the UUID then tells the two apart.

### 3. `temporary` on three create tools

`page_create`, `database_create` and `canvas_create` gain `temporary`; so do `Call::PageCreate`, `DatabaseCreate` and `CanvasCreate`. `memory_create`, `view_create` and `ontology_create` take the parameter only to refuse `temporary: true` with a message, so the agent learns why. An ontology cannot be temporary: it is known by a prefix registered in the vault's `cerbo.toml`.

The daemon counts the subscribed connections of the app (`ClientKind::App`). With none, a temporary create fails with "no Cerbo window is open to show a temporary object, so none was made: answer in text, or create a vault object if the person asked to keep it".

The write tools are only offered to an agent when the vault's permission lets it write, so in a `read` vault the agent has no `page_create` and makes no temporary object.

### 4. The window opens it from an event

A new event, `Event::TemporaryChanged { vault, object, change }` with `change` one of `created`, `changed`, `saved`, `removed`, is sent by the daemon itself (the file watcher does not watch the store). On `created` for the open vault the window adds the object to its temporary list and opens it through the usual open path, which already saves pending edits and records navigation history. No agent-to-window request type is needed.

A temporary object of a vault that is not open is only added to that vault's list; it shows when the person switches to the vault.

A temporary object an agent makes or changes in a session also gets the feed's "changed" row, as a vault object does, without a diff.

### 5. New daemon calls

| Call | Does |
|---|---|
| `TemporaryList { vault }` | UUID, title, type of each temporary object, oldest first |
| `TemporarySave { vault, object }` | moves the folder into `vault/`, indexes it, emits `saved`; the watcher then announces the new vault object |
| `TemporaryDiscard { vault, object }` | deletes the folder, emits `removed` |
| `TemporaryClear {}` | deletes every vault's store |

These are daemon protocol calls (`Call::*`), not MCP tools, so the `<object>_<verb>` rule does not apply and no MCP tool is added. Agent connections may not make them.

`TemporarySave` runs on the vault's write queue. It uses a rename, and falls back to copy-then-rename when the cache and the vault are on different filesystems: the copy goes to `vault/<uuid>.saving/` first and is renamed into place, so a crash never leaves half an object in `vault/`.

The protocol version goes to 23: an older daemon would ignore `temporary` and write the report into the vault.

### 6. Cleared by the window, at exit and at start

The desktop app deletes every vault's store itself (`cerbo_core::temporary::clear` on the cache directory it shares with the daemon) in its exit path (`app_exit`, after the exit commit) and once at start, before the window lists anything; it does not need the daemon for it, so a daemon that is down or being replaced cannot leave a report behind. `TemporaryClear` does the same for a client that has no cache directory of its own. The daemon does not clear on its own start or stop: it outlives the window and restarts under it (`restart-stale-daemon`), and a restart in the middle of a chat must not delete the report on screen.

What is deleted this way, or discarded, is remembered by UUID in `<cache>/temporary-gone` (the newest 1000), so a `cerbo:` link to it can say "this temporary object is gone" in a later run instead of "nothing has this id".

A close through the window manager bypasses the quit prompt today; those leftovers go at the next start. Android has no exit path at all, so start-time clearing is what makes "gone after a restart" true there.

### 7. Marking in the UI

- The bar and the background go on `.editor-wrap` in `src/routes/+page.svelte`, which wraps the page editor, every viewer and the diff, so each object kind gets them without changes of its own. The bar follows `MoveOfferBar.svelte`.
- One new token pair in `src/app.css` (`--temporary-bg`, light and dark) mapped in `@theme inline`; a catalog entry shows the bar and the background in both themes.
- The sidebar section is its own small component above `PageList.svelte`, fed by the temporary list in the store; rows reuse the tree's row look and the object-kind icons.
- The quit dialog (`ExitConfirmation.svelte`) gets the list in its `ask` step. It asks `TemporaryList` for every registered vault when it opens. A saved row stays, marked "Saved", so the person sees what they kept.

### 8. Where the agent's instruction lives

One short paragraph in `INSTRUCTIONS` (`cerboid/src/mcp/mod.rs`), the rule and an example in `guide/usage.md`, and the `temporary` flag in `guide/management.md`; the skills in `.agents/skills/cerbo-mcp-*` are regenerated from the guides. `AGENTS_BLOCK` is not changed: it would rewrite every vault's `AGENTS.md` for a rule that the MCP instructions already deliver.

The open-object note of `agent-sees-open-object` adds the word "temporary" for such an object, so the agent does not try to find it in the vault.

## Risks / Trade-offs

- [An operation run on the store behaves differently from the vault, since the store is not a vault] → that is wanted for the index and the guide files; core and daemon tests create, read and change a temporary object of each of the three types.
- [A vault page links to a temporary object, which then disappears] → the link behaves as any dead link, with the "temporary object is gone" message; backlinks never included it.
- [A crash between `TemporaryClear` at start and a slow daemon start] → clearing is idempotent and runs before the first `TemporaryList`.
- [The report opens while the person is typing elsewhere] → the person chose "opens at once"; the open path saves first and Back returns to the page.
- [Save across filesystems is not atomic] → copy into `vault/<uuid>.saving/`, then rename; the temporary folder is deleted only after the rename.
- [External MCP clients (not started by Cerbo) create temporary objects while a window is open] → allowed: the window shows them the same way.

## Migration Plan

No data to migrate. The protocol version changes, so the app and the daemon are replaced together, as with every protocol change (`restart-stale-daemon`).

## Open Questions

- The exact wording of the bar and of the quit dialog's line, to settle in the catalog.
- The background colours for the two themes, to settle in the catalog.

No new technology or dependency is introduced, so there are no external sources to cite.
