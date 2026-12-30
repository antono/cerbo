# 2. Getting Started

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b), [Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7), [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f), [Chat Context](cerbo:///3d8e7ab8-42cb-43ca-9ed5-bf785520b176), [Approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8)

The fastest way to use [Cerbo]{schema:SoftwareApplication} is to **talk to an [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) about your notes**. It reads, searches, links and writes for you, and you approve what it changes.

## Step 1. Open your vault

Start [cerbo-desktop]{schema:SoftwareApplication} and open a [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42): `Ctrl+O` opens the vault selector, and `Ctrl+Shift+O` adds a vault. **New vault** makes an empty one, **Add vault from git** clones one (with a progress bar), and **Import vault…** brings notes in from another app (the last two are in the command list, `Ctrl+Shift+P`).

A new or cloned vault goes into Cerbo's vault storage as a folder named after it: *My Notes* becomes `my-notes.cerbo`. You never have to pick a folder, but you can.

> **In plain words:** every vault folder ends in `.cerbo`, so you can always tell a vault from an ordinary folder. Renaming the vault in **Vault info** renames its folder too.

## Step 2. Open the Agent tab

The **[Agent tab]{schema:DefinedTerm}** is in the right sidebar. In its header:

- The gear **Agent settings**, where you pick the agent: [OpenCode]{schema:SoftwareApplication}, [Claude Agent]{schema:SoftwareApplication}, [Codex]{schema:SoftwareApplication}, [Antigravity]{schema:SoftwareApplication} or **[Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7)**, Cerbo's built-in agent that works with any [OpenAI]{schema:Organization}-compatible API, including a local model. Switching the agent starts a new session.
- **Connection state** of the agent.
- **New session** and **Sessions**, a list of earlier conversations. A new chat opens at once and shows a spinner while the agent starts.
- A **context pill** next to the model: how full the model's context window is (amber from 70%, red from 90%). Tap it to see the tokens, the cost and what fills the window.

If no agent is installed, the tab tells you what to install and offers to check again. On a phone the Agent tab has one agent, [Agilo](cerbo:///07cf5cf5-82eb-4d60-8809-074236c402c7), running inside the app.

> **In plain words:** an "agent" is an AI assistant that can use tools. Here, its tools are your vault: search, read, create pages, link them.

## Step 3. Choose how much the agent may do

**Agent settings** also holds the vault's **[permission level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f)**:

| Permission | What the agent can do |
|------------|-----------------------|
| **Read-only** | Search and answer, but change nothing. This is the default. |
| **Approve** | Propose changes. Each one waits for your click. |
| **Auto** | Change pages at once. Every change is logged. |

Widening the permission asks you to confirm. **Approve** is a good place to start.

## Step 4. Ask

Type in the [composer]{schema:DefinedTerm} and press `Enter` (`Shift+Enter` adds a new line). For example:

- "What did I write about [Berlin]{schema:Place}?"
- "Make a page *Reading list* and link every note that mentions a book."
- "Annotate the people and places on this page."

The reply streams in. The tools the agent uses in a row fold into **one line**: a spinner with the running call while it works, then a check mark and the count. Click the line to see the list, and click a call to see its details.

## Step 5. Give it context

The agent always knows **what you have open**: the page in the main area and the [view](cerbo:///8a4c72d4-f29f-4a01-b85b-a215ec34090a) in the sidebar. Cerbo tells it in a short note with links on the first message, and again whenever that changes. The note is not shown in the chat.

Anything else you add yourself as [context](cerbo:///3d8e7ab8-42cb-43ca-9ed5-bf785520b176):

| How | What it adds |
|-----|--------------|
| Type `@` in the composer | A page, chosen by title. It becomes a **pill** right in your sentence and reaches the agent as a link |
| Right-click a page in the tree → **Add to chat context** | That page, or any object such as a [database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) |
| Right-click the text of a page → **Add page to chat context** | The open page |
| Select text → **Add selection to chat context** | The passage, as a quote |
| Select text → **Comment** bubble | The passage together with your remark, such as "this is too long" |

Each item except an `@` pill shows as a chip that you can remove before sending. A chip can also be the whole message: **Send** works with nothing typed.

## Step 6. Approve the changes

In **Approve** mode, each change appears in the chat as an **[approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8) card** showing the page and the diff, with **Approve** and **Reject** buttons. When the tab is closed, its icon shows a waiting mark. A request nobody answers within 10 minutes counts as rejected.

Pages the agent changed are **[links](cerbo:///91ec057e-4b8c-4603-8731-672d4e1648d7)** in the feed, and so is every page it names in its reply. A click opens the page. A page that is open and has no unsaved edits refreshes by itself. The **Changed** row opens what the agent changed in this turn as a word diff: removed words struck through in red, added words in green.

### Long answers open beside the chat

A report, a comparison table or a diagram does not fit the narrow chat. The agent can put it in a **[temporary object]{schema:DefinedTerm}** instead: a page, [database](cerbo:///95417a6b-6fb5-49d0-98d2-7867e21a7825) or [canvas](cerbo:///94c100d6-d700-4c79-a7e2-49408f64db24) that opens in the main area with a bar on top. It is **not in your vault** until you press **Save to Vault**. **Discard** removes it, and so does closing Cerbo; the quit dialog lists what you have not saved.

## Step 7. Keep going

Sessions are kept by the Cerbo [daemon]{schema:DefinedTerm}, so an agent keeps working even when you close the window. Open **Sessions** to return to an earlier conversation. To have the agent remember something across sessions, ask it to save a [memory](cerbo:///811f9743-2ba5-497e-a3ea-5c52be3e881a).

---

## Writing by hand

You can always edit [pages](cerbo:///e3e19ec8-b687-48f4-8fba-3e258fd0e7c4) yourself:

| Keys | Action |
|------|--------|
| `Ctrl+P` | Search pages, databases, files and views by title. Start with `?` to search the text of pages |
| `Ctrl+Shift+P` | All commands |
| `Ctrl+N` | New note (the **+** button next to the tree has every kind of object, a canvas among them) |
| `Ctrl+E` | Switch between Write and Preview |
| `Ctrl+Shift+E` | SPARQL console |
| `Alt+←` / `Alt+→` | Back / forward, through pages, canvases, databases and ontologies |
| `J` / `K` (preview) | Next / previous object in the sidebar |
| `r`, `m`, `Del` (preview) | Rename / move / delete the current page |
| `F1` | All shortcuts |

- **Left sidebar:** the [folder](cerbo:///f4b2d001-939c-4446-877e-965e7003c504) tree with every kind of object. **Show types** filters it; attachments and agent memories are hidden until you turn them on. Drag rows to reorder or move them. Right-click for more actions, such as **Copy link** and **Add to view**.
- **Editor:** **Write** mode shows a live preview while you type: Markdown marks such as `**` or `#` hide until the cursor reaches them, and links, images, tables and task boxes are drawn in place. `Ctrl`+click opens a link. **Preview** shows the finished page. Hovering a link shows its address. If another program changed the page on disk, Cerbo shows a diff and asks before overwriting.
- **Right sidebar:** tabs **Attachments**, **Links** ([backlinks](cerbo:///1ed27336-6f65-4cd1-b878-4d918f20e998) and, after you enable [search by meaning](cerbo:///06e52215-e6c2-4445-96df-9d5367bb3f92), similar notes), **Outline**, **Agent** and **History** (`Ctrl+Alt+1` … `Ctrl+Alt+5`).
- **History:** every commit that touched the page. **Preview** shows that commit's change as a word diff, **Restore** brings the page back as it was then, as a new commit. See [9. Git Sync](cerbo:///d8ba3fdd-cfe7-4afe-928a-3a3e0e2c1bdd).

---

> **Note: your own agent works too.** The same vault is available to any agent through **[MCP](cerbo:///076f8d88-af45-40d4-b4fe-cb037e862aee)** (`cerbo mcp --vault <name>`), for example Claude Code or OpenCode in your terminal. It can also run headless with `cerbo agent run`, or use the `cerbo` CLI directly. The same permission rules apply everywhere. See [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156).