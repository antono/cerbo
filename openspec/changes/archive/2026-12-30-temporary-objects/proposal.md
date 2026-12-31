# Proposal

## Why

A detailed answer from the agent (a report, a comparison table, a diagram) does not fit the chat panel: it is narrow, and its text cannot be edited or kept. Today the agent's only other choice is to write a real object into the vault, which then gets indexed, committed and synced although the person never asked to keep it.

## What Changes

- An object can be **temporary**: it is shown and edited in the main area like any object, but it is stored outside the vault and is not part of it.
- The agent creates one by passing `temporary: true` to `page_create`, `database_create` or `canvas_create`. The other tools (`*_read`, `*_update`, `*_edit`) work on it by UUID as on any object.
- A temporary object opens in the main area as soon as it is created. It has a different background and a bar on top that says it is temporary and will be gone when Cerbo closes, with **Save to Vault** and **Discard**.
- The sidebar shows a "Temporary" section above the tree while there are temporary objects.
- **Save to Vault** moves the object into the vault under the same UUID; from then on it is an ordinary object.
- Temporary objects are never indexed, searched, listed, committed or synced.
- They are deleted when the app quits, and leftovers are deleted when it starts.
- The quit dialog lists the temporary objects that were not saved, each with its own **Save to Vault** button.
- The agent is told (MCP server instructions, `usage` and `management` guides, the skills made from them): when an answer is a detailed report, pick the Cerbo object type that fits it, create it as temporary, and answer in the chat with a short summary and a link.

## Non-goals

- Temporary views, memories, ontologies and attachments: `temporary` is refused for them. An ontology is known by a prefix registered in the vault's `cerbo.toml`, so it cannot live outside the vault.
- A tool for the agent to save a temporary object to the vault: only the person saves.
- Temporary objects without a window: a headless run and a daemon with no window connected refuse `temporary: true`.
- Keeping temporary objects over a restart, or sharing them between devices.
- A quit prompt on Android (there is none today); leftovers are deleted at the next start.
- Trash, history and backlinks for temporary objects.

## Capabilities

### New Capabilities

- `temporary-objects`: objects that live outside the vault until saved: how the agent creates them, how they are shown, saved, discarded and cleaned up, and what leaves them out (index, search, git).

### Modified Capabilities

- `application-lifecycle`: the quit dialog lists unsaved temporary objects with a "Save to Vault" button each.

## Impact

- `core`: a temporary object store in the cache directory (`core/src/temporary.rs`); `Call`/`Event` additions and protocol 23 in `core/src/rpc/mod.rs`.
- `cerboid`: `temporary` parameter on three create tools (`cerboid/src/mcp/mod.rs`), ops for list / save / discard / clear, MCP instructions and guide texts, regenerated skills.
- `src-tauri`: commands for list / save / discard / clear; clear at start and at exit.
- `src`: bar and background in the main area, "Temporary" sidebar section, quit dialog list, new colour token in `src/app.css`, catalog entry.
- `tutorial.cerbo/AGENTS.md` and the man page only if the guide text they carry changes; no CLI command is added.
- e2e: desktop and phone specs for the bar, the sidebar section and the quit dialog.
