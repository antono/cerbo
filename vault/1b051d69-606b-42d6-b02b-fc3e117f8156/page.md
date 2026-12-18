# 3. AI Agents and MCP

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

[2. Getting Started](cerbo:///5231411a-0944-43af-ba0b-db0f663ea3ef) shows the Agent tab of the desktop app. This page explains what happens underneath, and how to connect **your own** agent (Claude Code, OpenCode, or any MCP client) to the same vault.

Every agent works on the vault through **MCP**, the Model Context Protocol.

> **In plain words:** MCP is a standard "plug" between AI assistants and programs. Cerbo provides the socket (`cerbo mcp`), and the agent plugs into it. The agent never touches your files directly. It asks Cerbo, and Cerbo checks every request against the rules you set.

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

- **Memories.** The agent saves what it learns as Memory objects in the vault (folder `Agent memory`). There are four kinds: `user` (about you), `feedback` (how you like things done), `project` and `reference`. Every new session starts with the list of memories, so the agent knows them from the first message. You can read, edit or delete memories like any page.
- **Guides.** The `guide` tool teaches the agent how to work with the vault, with the topics `usage`, `management`, `ontology` and `memory`.
- **The whole graph.** Search by meaning, SPARQL, backlinks and typed annotations let the agent find what you wrote exactly, instead of re-reading everything.
- **Links in replies.** The agent writes every page it names as a `cerbo:///<uuid>` link, so you can click straight from the chat to the note.

---

## 2. Connect your own agent

`cerbo mcp` runs an MCP server for **one** vault. A page of any other vault is reported as not found.

```bash
cerbo mcp --vault <NAME|ID|PATH> [--name <agent-name>]
```

The vault must be registered (`cerbo vault list`). `--name` sets the name shown in the change log and in approval requests. If the Cerbo daemon is not running, `cerbo mcp` starts it.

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

The **level** is set per vault, and only by you: in the Agent tab or with the CLI. An agent has no tool to read or change it, so it can't raise its own access.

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

At every level, **deleting moves a page to the trash**, so even `auto` can't destroy a page.

---

## 4. Approvals

Requests wait in one queue that the desktop app (as cards in the Agent tab) and the CLI both see:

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
| `list_pages`, `read_page` | Browse and read pages |
| `search_text`, `search_semantic` | Find exact words, or find by meaning |
| `sparql_query` | Structured questions over the graph |
| `backlinks`, `outgoing_links` | Follow links both ways |
| `ontology_list`, `ontology_types` | Which annotation types exist |
| `view_list`, `view_get`, `database_list`, `database_read` | Views and databases |
| `memory_list`, `memory_read` | What the agent remembers |
| `list_trash`, `list_attachments`, `index_status` | Housekeeping |

**Only in `approve` or `auto` (write):**

| Tool | Purpose |
|------|---------|
| `create_page`, `edit_page`, `rename_page`, `move_page`, `link_pages` | Edit pages |
| `delete_page`, `restore_page` | Trash and restore |
| `view_create`, `view_update`, `view_delete` | Views |
| `database_create`, `database_edit` | Databases |
| `ontology_create`, `ontology_add_type` | Your own vocabulary and types |
| `ontology_import` | Fetch an ontology from the web. **Always asks you**, even in `auto` |
| `index_rebuild` | Rebuild the index |
| `memory_write`, `memory_delete` | Memories. These never wait for approval. |

**In a Git vault:** `git_status`, `git_log` and `git_show` at every level, plus `git_commit`, `git_sync` and `git_resolve`. ⚠️ In `auto`, `git_sync` **pushes without asking**; in `approve`, the push waits for you. The agent never sees your Git credentials and can't rewrite history.

---

## 6. Files outside the vault

By default an agent can't touch anything outside the vault. Host access is a separate switch:

```bash
cerbo vault agent Notes host on
cerbo vault agent Notes host-path add ~/Documents/inbox          # read without asking
cerbo vault agent Notes host-path add ~/Projects/out --write     # read and write without asking
cerbo vault agent Notes host off
```

Any path that isn't on the list asks you every time, even in `auto`. `~/.ssh`, `~/.gnupg`, `~/.aws`, Cerbo's own files and other vaults are never reachable. ⚠️ Keep the list narrow.

---

## 7. Headless agents and Agilo

The Agent tab runs its agents through the Cerbo daemon. You can do the same from a script:

```bash
cerbo agent run --vault Notes "Summarize today's inbox page"
cerbo agent run --vault Notes --agent claude --timeout 600 --json "Tidy the Reading list page"
cerbo agent list
cerbo agent stop 4f2c
```

- `--agent`: `opencode` (default), `claude` (through `claude-agent-acp`) or `agilo`.
- Agents run in a **bubblewrap sandbox**. The vault is read-only inside it, so the agent can change the vault only through MCP and your level.
- Exit codes: `0` OK, `1` failure, `3` something was rejected, `4` timeout.

**Agilo**, the built-in agent, works with any OpenAI-compatible API, including a local Ollama or llama.cpp server. It reads the vault's `AGENTS.md` into its instructions.

```bash
echo "$OPENAI_API_KEY" | cerbo agent agilo --base-url https://api.openai.com/v1 \
  --model gpt-4.1-mini --api-key-stdin
```

---

## 8. Good first prompts

- "Remember that I prefer short pages with one topic each."
- "Find every note that mentions a place and make a view called *Places*."
- "Read the Index and suggest which pages are missing."
- "Annotate the people and organizations on this page with schema.org types."
- "Which notes are similar to this one? Link the three closest."

> **Time saved:** adding annotations by hand takes about 1 minute per page. For a vault of 137 pages that is over 2 hours. An agent in `approve` mode does it while you review the diffs, in about 20–30 minutes.
