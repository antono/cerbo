# Inventory: Agent panel

Sessions, composer, feed, approvals, settings, Agilo. Written from the specs,
the Svelte/TypeScript code, `src-tauri/src/` and the e2e specs, so that the
area can be built in relm4 without opening the Svelte code. Nothing was run
for this document; it is a reading of the code. Where spec and code differ,
the code is described and the difference is listed in section 6.

Short names used below:

- `A/` = `src/lib/agent/`, `panel` = `src/lib/AgentPanel.svelte`, `store` = `A/store.svelte.ts`
- `ST/` = `src-tauri/src/`
- Specs: DAP = `desktop-agent-panel`, AAT = `agent-attachment-tools`, ACP = `agent-context-pill`, AHA = `agent-host-access`, AHP = `agent-host-paths-panel`, AMS = `agent-mcp-switches`, AMC = `agent-model-choice`, AS = `agent-sessions`, ATC = `agent-tool-calls`, AVP = `agent-vault-permissions`, AGA = `agilo-agent`, AGO = `agilo-openrouter`, AGS = `agilo-setup`, TMP = `temporary-objects`
- e2e files are in `e2e/specs/vault/`: panel = `agent-panel.e2e.ts`, noagent = `agent-panel-no-agent`, attach = `agent-attachments`, pill = `agent-context-pill`, host = `agent-host-paths`, mcp = `agent-mcp-switches`, model = `agent-model-choice`, provider = `agent-opencode-provider`, temp = `agent-temporary-objects`, agilo = `agilo-agent`, codex = `codex-antigravity`, tabs = `right-panel-tabs`. "unit" = only a vitest case in `src/lib/agent/*.test.ts`. "-" = no test.

