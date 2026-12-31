# 3. AI Agents and MCP

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b), [MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee), [Memory](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a), [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f), [Approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8), [Sandbox](cerbo:///50cc0e34-e932-4b2f-bdd0-a7129fb8fbac), [Host Access](cerbo:///5728a52a-ad1d-4501-ab94-03d349e0eac2), [Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7)

[2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef) shows the Agent tab of the desktop app. This page explains what happens underneath, and how to connect **your own** [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) ([Claude Code]{schema:SoftwareApplication}, [OpenCode]{schema:SoftwareApplication}, [Codex]{schema:SoftwareApplication}, or any MCP client) to the same vault.

Every agent works on the vault through **[MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee)**, the [Model Context Protocol]{schema:DefinedTerm}.

> **In plain words:** MCP is a standard "plug" between AI assistants and programs. [Cerbo]{schema:SoftwareApplication} provides the socket (`cerbo mcp`), and the agent plugs into it. The agent never touches your files directly. It asks Cerbo, and Cerbo checks every request against the rules you set.

```mermaid
flowchart LR
    A[Agent: Agent tab / Claude Code / OpenCode / Agilo] -- MCP tools --> B[cerbo mcp]
    B --> C[cerboid daemon]
    C -- checks level --> D{read / approve / auto}
    D -- approve --> E[You: approval cards / cerbo approvals]
    E --> F[(Vault)]
    D -- auto --> F
    C --> G[agent change log]
```

---

## 1. A memory layer for agents

An agent connected to Cerbo doesn't start from zero each time:

- **[Memories](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a).** The agent saves what it learns as Memory objects in the vault (folder `Agent memory`). There are four kinds: `user` (about you), `feedback` (how you like things done), `project` and `reference`. Every new session starts with the list of memories, so the agent knows them from the first message. You can read, edit or delete memories like any page.
- **Guides.** The `guide` tool teaches the agent how to work with the vault, with the topics `usage`, `management`, `ontology` and `memory`.
- **The whole graph.** [Search by meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92), [SPARQL](cerbo:///5f7646e1-2d97-4372-a32f-95524627aea6), [backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998) and typed [annotations](cerbo:///04b567d3-b3ab-4f91-b257-77700c0b4a5d) let the agent find what you wrote exactly, instead of re-reading everything.
- **Links in replies.** The agent writes every page it names as a [link](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7), `cerbo://<vault-id>/<uuid>`, so you can click straight from the chat to the note, even from a terminal or another app: the desktop app opens `cerbo:` links on Linux.

---

## 2. Connect your own agent

`cerbo mcp` runs an MCP server for **one** [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42). A page of any other vault is reported as not found.

```bash
cerbo mcp --vault <NAME|ID|PATH> [--name <agent-name>]
```

The vault must be registered (`cerbo vault list`). `--name` sets the name shown in the change log and in approval requests. If the Cerbo [daemon]{schema:DefinedTerm} is not running, `cerbo mcp` starts it.

**Claude Code:**

```bash
claude mcp add cerbo -- cerbo mcp --vault Notes
```

**OpenCode** (`opencode.json`):

```json
{ "mcp": { "cerbo": { "type": "local", "command": ["cerbo", "mcp", "--vault", "Notes"] } } }
```

Any other MCP client works the same way: it runs `cerbo mcp --vault <vault>` as a stdio server.

> An agent with shell access can also call the `cerbo` CLI directly, for example `cerbo search`, `cerbo sparql` or `cerbo page read`. MCP is the recommended way, because it goes through permission levels and approvals.

---

## 3. Permission levels

The **[level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f)** is set per vault, and only by you: in the Agent tab's settings or with the CLI. An agent has no tool to read or change it, so it can't raise its own access.

```bash
cerbo vault agent Notes          # print the level
cerbo vault agent Notes read     # default: the agent can only read
cerbo vault agent Notes approve  # each change waits for your answer
cerbo vault agent Notes auto     # changes apply at once and are logged
```

| Level | Write tools offered? | What happens on a change |
|-------|----------------------|--------------------------|
| `read` | no | Refused; the vault stays unchanged. |
| `approve` | yes | Waits until you answer. |
| `auto` | yes | Applies at once and is written to the change log. |

At every level, **deleting moves a page to the [trash](cerbo:///ccf5b563-0b29-4989-8822-a20d87165457)**, so even `auto` can't destroy a page.

---

## 4. Approvals

[Approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8) requests wait in one queue that the desktop app (as cards in the Agent tab) and the CLI both see:

```bash
cerbo approvals list                   # pending requests, with a diff for edits
cerbo approvals approve <ID>
cerbo approvals reject  <ID>
cerbo approvals log Notes --limit 137  # what agents changed, newest last
```

- A request nobody answers within **10 minutes** counts as rejected. Change this with `approval_timeout_secs` in `agents.toml`.
- An approved edit is applied only if the page is still as the agent read it (`base_version`). If you changed it in the meantime, the edit is refused and the agent reads the page again.
- Lowering the level while a request waits makes it fail when approved.

---

## 5. The agent's tools

**Always available (read):**

| Tool | Purpose |
|------|---------|
| `guide` | How to work with the vault |
| `page_list`, `page_read` | Browse and read pages |
| `search_hybrid`, `search_text`, `search_semantic` | Find by words and meaning together, by exact words, or by meaning only |
| `sparql_query` | Structured questions over the graph |
| `page_backlinks`, `page_links` | Follow links both ways |
| `ontology_list`, `ontology_read` | Which annotation types exist |
| `view_list`, `view_read`, `database_list`, `database_read`, `canvas_list`, `canvas_read` | Views, databases and canvases |
| `memory_list`, `memory_read` | What the agent remembers |
| `attachment_list`, `attachment_read` | Files kept in the vault |
| `trash_list`, `index_status` | Housekeeping |

**Only in `approve` or `auto` (write):**

| Tool | Purpose |
|------|---------|
| `page_create`, `page_update`, `page_rename`, `page_move`, `page_add_link` | Edit pages |
| `page_delete`, `page_restore` | Trash and restore |
| `view_create`, `view_update`, `view_delete` | [Views](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) |
| `database_create`, `database_edit` | [Databases](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) |
| `canvas_create`, `canvas_edit` | [Canvases](cerbo:///94c100d6-d700-4c79-a7e2-49408f64db24): boards of cards and arrows |
| `ontology_create`, `ontology_add_type` | Your own [vocabulary](cerbo:///ac3bf1f3-0282-4959-9364-898cdc283c8e) and types |
| `ontology_import` | Fetch an ontology from the web. Waits for you in `approve`; applies at once in `auto` |
| `index_rebuild` | Rebuild the index |
| `memory_create`, `memory_update`, `memory_delete` | Memories. These never wait for approval. |
| `host_list`, `host_read`, `host_write` | Files outside the vault, only when host access is on |

`page_create`, `database_create` and `canvas_create` take `temporary: true`: the object opens in the app but stays outside the vault until you save it (see [2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef)).

Every tool is named *object first, then verb*: `page_read`, `memory_update`, `view_list`. `read` returns a `version`, and `update` takes it back as `base_version`, so an agent never overwrites a change it hasn't seen.

**In a Git vault ([Git Sync](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674)):** `git_status`, `git_log` and `git_show` at every level, plus `git_commit`, `git_sync` and `git_resolve`. ⚠️ In `auto`, `git_sync` **pushes without asking**; in `approve`, the push waits for you. The agent never sees your [Git]{schema:SoftwareApplication} credentials and can't rewrite history.

---

## 6. Files outside the vault

By default an agent can't touch anything outside the vault. [Host access](cerbo:///5728a52a-ad1d-4501-ab94-03d349e0eac2) is a separate switch:

```bash
cerbo vault agent Notes host on
cerbo vault agent Notes host-path add ~/Documents/inbox          # read without asking
cerbo vault agent Notes host-path add ~/Projects/out --write     # read and write without asking
cerbo vault agent Notes host off
```

In the desktop app the same switch and list are in the Agent tab's settings: one row per path, with a **Write** switch (turning it on asks you first) and a button to remove it. Any path that isn't on the list asks you every time, even in `auto`. `~/.ssh`, `~/.gnupg`, `~/.aws`, Cerbo's own files and other vaults are never reachable. ⚠️ Keep the list narrow.

---

## 7. Headless agents and Agilo

The Agent tab runs its agents through the Cerbo daemon. You can do the same from a script:

```bash
cerbo agent run --vault Notes "Summarize today's inbox page"
cerbo agent run --vault Notes --agent claude --timeout 600 --json "Tidy the Reading list page"
cerbo agent list
cerbo agent stop 4f2c
```

- `--agent`: `opencode` (default), `claude` (through `claude-agent-acp`), `codex` (through `codex-acp`), `antigravity` (through `agy acp`) or `agilo`.
- Agents run in a **[sandbox](cerbo:///50cc0e34-e932-4b2f-bdd0-a7129fb8fbac)** built with [bubblewrap]{schema:SoftwareApplication}. The vault is read-only inside it, so the agent can change the vault only through MCP and your level.
- Exit codes: `0` OK, `1` failure, `3` something was rejected, `4` timeout.

**[Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7)**, the built-in agent, works with any [OpenAI]{schema:Organization}-compatible API, including a local [Ollama]{schema:SoftwareApplication} or [llama.cpp]{schema:SoftwareApplication} server. It reads the vault's `AGENTS.md` into its instructions, along with its `SOUL.md` (its values and how it works with you; a `SOUL.md` in the vault replaces it) and the facts of the session: model, context window, tokens spent and date. Agilo is also the agent of the Android app.

```bash
echo "$OPENAI_API_KEY" | cerbo agent agilo --base-url https://api.openai.com/v1 \
  --model gpt-4.1-mini --api-key-stdin
```

---

## 8. Good first prompts

- "Remember that I prefer short pages with one topic each."
- "Find every note that mentions a place and make a view called *Places*."
- "Read the Index and suggest which pages are missing."
- "Annotate the people and organizations on this page with [schema.org]{schema:DefinedTermSet} types."
- "Which notes are similar to this one? Link the three closest."

> **Time saved:** adding annotations by hand takes about 1 minute per page. For a vault of 137 pages that is over 2 hours. An agent in `approve` mode does it while you review the diffs, in about 20–30 minutes.