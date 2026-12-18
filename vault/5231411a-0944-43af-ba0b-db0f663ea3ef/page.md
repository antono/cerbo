# 2. Getting Started

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

The fastest way to use Cerbo is to **talk to an agent about your notes**. It reads, searches, links and writes for you, and you approve what it changes.

## Step 1. Open your vault

Start `cerbo-desktop` and open a vault: `Ctrl+O` opens the vault selector, and `Ctrl+Shift+O` adds a new vault.

## Step 2. Open the Agent tab

The **Agent** tab is in the right sidebar. In its header:

- **Agent picker:** OpenCode, Claude Code or **Agilo**, Cerbo's built-in agent that works with any OpenAI-compatible API, including a local model. Switching the agent starts a new session.
- **Connection state** of the agent.
- **New session** and **Sessions**, a list of earlier conversations.

If no agent is installed, the tab tells you what to install and offers to check again.

> **In plain words:** an "agent" is an AI assistant that can use tools. Here, its tools are your vault: search, read, create pages, link them.

## Step 3. Choose how much the agent may do

The tab shows the vault's **permission**:

| Permission | What the agent can do |
|------------|-----------------------|
| **Read-only** | Search and answer, but change nothing. This is the default. |
| **Approve** | Propose changes. Each one waits for your click. |
| **Auto** | Change pages at once. Every change is logged. |

Widening the permission asks you to confirm. **Approve** is a good place to start.

## Step 4. Ask

Type in the composer and press `Enter` (`Shift+Enter` adds a new line). For example:

- "What did I write about Berlin?"
- "Make a page *Reading list* and link every note that mentions a book."
- "Annotate the people and places on this page."

The reply streams in. Each tool the agent uses shows as a compact row, for example `search_semantic "Berlin" → 5 results`.

## Step 5. Give it context

A new message starts with **no context**: the open page is *not* sent on its own. You decide what the agent sees:

| How | What it adds |
|-----|--------------|
| Type `@` in the composer | A page, chosen by title |
| Right-click a page in the tree → **Add to chat context** | That page, or any object such as a database |
| Right-click the text of a page → **Add page to chat context** | The open page |
| Select text → **Add selection to chat context** | The passage, as a quote |
| Select text → **Comment** bubble | The passage together with your remark, such as "this is too long" |

Each item shows as a chip that you can remove before sending.

## Step 6. Approve the changes

In **Approve** mode, each change appears in the chat as a **card** showing the page and the diff, with **Approve** and **Reject** buttons. When the tab is closed, its icon shows a waiting mark. A request nobody answers within 10 minutes counts as rejected.

Pages the agent changed are **links** in the feed, and so is every page it names in its reply. A click opens the page. A page that is open and has no unsaved edits refreshes by itself.

## Step 7. Keep going

Sessions are kept by the Cerbo daemon, so an agent keeps working even when you close the window. Open **Sessions** to return to an earlier conversation.

---

## Writing by hand

You can always edit pages yourself:

| Keys | Action |
|------|--------|
| `Ctrl+P` | Search pages by title |
| `Ctrl+N` | New page |
| `Ctrl+Shift+E` | SPARQL console |
| `Alt+←` / `Alt+→` | Back / forward |
| `J` / `K` | Next / previous page in the sidebar |
| `r`, `m`, `Del` (preview) | Rename / move / delete the current page |
| `F1` | All shortcuts |

- **Left sidebar:** the folder tree. Drag rows to reorder or move them. Right-click for more actions.
- **Editor:** a write tab and a preview tab. If another program changed the page on disk, Cerbo shows a diff and asks before overwriting.
- **Right sidebar:** the Agent tab, backlinks and, after you enable semantic search, similar notes.

---

> **Note: your own agent works too.** The same vault is available to any agent through **MCP** (`cerbo mcp --vault <name>`), for example Claude Code or OpenCode in your terminal. It can also run headless with `cerbo agent run`, or use the `cerbo` CLI directly. The same permission rules apply everywhere. See [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156).