The daemon side of the specs (sandbox, credentials, session history tools,
memory, Agilo's soul/compaction, host access enforcement) stays in `cerboid`,
`core` and `cli` unchanged. `agent-memory`, `agent-session-history` and
`agilo-identity` have no UI in this panel; the memory icon and tree filter
belong to the object tree inventory.

## 1. Features

Weight: 3 = the panel is not usable without it, 2 = expected in daily use, 1 = detail.

### 1.1 Connection, status, empty states

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-01 | Connect to the daemon at start | The app starts `cerboid` if absent, replaces one of an older protocol, subscribes, and reconnects by itself: wait 500 ms, doubling to 10 s. States: connecting, connected, unavailable | DAP Empty and error states; add-cerboid-daemon | `ST/agent.rs:137-350` | panel | 3 | port |
| agent-02 | Connection indicator | Header dot + label "Connected" / "Connecting…" / "Not connected"; tooltip = the notice, if any | DAP Header controls | `A/AgentHeader.svelte` | panel | 2 | port |
| agent-03 | Handover notice | After an older daemon was replaced, a line under the header: "Restarted Cerbo's background service after an update"; gone with the next status | DAP | `ST/agent.rs:47`, `A/AgentHeader.svelte:73` | unit | 1 | port |
| agent-04 | Agent tab status mark | Priority: not connected -> `disconnected` (hollow grey); a pending approval of the open vault -> `approval` (amber #f59e0b); session working or starting -> `working` (pulsing); else `connected` (primary). Accessible name "Agent, Agent connected" / "Agent, Agent working" / "Agent, Agent waiting for approval" / "Agent, Agent not connected"; the dot itself is hidden from accessibility | DAP Approval cards | `A/status.ts`, `src/lib/right-panels.ts` | tabs | 3 | port |
| agent-05 | Status works with the tab closed | The store lives as long as the window: approvals, stream and status go on while another tab is shown or the panel is hidden | DAP | `src/routes/+layout.svelte:153-183` | unit | 3 | port |
| agent-06 | Agent tab shortcut | Ctrl+Alt+4: panel hidden -> show it on Agent; another tab -> select Agent; Agent already shown -> hide the panel | DAP | right-panel code | tabs | 2 | port (shell area owns the registry) |
| agent-07 | View: connecting | Shown while connecting or before the agent list came: "Connecting to the Cerbo daemon…" | DAP Empty and error states | `A/EmptyState.svelte` | - | 2 | port |
| agent-08 | View: daemon unavailable | "The Cerbo daemon is not reachable", "The agent runs in the background daemon, cerboid. Cerbo tried to start it and could not connect.", the reason, button "Retry" (skips the backoff wait) | DAP Empty and error states | `A/EmptyState.svelte` | unit | 3 | port |
| agent-09 | View: no agent installed | "No agent installed", "Install one of these, then check again. Cerbo looks for the command on your PATH.", a list of agents (label, command, reason), button "Check again". No feed and no composer; connection stays Connected | DAP Empty and error states | `A/EmptyState.svelte` | noagent | 3 | port |
| agent-10 | View: agent not signed in | "<Agent> is not signed in", "Sign in from a terminal: <hint>. Then check again.", "Check again". Hints: `opencode auth login`; `claude, then /login`; `cerbo agent agilo`; `codex login`; `agy` | DAP; AS Codex/Antigravity sign-in | `A/EmptyState.svelte`, `A/status.ts` | - | 2 | port |
| agent-11 | View: Agilo not set up | Instead of agent-10 the Agilo form (1.9) is shown in the empty area | AGS Choosing an agent that is not set up | `A/EmptyState.svelte` | agilo | 3 | port |
| agent-12 | Agents are re-read | `agent_list` again on every reconnect and each time the tab becomes visible while connected, so an agent installed or signed in meanwhile appears | DAP | `panel` | noagent | 2 | port |
| agent-13 | Sandbox warning | When the session is not sandboxed or has a `warning`: a line above the feed with the warning, or "The agent runs without a sandbox." | AS The agent runs in a sandbox | `panel` | panel | 3 | port |
| agent-14 | Panel error line | Last failed call shown above the composer (or in the empty state, except for daemon unavailable). An error matching `/\bis not signed in\b/` is cleared once the list says the agent is signed in; other errors stay until the next action | DAP | `store`, `panel` | agilo, unit | 2 | port |

### 1.2 Header, agents, sessions

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-15 | Current agent name | Labels: OpenCode, Claude Agent, Agilo, Codex, Antigravity; "No agent" when none | DAP Header controls | `A/AgentHeader.svelte` | codex | 2 | port |
| agent-16 | Header buttons | "New session", "Sessions" (toggle), "Agent settings" (toggle; tooltip `Agent settings · <Permission>` and `, N host path(s)` when host access is on) | DAP; AHA Host access is visible | `A/AgentHeader.svelte` | panel | 3 | port |
| agent-17 | Agent picker | Label "Agent", order OpenCode, Claude Agent, Agilo, Codex, Antigravity, limited to those the daemon lists; unavailable ones disabled with hint "Not found"; placeholder "No agent" | DAP; AS Supported agents | `A/AgentPicker.svelte` | panel, codex | 3 | port |
| agent-18 | Picked agent is remembered | Per computer (today localStorage `cerbo.agent.selected`). At start: the saved one if available, else the first available | DAP | `A/status.ts pickAgent` | - | 2 | port |
| agent-19 | Changing the agent | Starts a new session with it at once and ends the previous live one; nothing happens if the live session already uses it; a signed-out agent starts no session and shows its set-up view | DAP; AGS | `store chooseAgent` | codex, unit | 3 | port |
| agent-20 | New session shows immediately | The button empties the chat at once and shows a spinner "Initializing <Agent>…" while the daemon creates the session; the old one stays in the list. Pressing again while creating does nothing | DAP New session shows immediately | `store newSession` | unit | 3 | port |
| agent-21 | New session ends the old one | After the new one exists, the previous live session is ended with `session_end` | AS One/Stop | `store` | panel | 2 | port |
| agent-22 | Failed creation restores the chat | Error shown, the previous session is shown again (or the newest live one) | DAP New session shows immediately | `store` | unit | 2 | port |
| agent-23 | Opening a vault picks its session | The first listed (newest) session in state starting, idle or working is shown with its full feed; none live -> empty chat | AS Sessions survive the window | `store setVault` | panel | 3 | port |
| agent-24 | Late answers of another vault are dropped | Switching the vault resets sessions, queue, permission (read) and host access (off) first; answers of the earlier vault are ignored (epoch counter) | DAP | `store` | - | 3 | port |
| agent-25 | Sessions list | Newest first, max height 16rem. Title or "New session"; second line `<Agent> · <state> · <age>`; age "now" under 60 s, "N min", "N h", "N d". The open one is highlighted; empty: "No sessions yet." | AS Session history | `A/SessionsList.svelte` | panel | 3 | port |
| agent-26 | Open an older session | Click shows its whole feed (read in pages of 500 events) | AS Session history | `store` | - | 3 | port |
| agent-27 | Delete a session | Trash button only on sessions that are not live; no confirmation; name "Delete session <title>". Its events and queue go; if it was open another is chosen | AS Session history | `A/SessionsList.svelte` | - | 2 | port |
| agent-28 | Continue an ended session | Sending in an ended or failed session starts a new one with `resume_from` when `resumable`; the queue moves to the new id | AS Session history | `store:604-640` | unit | 2 | port |
| agent-29 | Sessions survive closing the app | The daemon works on; after reopening, the same session is shown with the messages made meanwhile | AS Sessions survive the window | daemon + `store` | panel | 3 | port |
| agent-30 | Catch up after a reconnect or `resync` | Read approvals and sessions again, and events after the last contiguous `seq` | AS A client that falls behind catches up | `store resync` | unit | 3 | port |
| agent-31 | Gap in live events | An event whose `seq` skips ahead makes the store read after the last contiguous one; duplicates are dropped, late ones sorted in | AS | `A/feed.ts mergeEvents` | unit | 3 | port |
| agent-32 | Waiting for a start | Sending without a live session creates one, then waits up to 60 s for it. Errors: "the agent did not start in time", "the agent failed to start", "the session ended" | AS Starting a session | `store #untilStarted` | - | 2 | port |

### 1.3 Feed

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-33 | Streamed reply | Chunks join the message above if nothing came between; live events are applied in batches of 40 ms | DAP Chat feed | `A/feed.ts`, `store` | panel | 3 | port |
| agent-34 | Empty feed texts | "Ask the agent about this vault."; "Loading the session…" while reading; "Initializing <Agent>…" with spinner ("the agent" when unknown) | DAP Chat feed | `A/AgentFeed.svelte` | panel | 2 | port |
| agent-35 | User message | Text with page mentions as pills (tooltip "Open <title>", click opens). A message of only context has no empty text line | DAP | `A/MessageText.svelte` | agilo, panel | 3 | port |
| agent-36 | Context of a sent message | Objects as titles; a quote as a full-width card with, on separate lines, the passage, its source (title or "Agent chat") and the comment | DAP Comment on a selection | `A/AgentFeed.svelte` | panel | 2 | port |
| agent-37 | Files of a sent message | A chip per file with its name; tooltip `name · size` | DAP Attach files | `A/AgentFeed.svelte` | attach | 2 | port |
| agent-38 | Agent reply as Markdown | GFM: headings, lists, tables, task boxes (disabled), strike, `:name:` emoji, bare `www.` links; raw HTML is dropped. No wikilink resolving in the chat | DAP Chat feed | `A/AgentMarkdown.svelte`, `src/lib/markdown/render.ts` | panel | 3 | port |
| agent-39 | Code blocks | Header with the language and "Copy code"; colours are applied later than the text | DAP Chat feed | `A/AgentMarkdown.svelte` | panel | 3 | port |
| agent-40 | Mermaid, images, table tools | Mermaid diagrams drawn; images and diagrams open zoomed; tables have the preview's table tools | DAP | `A/AgentMarkdown.svelte` | - | 1 | port, reuse the preview area's widgets |
| agent-41 | Links in replies | Web -> browser. `cerbo:///<uuid>` -> object in this vault; `cerbo://<vault>/<uuid>` switches the vault first. `#anchor` scrolls. Others do nothing | DAP Vault objects in replies are links | `A/markdown.ts`, `stores.svelte.ts:1518,1554` | - | 3 | port |
| agent-42 | Dead link texts | "The link points to a vault that is not registered here (<id>)."; "Nothing in this vault has the id <uuid>."; for a deleted temporary one: "This temporary object is gone: it was deleted when Cerbo closed." | DAP; TMP | `stores.svelte.ts` | - | 1 | port |
| agent-43 | Copy a message | "Copy message" on agent messages; a tick and "Copied" for 1.5 s | DAP | `A/CopyButton.svelte` | - | 2 | port |
| agent-44 | Thinking | Agent thoughts in a collapsed "Thinking" row | DAP Chat feed | `A/AgentFeed.svelte` | - | 2 | port |
| agent-45 | Follow the newest message | The feed stays at the end while within 24 px of it; scrolled up, it stays put and a round button "Jump to the newest message" shows | DAP Chat feed | `A/AgentFeed.svelte` | panel | 3 | port |
| agent-46 | Long feeds | The newest 150 items are shown; button "Show N earlier of M" adds 150 and keeps the reading place | AS What an agent sends is bounded | `A/AgentFeed.svelte` | unit | 2 | port |
| agent-47 | Long texts | Text over 4000 characters is cut (never inside a surrogate pair; in Rust: a char boundary) with "Show more" / "Show less" | AS bounded | `A/feed.ts` | unit | 1 | port |
| agent-48 | Changed object row | "Changed: <title>": one per object per turn. With texts it opens a diff from before the first write to after the last; without, it opens the object | DAP Changed pages are visible; AS An object change carries its files' texts | `A/feed.ts`, `A/AgentFeed.svelte` | panel | 3 | port |
| agent-49 | Word diff view | In place of the editor: title "Changes by the agent", "Close diff"; removed words struck through in red, added in green; "· no changes in the text" when equal | DAP | `src/lib/ObjectDiff.svelte`, `word-diff.ts` | panel | 3 | port (shared with git history) |
| agent-50 | Diff of several files | One section per file; heading = table name for `tables/<name>.csv`, else the file name; "This file is too large to show its changes." | DAP; object-types | same | panel | 2 | port |
| agent-51 | Turn end notices | cancelled "Stopped"; max_tokens "The agent stopped: it reached its length limit"; max_turn_requests "The agent stopped: it reached its request limit"; refusal "The agent declined to continue"; end_turn shows nothing | DAP | `A/feed.ts` | unit | 2 | port |
| agent-52 | Failure notice | "The agent stopped: <reason>" or "The agent stopped unexpectedly", red, with the stderr tail in a disclosure "Agent output" | AS Agent failures are reported | `A/feed.ts` | unit | 3 | port |
| agent-53 | End and resume notices | "Session ended" / "Session ended: <reason>"; "Session resumed" / "Session resumed from its transcript" | AS Session history | `A/feed.ts` | unit | 1 | port |
| agent-54 | Open page refreshes | An agent write to the open page replaces its text if there are no unsaved edits; with unsaved edits it is left alone. A new object reloads the lists | DAP Changed pages are visible | `store flush` | panel | 3 | port |

### 1.4 Tool calls

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-55 | Calls in a row are one line | Any other feed item ends the run. Running: `<name>` or `<name> · N calls` with the brain spinner; done: "1 tool call" / "N tool calls", then ` · K failed`, with a tick or cross | ATC Tool calls in a row are one line | `A/ToolGroup.svelte` | panel | 3 | port |
| agent-56 | Group opens to a list | Closed at first; stays open while calls join; a second click closes it | ATC The group opens to a dense list | `A/ToolGroup.svelte` | panel | 3 | port |
| agent-57 | Opened group shown in full | The list has no height limit of its own; every row is reachable by scrolling the feed, also after a long answer | ATC An opened group is shown in full | `A/ToolGroup.svelte` | panel | 2 | port |
| agent-58 | One call open at a time | Opening a row closes the other | ATC One call open at a time | `A/ToolGroup.svelte` | panel | 2 | port |
| agent-59 | Row text | `mcp__cerbo__page_read` shows as "Page read"; other titles as given. Beside it a preview of what it works on (section 2.5). Icon by kind: read, edit, delete, move, search, execute, think, fetch; else a wrench | ATC | `A/ToolRow.svelte`, `A/feed.ts` | panel | 3 | port |
| agent-60 | Object titles instead of UUIDs | A UUID in `page`, `view`, `object`, `from`, `to` shows as the object's title, joined with " → " | ATC | `A/feed.ts toolPreview` | panel | 2 | port |
| agent-61 | Row body | "Tool" raw name, "Call" id, "Input", "Output" ("Error" when failed); JSON indented; "Copy input", "Copy output". A row with nothing to add does not open | ATC | `A/ToolRow.svelte` | panel | 2 | port |
| agent-62 | A finished call stays finished | done or failed never returns to running | ATC A finished call stays finished | `A/feed.ts keptStatus` | unit | 2 | port |
| agent-63 | Late input and title | An update can bring title and input the first event lacked (Claude Code sends `{}` first) | ATC | `A/feed.ts` | panel | 2 | port |

### 1.5 Approvals and permission

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-64 | Approval card | In the feed: heading by action (section 3), summary line, tool kind for tools, "Approve" / "Reject". Nothing is written while it waits | DAP Approval cards | `A/ApprovalCard.svelte` | panel | 3 | port |
| agent-65 | Diff on the card | Unified diff in monospace, coloured by line: `@@` hunk, `+` added, `-` removed | DAP Approval cards | `A/ApprovalCard.svelte` | panel | 3 | port |
| agent-66 | Approve | Buttons are disabled while the answer is sent; the card becomes "Applied"; the open page refreshes | DAP | same | panel | 3 | port |
| agent-67 | Reject | "Rejected"; the page stays; the agent is told | DAP | same | panel | 3 | port |
| agent-68 | Other outcomes | "Timed out" (10 min by default, set in `agents.toml`), "Cancelled" (turn cancelled, session ended, failed or resumed) | DAP; AS Cancel wins | `A/feed.ts` | unit | 2 | port |
| agent-69 | Card the daemon no longer lists | No buttons, "No longer waiting for an answer" | DAP | `A/ApprovalCard.svelte` | - | 1 | port |
| agent-70 | Permission control | "Agent may": Read only / Ask first / Auto, with a hint for the chosen one; per vault, starts Read only; anything unreadable counts as Read only | DAP Permission control; AVP | `A/PermissionControl.svelte` | panel | 3 | port |
| agent-71 | Widening asks first | Rank read < approve < auto. Dialog "Let the agent do more?", "<from> to <to>. <warning>", "Cancel" / "Allow". Narrowing is immediate | DAP Permission control | `A/permission.ts` | panel | 3 | port |
| agent-72 | Auto warning names commands | The auto text names edits, commands, ssh and MCP servers | DAP | `A/permission.ts` | panel | 2 | port |

### 1.6 Composer

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-73 | Multi-line field | Placeholder "Ask the agent… (@ names a page)"; grows with the text up to half the window height, then scrolls | DAP | `A/AgentComposer.svelte` | panel | 3 | port |
| agent-74 | Enter sends | Shift+Enter breaks the line; Enter while an input method composes goes to the input method; blank text without context or files sends nothing and Send is disabled | DAP | `A/composer.ts` | panel | 3 | port |
| agent-75 | Send button states | Tooltips "Send (Enter)", "Send when the agent is done (Enter)" while busy, "The agent is initializing" (disabled) | DAP | `A/AgentComposer.svelte` | panel | 2 | port |
| agent-76 | First message starts a session | Without a live session the message creates one | AS Starting a session | `store send` | panel | 3 | port |
| agent-77 | Cancel the turn | Shown only while working; "Cancel the agent's turn". Pending approvals become Cancelled | AS Stop and cancel | `store cancel` | attach | 3 | port |
| agent-78 | Queue while busy | Messages written while the agent works, starts, or while older ones wait, are listed above the field and sent one per turn, in order | DAP | `A/queue.ts`, `store submit` | panel | 3 | port |
| agent-79 | Drop a queued message | Button "Do not send" on each; shows two lines of text, or for a message without text its first comment, quote or title | DAP | `A/AgentComposer.svelte` | panel | 2 | port |
| agent-80 | Cancel returns the queue | Queued texts joined with a blank line go before what is typed; their context (no duplicates) and files come back too | DAP | `A/queue.ts` | panel, attach | 2 | port |
| agent-81 | Failed queued send | The message goes back to the head of the queue, with the error shown; a failed direct send keeps field, chips and files | DAP | `store` | unit | 2 | port |
| agent-82 | `@` finds pages | `@` at the start or after white space opens a list above the field: up to 8 pages, title or path prefix first, then substring. Not inside a word (`a@b`); ends at a newline or a second `@` | DAP | `A/composer.ts` | agilo | 3 | port |
| agent-83 | Choose a page by keyboard | Up/Down wrap, Enter or Tab choose, Esc closes only the list; losing focus closes it | DAP | `A/AgentComposer.svelte` | agilo | 3 | port |
| agent-84 | Page pill | The choice becomes one pill with the title and a space after it; Backspace removes it whole; the caret never enters it; no context chip is added | DAP | `A/composer-field.ts` | agilo | 3 | port |
| agent-85 | Pill is sent as a link | `[Title](cerbo:///<uuid>)`, `\`, `[` and `]` escaped with `\` | DAP | `A/composer.ts` | agilo | 3 | port |
| agent-86 | Open object and view are told | Each message carries what is open at the moment it is really sent (also from the queue); the daemon tells the agent only on change; the feed does not show it | AS The agent knows what is open | `A/open-state.ts` | agilo | 2 | port |
| agent-87 | Paste is plain text | Formatting is dropped | DAP Paste from the system clipboard | `A/AgentComposer.svelte` | attach | 2 | port |
| agent-88 | Send clears only what was sent | Text typed or chips added while the send is on its way stay | DAP | `A/AgentComposer.svelte` | - | 1 | port |

### 1.7 Attachments

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-89 | Attach button | "Attach files": the system file dialog, several files | DAP Attach files to a message | `A/AgentComposer.svelte` | attach | 3 | port |
| agent-90 | Paste a picture | Ctrl+V of an image makes one chip `pasted-image.png` with a thumbnail; the text stays | DAP Paste from the system clipboard | `ST/agent.rs:461-518` | attach | 3 | port |
| agent-91 | Paste copied files | Files copied in a file manager are attached, not pasted as paths | DAP Paste from the system clipboard | same | attach | 2 | port |
| agent-92 | Drop files on the panel | Anywhere on the panel; no highlight while dragging today. Dropped text is inserted as plain text | DAP Attach files | `A/AgentComposer.svelte`, `ST/agent.rs:427` | attach | 2 | port |
| agent-93 | Attachment chip | Thumbnail for png, jpeg, gif, webp, svg, bmp, avif, else an icon; name; size `1 B`, `1.4 KB`, `2.5 MB`; "Remove <name>" | DAP Attach files | `A/attachments.ts` | attach | 2 | port |
| agent-94 | Limits | 10 files, 10 MiB each, 20 MiB together; those that fit are taken and the first problem is told (texts in section 3) | AS Attachments of a message | `A/attachments.ts` | attach | 2 | port |
| agent-95 | Files alone are a message | Send works with files and no text | DAP Attach files | `A/composer.ts` | attach | 2 | port |

### 1.8 Context: objects, quotes, comments

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-96 | No context by default | The open page is not attached unless added | DAP | `A/context.svelte.ts` | panel | 2 | port |
| agent-97 | Tree: "Add to chat context" | Row menu of every object, second after "Open"; brings the right panel to Agent and focuses the composer; adding twice makes one chip | DAP Add an object to the chat context | `PageList.svelte:210`, `tree-menu.ts` | panel | 3 | port |
| agent-98 | Context chips | Object: title. Quote: “first 40 characters”, source, comment (30 characters). Names "Remove <title> from the context" / "Remove the quote from <source> from the context". Cleared by sending | DAP | `A/AgentComposer.svelte` | panel | 3 | port |
| agent-99 | Selection menu of a note | Right-click with a selection, in editor and preview: "Add selection to chat context", "Comment…", "Add page to chat context" | DAP Add a selection | `A/SelectionMenu.svelte` | panel | 3 | port |
| agent-100 | Add the open page | Right-click without a selection offers only "Add page to chat context" | DAP Add the open page from its text | same | panel | 2 | port |
| agent-101 | Quote the chat | Same menu for a selection in the feed, without the page entry; source "Agent chat". Without a selection no Cerbo menu | DAP Add a selection | same | panel | 2 | port |
| agent-102 | Quote rules | Trimmed; blank gives none; over 20 000 characters cut with "…"; the same passage of the same source replaces its chip in place | DAP | `A/composer.ts` | unit | 1 | port |
| agent-103 | "Comment" bubble | Above the middle of the selection's top once the mouse is released; hidden while selecting and while the dialog is open | DAP Comment on a selection | `A/SelectionBubble.svelte` | panel, agilo | 2 | port |
| agent-104 | Comment dialog | Source “Title” or "The agent chat", the scrolling quote, field "Comment for the agent… (Enter sends)", "Cancel", send button "Add to chat context" disabled while blank | DAP Comment on a selection | `A/CommentDialog.svelte` | panel | 2 | port |
| agent-105 | Comment field size and keys | Wraps, grows from 1 to 4 lines, then scrolls. Enter adds, Shift+Enter breaks the line | DAP A compact comment box; Enter sends the comment | same | panel | 1 | port |
| agent-106 | Context alone is a message | Send works with chips and no text | DAP | `A/composer.ts` | panel | 2 | port |

### 1.9 Settings

Order in the settings area (max half the panel, scrolls): agent picker, Agilo
form (only Agilo), permission, host access, MCP servers (not Agilo), defaults.
All but the picker only in the ready view.

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-107 | Host access switch | "Files outside the vault"; On asks "Let the agent use files outside the vault?" with a long warning; Off is immediate and keeps the list | AHA Host access is a separate setting; Tightening | `A/HostAccessControl.svelte` | host | 3 | port |
| agent-108 | Host access summary | "Off"; "Host access on: every path asks"; "Host access on: N allowed path(s), others ask"; opens and closes the details | AHA Host access is visible | `A/host.ts` | host | 2 | port |
| agent-109 | Allowed paths list | Sorted; path on one line cut with an ellipsis (full in the tooltip), Write switch, "read only" / "read and write", trash "Stop allowing <path>"; empty: "No path is open: the agent asks you for every file." | AHP | `A/HostAccessControl.svelte` | host | 3 | port |
| agent-110 | Raise or lower a path | Raising asks "Let the agent write files?"; Cancel leaves the switch off. Lowering is immediate | AHP | same | host | 2 | port |
| agent-111 | Add a path | Entry "/path/to/folder", "Browse…" (folder dialog, starts at home), "Allow writing", "Allow". Must exist; refusals show as the panel error: `cannot allow <path>: <reason>` | AHA Allowed paths; Some paths are never reachable | same + `core/src/agent.rs:213` | host | 2 | port |
| agent-112 | Very wide path warning | "<path> covers your whole home folder or more; the agent can reach everything below it" | AHA Allowed paths | `core/src/host_access.rs:185` | - | 1 | port |
| agent-113 | MCP servers list | "MCP servers" with "All N off" / "X of N on" / "None in this computer’s setup"; row: name, `<source> · <transport>`, switch. Sources "Claude user", "Claude plugin X", "OpenCode" | AMS Switching in the agent settings | `A/McpServersControl.svelte`, `A/mcp.ts` | mcp | 2 | port |
| agent-114 | MCP switch | Written to the vault's `mcp.toml`; applies to new sessions: "Saved in the vault. New sessions get these." A broken file shows its error | AMS Switches in the vault | same | mcp | 2 | port |
| agent-115 | Default model and effort | "Model and effort of new sessions"; first option "Agent's default"; "Saved. New sessions start with these." Per agent, on this computer | AMC Default model and effort per agent | `A/AgentDefaultsControl.svelte` | model | 2 | port |
| agent-116 | Defaults before the first session | Only "Agent's default" and "The agent's models and effort levels are listed after its first session."; Agilo lists its API's models without a session | AMC Remembered choices; AGO | same | model, agilo | 1 | port |
| agent-117 | Stored value no longer offered | Kept in the list with hint "Not offered by the agent now" | AMC | same | unit | 1 | port |

### 1.10 Model, effort, context use

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-118 | Model and effort of the session | Above the feed, only while idle or working and only what the agent offers (model, effort; no other option) | AMC Sessions report their model and effort | `A/SessionChoices.svelte` | model | 3 | port |
| agent-119 | Changing one | Applied to this session; after success also stored as the agent's default, the other default kept | AMC Change model; AS A chosen model becomes the default | `store setSessionOption` | model, unit | 2 | port |
| agent-120 | Searchable list | "Find a model…"; 200 rows at most, then "N more: type to narrow down."; "Nothing matches."; hint = description, or the id if it differs from the name; Esc closes only the list | AMC A searchable model list | `A/ModelChoice.svelte` | model | 2 | port |
| agent-121 | Flexible search | Words in any order, prefixes, accents ignored: "deeps go" finds DeepSeek in OpenCode Go (section 2.5) | AMC Flexible model search | `A/choices.ts` | model | 2 | port |
| agent-122 | Context pill | Only after the agent reported usage. "37%", or tokens ("74k") when the window size is unknown. Amber from 70 %, red from 90 %. Tooltip "Context: X of Y tokens" | ACP Context use pill | `A/ContextPill.svelte`, `A/usage.ts` | pill | 2 | port |
| agent-123 | Context summary | Popover: "Context window", ring gauge, segmented bar (parts, "Other", "Free"; "In use" without parts), tiles "Spent in this session" and "Cost", "What fills it", "estimated", parts biggest first with share. Esc closes | ACP Usage summary; Context window summary look | `A/ContextSummary.svelte` | pill | 2 | port |
| agent-124 | No parts | "This agent tells only the total, not what fills it." | ACP Usage summary | same | pill | 1 | port |

### 1.11 Agilo

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-125 | Set-up form, OpenRouter first | "Set up Agilo"; two radio cards "OpenRouter" (chosen, unless another API is stored) and "Other API", the chosen one ticked. OpenRouter asks only the key | AGO Quick OpenRouter set-up; AGS The provider choice is clear | `A/AgiloSettings.svelte` | agilo | 3 | port |
| agent-126 | Other API | Base URL (starts `https://api.openai.com/v1`), Model (hint gpt-4.1-mini), API key (may be empty for a local server) | AGA Agilo settings | same | agilo | 3 | port |
| agent-127 | Form errors | "Paste your OpenRouter API key"; "The base URL must start with https:// or http://"; "Enter the model name"; a refused key shows the API's refusal and saves nothing | AGS A new key is checked | `A/agilo.ts`, `core/src/agilo.rs:85` | agilo | 2 | port |
| agent-128 | Key check | A new key is checked against the API (10 s limit, no tokens spent) before saving: "Checking the key…", then "Saving…" | AGS A new key is checked without spending tokens | `ST/agent.rs:622` | agilo | 2 | port |
| agent-129 | OpenRouter key saves itself | A pasted key of 20 or more characters is saved at once, a typed one after 800 ms without typing | AGS An OpenRouter key is set up on paste | `A/AgiloSettings.svelte` | - | 2 | port |
| agent-130 | Ready without a restart | After saving, the panel turns to the ready view | AGA Agilo in the agent panel | `store refreshAgents` | agilo | 3 | port |
| agent-131 | Stored key is masked | `sk-…7137` (`••••` for a short key) with a trash button instead of the field; the key never comes back to the window | AGS A stored key is shown masked | same | agilo | 2 | port |
| agent-132 | Remove the key | "Remove the key?" with "Remove" / "Keep"; base URL and model of another API stay | AGS A stored key is shown masked | same | agilo | 2 | port |
| agent-133 | Change settings later | The same form, titled "Agilo", in the settings; "Saved. New sessions use these settings." | AGA Agilo settings | same | agilo | 2 | port |

### 1.12 Temporary objects made by an agent

These belong to the main area, the sidebar and the quit dialog; they are listed
here because their only e2e spec is an `agent-*` file. Count them once if the
shell or tree inventory lists them as well.

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-134 | Opens at once | An object made with `temporary` opens in the main area; later changes refresh it | TMP Opens in the main area | `stores.svelte.ts:1273` | temp | 2 | port |
| agent-135 | Marked as temporary | Another background and a bar "Temporary note" / "Temporary database" / "Temporary canvas", "It is not in your vault and is deleted when Cerbo closes.", "Save to Vault", "Discard" | TMP Marked as temporary | `src/lib/temporary.ts` | temp | 2 | port |
| agent-136 | Sidebar section | "Temporary" lists them; they are not in the tree, search or link lists | TMP Temporary section; Not part of the vault | same | temp | 2 | port |
| agent-137 | Save to Vault | Same UUID becomes a vault object, leaves the section, shows in the tree | TMP Save to Vault | `ST/temporary.rs` | temp | 2 | port |
| agent-138 | Discard | Asks "Discard temporary object?", deletes at once, shows what was open before | TMP Discard | same | temp | 2 | port |
| agent-139 | Quit dialog lists them | Of every vault; "Save to Vault" per row; "One temporary object was not saved and will be deleted:" / "N temporary objects were not saved and will be deleted:"; Tab reaches all buttons, Esc cancels; quitting deletes the rest | TMP Gone when Cerbo closes | same | temp | 2 | port |

### 1.13 Skipped

| id | feature | exact behaviour | spec | source | e2e | w | verdict |
|---|---|---|---|---|---|---|---|
| agent-140 | Agent panel as a phone sheet | The right panel as a sheet opened from the "more" menu | DAP phone scenarios | layout | all "on a phone" cases | 1 | skip: phone only. Keep one narrow-window check instead |
| agent-141 | Agilo inside the app process | `CERBO_AGILO_IN_PROCESS`, only Agilo offered | AGA (Android) | `ST/android.rs` | agilo-in-process | 1 | skip: Android only |
| agent-142 | Webview paste fallback | Asking Rust for the clipboard when WebKit hides its files | DAP Paste | `ST/agent.rs:461` | attach ("the webview did not expose") | 1 | skip: webview only; GTK reads the clipboard directly (agent-90, agent-91) |

## 2. Backend

### 2.1 Calls to the daemon

`cerbo_core::rpc` (`core/src/rpc/mod.rs`, `PROTOCOL_VERSION = 24`): JSON lines
over the Unix socket of `DaemonPaths::for_user(&ctx.cache_dir)`. The relm4 app
uses the typed `Client` and `Call` directly; no JSON mirror types are needed.
Each Tauri command below is a thin wrapper.

| Tauri command | arguments | `Call` |
|---|---|---|
| `agent_list` | - | `AgentList` -> `Vec<AgentInfo>` |
| `session_create` | vault, agent, resume_from? | `SessionCreate { vault, agent, resume_from, ephemeral: false, text_only: false }` -> `SessionInfo` |
| `session_send` | session, text, context, open?, attachments | `SessionSend { .. }` |
| `session_cancel` / `session_end` / `session_delete` | session | `SessionCancel` / `SessionEnd` / `SessionDelete` |
| `session_list` | vault? | `SessionList` -> `Vec<SessionInfo>`, newest first |
| `session_events` | session, after_seq?, limit | `SessionEvents` -> `Vec<SessionEvent>`; the UI asks 500 at a time until a short page |
| `session_option_set` | session, option, value | `SessionOptionSet` |
| `agent_options` | agent | `AgentOptions` (choices offered last, or absent, plus defaults) |
| `agent_defaults_set` | agent, model?, effort? | `AgentDefaultsSet` (absent = the agent's own; send both, it replaces) |
| `approval_list` | vault? | `ApprovalList` -> `Vec<ApprovalInfo>` |
| `approval_answer` | approval, approve | `ApprovalAnswer` |
| `temporary_list` / `_save` / `_discard` | vaultId, uuid | `TemporaryList` / `TemporarySave` / `TemporaryDiscard { vault, object }` |

Types the UI reads (all in `core/src/rpc/mod.rs`): `AgentInfo` 378,
`AgentChoice` 417, `OpenState` 572, `OpenRef` 584, `SessionInfo` 596,
`SessionEventBody` 645, `UsageReport` 713, `Event` 790, `ApprovalInfo` 314.

### 2.2 Calls inside the process

| Tauri command | arguments | function |
|---|---|---|
| `vault_agent_permission_get` / `_set` | vault_id, level | `cerbo_core::agent::get_permission` / `set_permission` (`core/src/agent.rs:157,162`) |
| `vault_agent_host_get` | vault_id | `agent::get_host` (:176) |
| `vault_agent_host_set_enabled` | vault_id, enabled | `agent::set_host_enabled` (:181) |
| `vault_agent_host_path_add` | vault_id, path (trimmed), write | `agent::add_host_path_checked` (:213) -> `Accepted { path, warning }`; the same path again changes its mode |
| `vault_agent_host_path_remove` | vault_id, path | canonicalize (keep as given if that fails), then `agent::remove_host_path` (:199) |
| `vault_agent_mcp_list` / `_set` | vault_id, agent, name, enabled | `cerbo_core::agent_mcp::list(kind, &McpHostPaths::from_env(), root)` / `set_switch(root, name, enabled)` |
| `agilo_settings_get` | - | `cerbo_core::agilo::view(&ctx.config_dir)` |
| `agilo_settings_set` | base_url, model, api_key?, clear_key? | with a new non-blank key and no clear: `normalize`, `check_key(url, key, 10 s)`; then `save`, `view`. Blocking network: run off the main loop |
| `temporary_gone` | uuid | `cerbo_core::temporary::was_temporary(&ctx.cache_dir, &uuid)` |
| `agent_read_files`, `agent_clipboard_files` | paths / - | see 2.4 |
| `daemon_status`, `daemon_retry` | - | `DaemonLink::status`, `retry` |

First check that the vault is registered: `vault::get_vault_path(ctx, id)`,
else "vault not found: <id>". Every setter answers the state now in force; show
that, not the requested value. The app also clears all temporary objects at
start and at quit (`cerbo_core::temporary::clear`).

### 2.3 Events

| Tauri event | payload | used for |
|---|---|---|
| `agent-connection` | `{ state: connecting / connected / unavailable, message?, daemon_version?, notice? }` | 1.1 |
| `agent-event` | daemon `Event`: `Session`, `ApprovalRequested`, `ApprovalResolved`, `TemporaryChanged`, `Resync`; all vaults | feed, approvals, temporary objects |
| `git-event` | `RemoteAhead`, `SyncConflict` | git area |

`Event::PageChanged` and `VaultsChanged` are not forwarded. The feed reacts to
the `PageChanged` *session* event, which is another type.

### 2.4 Rust logic that lives only in `src-tauri`

**`DaemonLink`, `ST/agent.rs:47-350` (about 300 lines, tests from 764).** It
depends on Tauri only in `for_app`. Move it (to the new crate or to core) with
its tests: `spawn(paths, connect: Connector, sink: Sink, timing: Timing)`.

- Thread `daemon-events`: `connect_or_replace(paths, ClientKind::App, Some("cerbo-desktop"), None)`, `Subscribe { vault: None, remote_changes }`, then `next_event(2 s)`. Silence -> `Ping` with 5 s; no answer ends the connection.
- On failure: clear the pool, report `unavailable(reason)`, wait 500 ms, 1 s, 2 s ... 10 s. `retry()` wakes it and resets the wait. The status is reported only when it changed.
- `call(Call)`: a pool of idle connections (calls block one connection each). A connection goes back to the pool unless the error is a transport failure: code `CODE_CLIENT_TIMEOUT`, message starting "send:", or "the daemon closed the connection".
- `connect_fresh()`: own connection for the commit draft and the commit at exit.
- `show_remote_changes()`: subscribe to remote heads only once the window can show them.
- `handover` in the connect answer -> `HANDOVER_NOTE` with the next connected status.

**Attachment reading, `ST/agent.rs:427-518` (about 80 lines).**
`fn read_dropped(paths: &[String]) -> Result<Vec<MessageFile>, String>`: count,
file check, size, sum, then `MessageFile::from_bytes(name, "", &bytes)` (the
daemon tells the type from the name). All or nothing. Clipboard: file URIs
first, else a picture encoded as PNG named `pasted-image.png`. Limits are
`MAX_ATTACHMENTS`, `MAX_ATTACHMENT_BYTES`, `MAX_MESSAGE_ATTACHMENT_BYTES` in core.

**Commit draft, `ST/git_commit.rs:185-285`** (`draft_body`, `run_draft`,
`wait_for`, about 100 lines): an ephemeral text-only session. Git area; it needs
`DaemonLink::connect_fresh`.

### 2.5 TypeScript logic to port as pure Rust

Put these in UI-free modules and translate their vitest files as unit tests.
Core has none of it.

**`feed.ts` (454 lines).** `events -> FeedView { items, state, choices, usage }`.

- `merge_events(held, new) -> (events, gap)`: drop known `seq`, sort, gap if numbers are missing.
- Text and thought chunks extend the last item of the same kind; any other item, a state or a turn end breaks the run.
- `ToolCall` inserts or updates by id. `ToolUpdate` for an unknown id is ignored; it may set title, input, output. Status: completed/done -> done; failed/error/cancelled -> failed; else running. done and failed are final.
- `ApprovalRequested` adds a card, `ApprovalResolved` sets its outcome. State ended or failed, and `Resumed`, set every open card to cancelled.
- `PageChanged`: one row per object since the last user message. Files merge by path: keep the first `before`, take the last `after`, drop files where both are equal. One write without texts removes the row's diff for good. Old feeds: `before`/`after` = file `page.md`.
- `Options` and `Usage`: the last one counts.
- Groups: consecutive tool calls, keyed by the first call's id so an open group stays open.
- Tool name: `mcp__<server>__<tool>` -> tool with spaces, first letter upper case.
- Tool preview from JSON input: object ids in `page, view, object, from, to` known by title -> titles joined " → "; else the first string of `command, cmd, file_path, path, filePath, page, url, query, pattern, title, description`; else any string; a UUID only if nothing else. First line only.

**`store.svelte.ts` (800 lines).** The orchestration; model it as one relm4
component or a plain state struct with commands. Points that are easy to miss:

- Epoch counter per vault; answers with an old epoch are dropped.
- Session state shown: ended/failed from the list wins; else the feed's last state; else the list's.
- `submit`: refused while creating. Queue if draining, awaiting a turn, state working/starting, or older messages wait. After a send, the next one waits for a state event of that session (otherwise two messages race into one turn).
- Drain one message when the state becomes idle. When the *open* session ended or failed, draining resumes it and moves the queue to the new id.
- `untilStarted`: 60 s limit, look every 50 ms, re-read the list every 2 s.
- Unknown session in an event -> re-read the list. Approval events apply at once, outside the 40 ms batch.
- `open_state` is computed at the real send, not when queued. Object = the viewer's object, else the page; `objectType` defaults to `Note`; `temporary: true` for temporary ones. View = the active view, else the default view, type `View`.

**`composer.ts` (141), `composer-field.ts` (144), `queue.ts` (71).** Mention
detection, Markdown links to and from pills, context keys (path, or path + NUL +
quote), quote cutting, Enter rule, queue per session. `composer-field.ts` is DOM
code: only its serialization carries over.

**`choices.ts` (167) search.** Fold: NFKD, strip marks, lower case, split at
non-alphanumerics. Each query word scores per option 4 exact word, 3 prefix,
2 substring (also in the joined string), 1 subsequence (2+ letters). An option
stays only if every query word reaches the best score that word got in any
option. Bonus: +10 whole string equal, +3 starts with, +1 joined contains. Sort
descending, stable.

**`usage.ts` (152).** Percent = `min(100, round(used / size * 100))`; levels
>= 70 filling, >= 90 full. Tokens: `137`, `7.4k`, `74k`, `1.3M`. Cost `$0.14`
from millionths. Part colours by label: system prompt indigo, tools violet,
conversation/messages/chat sky, files emerald, reasoning/thinking amber, media
pink; else a hash (`h * 31 + code point`, mod 6). Colours: `src/app.css:71-80`
(light), `197-205` (dark).

**Smaller:** `attachments.ts` (188), `status.ts` (74), `host.ts` (63), `mcp.ts`
(53), `permission.ts` (38), `events.ts` (91), `open-state.ts` (53), `agilo.ts`
(112), `selection.ts` (82, rules only), `markdown.ts` (167, link kinds only),
and `src/lib/word-diff.ts` (jsdiff's `diffWordsWithSpace`).

### 2.6 What other areas use from this one

- Commit dialog: connection state, `agents`, the picked agent; it reads the agent list if it was never read.
- Sync conflicts dialog: `store.send(prompt, context)`, enabled only for the open vault, connected and with an agent.
- Tree: context add. Editor and preview: selection source, context menu, `openDiff`.

## 3. Strings

Quoted in section 1 where short. The rest:

- Permission hints: "The agent can read pages but not change them." / "The agent asks you before each change." / "The agent changes pages, runs commands and uses your tools without asking."
- Widening to Ask first: "The agent will be able to propose changes to pages. Each change waits for your approval."
- Widening to Auto: "Edits, commands and calls of your own tools (ssh and your MCP servers included) will run without asking. You can review what happened afterwards in the feed."
- Host access on: "The agent will be able to read, and where you allow it write, files outside this vault. Paths on your list open without asking; any other path asks you for each action. Your credentials (~/.ssh, ~/.gnupg, ~/.aws) and Cerbo’s own files stay closed. This reduces isolation: keep the list short."
- Host access off note: "Off: the agent can only reach this vault. Turn it on to let it read, and where you allow it write, files elsewhere."
- Path raise: "The agent will be able to create and replace files under <path> without asking."
- Approval headings: Create page, Edit page, Rename page, Move page, Move page to trash, Add link, "Use tool: <title or summary>", "List a folder outside the vault", "Read a file outside the vault", "Write a file outside the vault", "Create a vocabulary", "Add a type to a vocabulary", "Import an ontology", "Rebuild the index", "Restore a page from the trash"; else the raw action.
- Attachments: "A message takes at most 10 files." / "<name> is too large: a file may be at most 10 MiB." / "<name> does not fit: the files of a message may be 20 MiB together." From Rust, shown with a capital and a full stop: "a message takes at most 10 attachments", "<name> is not a file", "<name> is over 10 MiB", "the attachments of a message may be 20 MiB together at most", "the picture on the clipboard is over 10 MiB".
- MCP: "This computer’s OpenCode|Claude Code setup has no MCP servers. Cerbo’s own is always there."; "Kept in the vault’s mcp.toml. New sessions get the ones that are on."; "Loading…".
- Agilo: note `Paste an API key from openrouter.ai/keys. Agilo starts on OpenRouter's automatic model; pick another under "Model and effort".`; key hints `sk-or-…`, `sk-…  (empty for a local server)`, `Stored: leave empty to keep it`; "Remove the stored key"; "The key is stored on this computer only, readable by you alone. A new key is checked with the API first, without using tokens." OpenRouter stores base `https://openrouter.ai/api/v1`, model `openrouter/auto` or the stored one.
- Temporary discard: “<title>” is deleted at once. It was never in your vault, so it cannot be restored.

**The e2e tests compare these texts:** "Read page · 3 calls", "3 tool calls ·
1 failed", "1 tool call", "Page read", "List pages", "Search text", "Page list",
"All 2 off", "1 of 2 on", "read only", "read and write", "Agent's default",
"at most 10 MiB", "OpenRouter API key", "refused", "model", "74k of 200k",
"137k", "estimated", "$0.14", "37%", "93%", "sk-…7137", "Temporary note",
"Temporary database", "2 temporary objects", "One temporary object", "Agent,
Agent connected". From the daemon:
`Quoted from "<title>" (cerbo://<vault>/<uuid>):`, "Quoted from the agent
chat:", "Comment: <text>", `the note [Index](cerbo:///<uuid>) open`.

**Hooks.** Give widgets the current test ids as names, and expose the `data-*`
values the tests read as readable properties:

- Panel: `agent-panel` (view: connecting, daemon_unavailable, no_agent, not_logged_in, ready), `agent-current`, `agent-connection` (state), `agent-new-session`, `agent-sessions-toggle`, `agent-settings-toggle`, `agent-settings`, `agent-sessions`, `agent-session-item` (session, state), `agent-session-delete`, `agent-sandbox-warning`, `agent-error`, `agent-connection-notice`, `right-tab-agent`, `right-tab-badge-agent` (status)
- Empty: `agent-empty-connecting`, `-daemon`, `-no-agent`, `-agilo`, `-login`, `agent-retry`, `agent-recheck`
- Feed: `agent-feed` (stuck), `agent-feed-empty`, `agent-message` (role), `agent-message-quote`, `-quote-source`, `-comment`, `-file`, `-mention` (page), `agent-page-link` (page, diff), `agent-notice` (level), `agent-show-earlier`, `agent-jump-latest`, `agent-copy`, `agent-code-copy`
- Tools: `agent-tools` (running, failed, count, open), `agent-tools-toggle`, `-summary`, `-list`, `agent-tool-row` (status, open), `agent-tool-toggle`, `-name`, `-body`, `-meta`, `-input`, `-output`, `brain-spinner`
- Approvals: `agent-approval-card` (outcome), `agent-approve`, `agent-reject`, `agent-approval-diff`, `-outcome`, `-stale`, `object-diff`, `object-diff-file` (path), `object-diff-file-heading`, `object-diff-close`, `diff-removed`, `diff-added`
- Composer: `agent-composer`, `agent-input`, `agent-input-pill`, `agent-mentions`, `agent-mention-option`, `agent-context-chip` (kind, page), `agent-context-comment`, `agent-context-remove`, `agent-attach`, `agent-attachment-chip` (name), `-thumb`, `-remove`, `-problem`, `agent-queued-item`, `agent-queued-remove`, `agent-send`, `agent-cancel`, `selection-comment`, `comment-dialog`, `comment-source`, `comment-quote`, `comment-input`, `comment-add`, `comment-cancel`
- Settings: `agent-picker` and `agent-picker-option` (value), `agent-permission` (value), `agent-permission-read|approve|auto`, `agent-permission-confirm`, `agent-host` (enabled), `agent-host-switch`, `agent-host-path` (path, write), `-path-write`, `-path-mode`, `-remove`, `-input`, `-write`, `-add`, `-empty`, `-warning`, `-confirm`, `agent-mcp-summary`, `agent-mcp-server` (name, enabled), `agent-mcp-switch`, `session-model`, `session-effort`, `default-model`, `default-effort` (value; each with `-filter`, `-option`, `-more`), `agent-defaults-unknown`, `agent-defaults-saved`, `context-pill` (level), `context-pill-text`, `context-summary`, `context-gauge`, `context-map`, `context-part` (label), `context-no-parts`
- Agilo: `agilo-settings`, `agilo-provider-openrouter|other` (checked), `agilo-base-url`, `agilo-model`, `agilo-api-key`, `agilo-key-hint`, `agilo-key-remove`, `-confirm`, `-cancel`, `agilo-error`, `agilo-saved`, `agilo-save`
- Temporary: `temporary-bar`, `temporary-save`, `temporary-discard`, `-confirm`, `-cancel`, `temporary-section`, `temporary-row`, `quit-temporary-row` (uuid, saved), `quit-temporary-save`, `quit-temporary-note`, `quit-cancel`, `quit-confirm`

## 4. E2e scenarios to carry over

Harness (`e2e/session.ts`), to keep: an own daemon and own config, data and
cache folders per session; `CERBOID_BIN`; `agents.toml` naming
`cerbo-fake-agent` as OpenCode (and Codex, Antigravity where needed) or
`cerbo-agilo`; the script file
`<session>/data/cerbo/agents/<agent>/home/fake-acp-script.json`, read once per
agent start, so write it *before* "New session". Fake agent steps: text,
thought, echo, blocks, config, tool_call, tool_update, mcp_call, permission,
write_file, sleep, usage, crash, stop. Agilo tests serve a mock OpenAI API on
127.0.0.1.

`agent-panel.e2e.ts`
1. Connected, shows the picked agent, lists five agents, starts Read only.
2. First message starts a session and streams the reply with a tool row, its input and output, and a code header.
3. A cerbo tool call shows the page title, and the UUID when opened.
4. Widening the permission asks, Cancel keeps it, narrowing does not ask.
5. The Auto warning names commands and ssh.
6. Approve applies the change and refreshes the open page; nothing is written before.
7. Reject leaves the page alone and tells the agent.
8. Two writes in one turn open as one word diff without the draft in between.
9. A new database opens as a diff with a section per file.
10. Close and reopen the app: the session and its later messages are there.
11. Queue: order, drop one, cancel returns texts, one message per turn.
12. The sessions list holds every session once.
13. Three calls fold into one line, open as a list, one body open at a time.
14. Every call of a group is reachable after a long answer.
15. No context unless added.
16. A page added from the tree goes out once, as context.
17. Quote a selection from the editor and from the preview.
18. Comment through the bubble: passage, page IRI and comment reach the agent.
19. Comment from the menu; Cancel adds nothing, blank cannot be added, the field grows to four lines.
20. Enter sends the comment, Shift+Enter breaks the line.
21. A comment chip alone is a message; an empty field alone is not.
22. Quote the agent chat.
23. Add the open page by right-click without a selection.
24. No Cerbo menu in the chat without a selection.

`agent-panel-no-agent.e2e.ts`
25. No agent installed: the list, no feed, no composer, still Connected.
26. Check again changes nothing.

`agent-attachments.e2e.ts`
27. A pasted picture becomes a chip with a thumbnail; the text stays.
28. Pasted rich text is plain text.
29. A removed attachment is gone.
30. A file over 10 MiB is refused with a reason.
31. A dropped and a chosen file go out as links.
32. A file alone is a message; an agent that takes pictures gets the picture.
33. Cancel brings a waiting attachment back.
34. Real Ctrl+V of a picture makes one chip.
35. Files copied in a file manager are attached.

`agent-context-pill.e2e.ts`
36. No pill before usage is reported.
37. 37 %, the summary and its parts in order.
38. 93 % is red; no parts says so; the cost shows.

`agent-host-paths.e2e.ts`
39. A read path is listed with mode, switch and trash.
40. Raising asks; Cancel keeps read only.
41. Lowering is immediate.
42. Trash removes the path.

`agent-mcp-switches.e2e.ts`
43. Servers listed, all off, no `mcp.toml` yet.
44. Switching on writes `mcp.toml`.
45. Switching off writes it too.

`agent-model-choice.e2e.ts`
46. Only the agent's default before the first session.
47. Session model and effort change and reach the agent.
48. A long list filters flexibly.
49. Defaults apply to new sessions and can be taken back.

`agent-opencode-provider.e2e.ts`
50. A provider key in the OpenCode config counts as a login.

`codex-antigravity.e2e.ts`
51. Both are in the picker and each starts a session.

`agilo-agent.e2e.ts`
52. Asks to be set up, OpenRouter first with only its key.
53. Refuses a form without a model.
54. A refused key is not saved and costs no request.
55. Ready once saved, without a restart.
56. Answers through the API and the vault tools.
57. Gets a commented selection made in the preview.
58. Gets a commented selection made in Write mode.
59. `@` makes a pill, Backspace removes it whole, it is sent as a link and opens the page.
60. Told what is open only when it changed; the feed does not show it.
61. Settings changed later keep the key.
62. The API's models are offered and the effort is sent.
63. Defaults list the API's models without a session.
64. The key is removed after asking once.

`agent-temporary-objects.e2e.ts`
65. Opens what the agent made, with bar and other background.
66. Listed in the Temporary section, not in the tree.
67. Back to the note from its row.
68. Save to Vault keeps the UUID.
69. Discard asks and shows what was open before.
70. The quit prompt lists them; Tab and Esc work; one saved, the rest deleted.

`right-panel-tabs.e2e.ts`
71. The Agent tab shows its status and is named after it.

Not carried over: every "on a phone" variant, `agilo-in-process.e2e.ts`, "a
picture the webview did not expose". Worth adding, as nothing covers them today
end to end: daemon unavailable and Retry, signed-out agent, deleting and
reopening an old session, cancelling a pending approval, an agent crash
(`crash` step), the jump button, links in replies, pasted OpenRouter key.

## 5. Hard parts in GTK4

These are recommendations from reading the code, not tried out.

1. **Composer with pills.** `gtk::TextView` with a `TextChildAnchor` per pill; a map anchor -> (uuid, title) in the component. An anchor is one character in the buffer, so Backspace and the caret treat it as a unit for free. Serialize by walking the buffer (anchor = U+FFFC). Undo restores no anchor: disable undo over pills or rebuild them. Copying a pill yields U+FFFC, so override copy to give the title.
2. **`@` list.** `gtk::Popover` with autohide off, positioned with `iter_location`; keep the focus in the text view and handle Up, Down, Enter, Tab and Esc in a capture-phase `EventControllerKey`. Let the input method see Enter first (`im_context_filter_keypress`).
3. **Markdown while streaming.** One widget per block: labels or read-only text views for prose, GtkSourceView for code, a grid for tables. Re-parse the open message per 40 ms batch, compare blocks, replace only the changed tail; finished messages are never rebuilt. Share the renderer with the page preview, including its answer for mermaid.
4. **Selection across blocks.** Block widgets cannot share a selection. Choose one: quote within one block (simple, a loss against today), or render prose of a message in a single text view with anchors for code and tables. The second keeps today's behaviour and is recommended.
5. **Follow the end of the feed.** `ScrolledWindow` with a plain box or relm4 factory and the 150-item window; `ListView` estimates heights and jumps with rows this uneven. Keep a `stuck` flag, set on user scroll only, and scroll in the adjustment's `changed` handler, after layout. For "Show earlier" keep the distance to the end.
6. **Updating items in place.** Key feed items by first `seq` and tool id; send only changed ones to the factory, or open groups, selections and text views are lost at each batch.
7. **Bubble and context menu.** Text view signals (`mark-set` plus gesture release) give the selection; the popover points at `iter_location`. The editor and preview need one interface: selection text, source (page or chat), rectangle. Extend the built-in menu with `set_extra_menu` rather than replacing it.
8. **Paste and drop.** Intercept `paste-clipboard`: `gdk::FileList` first, then a texture (save as PNG), then text. `gtk::DropTarget` for `FileList` on the whole panel; the text view must not take the drop itself. Read files off the main loop.
9. **Daemon thread.** `DaemonLink`'s sink sends into a relm4 sender; calls block, so use `spawn_blocking` commands. Every answer carries the vault epoch.
10. **Gauge, bar, spinner.** Small widgets with their own `snapshot` or a `DrawingArea`; colours from CSS so both themes work. The brain spinner is eight SVG paths with a moving dash; respect `gtk-enable-animations`.
11. **Long choice lists.** `Popover` + `SearchEntry` + `ListView` with the ported ranking. `DropDown`'s own search cannot rank or give hints. With virtualization the limit of 200 is not needed, but the model test counts rows.
12. **Word diff.** The `similar` crate splits words differently from `diffWordsWithSpace`. Port the tokenizer and feed its tokens to `similar`; test with the cases of `word-diff`'s tests.
13. **E2e hooks.** Widget names are not visible outside the process. The suite's driver must expose names and the state values of section 3 (a test socket inside the app, or AT-SPI with accessible ids). This decides how every scenario is written: settle it first.

## 6. Where spec and code differ

- `src/lib/agent/types.ts` says protocol version 4; core has 24. No effect in Rust.
- DAP Chat feed wants a result count on a tool row; the code shows name, preview and state only.
- AGA describes a form filled with base URL, model and key; AGO and AGS replaced it with the OpenRouter-first form. Follow the latter.
- AS Session history: a session that cannot be loaded continues from its transcript. The daemon can do this for any `resume_from`, but the UI passes it only when `resumable`, so for other agents the new session starts without the past.
- AHP writes "Read and write"; the code and its e2e test use "read and write".
- MCP servers for Codex and Antigravity: `discover` always answers none, and the panel then says "This computer’s Claude Code setup has no MCP servers", which names the wrong program.
- Dropped files are refused as a whole if one is too large; chosen and pasted ones are admitted one by one. The spec does not ask for the difference.
- An approval of an agent outside any app session (for example an MCP client in a terminal) marks the tab, but no card shows anywhere in the panel. It can only be answered with the CLI.
- `add-cerboid-daemon` tasks 7.2-7.6 and 8.x are open: no banner for an unreachable daemon outside the Agent tab, no mention of a running agent when quitting, and vault operations of the app still run in its own process.
- `openspec/specs/desktop-agent-panel/spec.md` has a broken heading: "Scenario: Send context alone### Requirement: Composer", with the scenario's body further down.
