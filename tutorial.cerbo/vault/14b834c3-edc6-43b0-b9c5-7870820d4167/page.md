# 5. Tips and Cheat Sheet

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

## Let the agent remember for you

Tell the [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) your conventions once ("pages are short, one topic each; always annotate places"), and ask it to **remember** them. It saves a [memory](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a) in the vault, and every later session starts with it. There is no need to repeat yourself in each chat.

Rough estimate: repeating the same 3–4 lines of instructions takes about 1 minute per chat. Over 137 chats a year that is more than **2 hours**, which one memory saves.

## Let queries do the browsing

Many people keep "index" pages up to date by hand, such as a list of every place visited. A **[view](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) with a [query node]{schema:DefinedTerm}** keeps that list current by itself.

Updating an index page by hand takes about 2 minutes per change. If that happens 137 times a year, it costs about **4.5 hours a year**. A query node takes about 5 minutes to set up once (or one request to the agent), so you save roughly **4.4 hours a year per index**.

## More tips

- Start agents at **Approve** ([permission level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f)). Move to **Auto** for routine jobs you trust.
- Give [context](cerbo:///3d8e7ab8-42cb-43ca-9ed5-bf785520b176) on purpose with `@page`, **Add to chat context** or a quoted selection. The agent already knows which page and view are open, so "this page" works.
- [Annotate](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) while you write, or ask the agent to. Typed mentions make notes findable forever.
- Use [folders](cerbo:///f4b2d001-939c-4446-877e-965e7003c504) for "where it lives" and views for "what I'm working on now".
- Enable [search by meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92) once. The agent and the sidebar both use it.
- Commit often ([Git Sync](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674)). A small commit is easier to read, and easier to roll back.

## Cheat sheet

| I want to… | Do this |
|------------|---------|
| Ask about my notes | Agent tab → type a question |
| Show the agent a page | `@` in the composer / **Add to chat context** |
| Comment on a passage | Select text → **Comment** |
| Review agent changes | [Approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8) cards / `cerbo approvals list` |
| Make the agent remember | "Remember that …" |
| Use my own agent, e.g. [Claude Code]{schema:SoftwareApplication} | `claude mcp add cerbo -- cerbo mcp --vault <name>` ([MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee)) |
| Make a page | `Ctrl+N` |
| Find a page by title | `Ctrl+P` |
| Find words inside pages | `Ctrl+P`, then start with `?` |
| See or undo an old version | **History** tab → **Preview** / **Restore** |
| Start a new vault in this folder | `cerbo init "My Notes"` → `my-notes.cerbo/` |
| Rename a vault and its folder | **Vault info** → pencil / `cerbo vault rename` |
| Link a page | `[Title](cerbo:///<uuid>)` |
| Tag a thing | `[Berlin]{schema:Place}` |
| See who links here | Right sidebar → [backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998) |
| Group pages for a task | Create a view |
| Lay ideas out on a board | **New canvas**, then `Ctrl+E` to edit |
| Keep an agent's long answer | **Save to Vault** on its bar |
| Take back an uncommitted change | **Vault history** → **Discard changes** |
| Undo a delete | Restore from [trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457) |
| Save history | `cerbo git commit -m "…"` |
| Ask a structured question | Ask the agent, or `Ctrl+Shift+E` (Advanced: [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6)) |