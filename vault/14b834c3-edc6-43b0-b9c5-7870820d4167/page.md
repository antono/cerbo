# 5. Tips and Cheat Sheet

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

## Let the agent remember for you

Tell the agent your conventions once ("pages are short, one topic each; always annotate places"), and ask it to **remember** them. It saves a memory in the vault, and every later session starts with it. There is no need to repeat yourself in each chat.

Rough estimate: repeating the same 3–4 lines of instructions takes about 1 minute per chat. Over 137 chats a year that is more than **2 hours**, which one memory saves.

## Let queries do the browsing

Many people keep "index" pages up to date by hand, such as a list of every place visited. A **view with a query node** keeps that list current by itself.

Updating an index page by hand takes about 2 minutes per change. If that happens 137 times a year, it costs about **4.5 hours a year**. A query node takes about 5 minutes to set up once (or one request to the agent), so you save roughly **4.4 hours a year per index**.

## More tips

- Start agents at **Approve**. Move to **Auto** for routine jobs you trust.
- Give context on purpose with `@page`, **Add to chat context** or a quoted selection. The open page is not sent on its own.
- Annotate while you write, or ask the agent to. Typed mentions make notes findable forever.
- Use folders for "where it lives" and views for "what I'm working on now".
- Enable semantic search once. The agent and the sidebar both use it.
- Commit often. A small commit is easier to read, and easier to roll back.

## Cheat sheet

| I want to… | Do this |
|------------|---------|
| Ask about my notes | Agent tab → type a question |
| Show the agent a page | `@` in the composer / **Add to chat context** |
| Comment on a passage | Select text → **Comment** |
| Review agent changes | Approval cards / `cerbo approvals list` |
| Make the agent remember | "Remember that …" |
| Use my own agent | `claude mcp add cerbo -- cerbo mcp --vault <name>` |
| Make a page | `Ctrl+N` |
| Find a page by title | `Ctrl+P` |
| Link a page | `[Title](cerbo:///<uuid>)` |
| Tag a thing | `[Berlin]{schema:Place}` |
| See who links here | Right sidebar → backlinks |
| Group pages for a task | Create a view |
| Undo a delete | Restore from trash |
| Save history | `cerbo git commit -m "…"` |
| Ask a structured question | Ask the agent, or `Ctrl+Shift+E` (Advanced: SPARQL) |
