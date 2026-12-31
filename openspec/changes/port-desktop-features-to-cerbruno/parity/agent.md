# Parity: agent

What the desktop app does today around the agent, one entry per requirement, so
that the Rune client can be built from this file without opening the Svelte
sources. Desktop Linux only. All facts were read from the code and the specs;
nothing was run for this file.

Entries: 152 (58 UI, 80 SHARED, 14 OUT).

Scope words: **UI** = the client must build it. **SHARED** = already done in
`core` or `cerboid`; the client only calls it, or gets it for free. **OUT** =
not for this client, with the reason.

Paths used below, shortened:

| Short | File |
|---|---|
| `rpc` | `core/src/rpc/mod.rs` |
| `launch` | `core/src/rpc/launch.rs` |
| `sess` | `cerboid/src/sessions/mod.rs` |
| `server` | `cerboid/src/server.rs` |
| `tauri` | `src-tauri/src/agent.rs` |
| `ts/x` | `src/lib/agent/x` |
| `e2e/x` | `e2e/specs/vault/x.e2e.ts` |

Specs: `openspec/specs/<spec>/spec.md` unless the name starts with a change,
then `openspec/changes/<change>/specs/<spec>/spec.md`. From neighbouring
changes this file takes `agent-new-session-placeholder`, `slim-claude-agent-prompt`
and `add-cerboid-daemon` (the daemon the panel talks to). Temporary objects
(`e2e/agent-temporary-objects`) and git conflicts that open the Agent tab
(`src/lib/SyncConflictsDialog.svelte:67`) belong to other areas.

Test note: phone twins of the e2e cases are left out everywhere. The scripted
agent of the e2e suite is `cerboid/src/bin/fake-acp-agent.rs` (script from
`FAKE_ACP_SCRIPT` or `$HOME/fake-acp-script.json`, log to `FAKE_ACP_LOG`); it
can drive the Rune tests unchanged, with `CERBOID_BIN` naming the daemon.

## Build order by value

1. Daemon link, store, tab, feed with text, composer with Enter, cancel, queue.
2. Approval cards and permission; without them the agent can change nothing.
3. Tool groups, changed pages and their diff, links to objects.
4. Session list, resume, empty and error states, agent picker, Agilo form.
5. Context: `@` pages, selection quotes, comments, objects, attachments.
6. Model and effort, context pill, host access, MCP switches, defaults.

## Shared services the area stands on

These are not requirements but every entry below needs them.

- **Daemon link** (`tauri:55-350`): one event connection on its own thread and
  a second one for calls. Connect with `connect_or_replace` (`launch:145`),
  then `Subscribe` (`rpc:933`). Status `connecting`, `connected` (version and an
  optional notice), `unavailable` (message). Retry wait 500 ms, doubling, at
  most 10 s; an idle tick of 2 s, then `Ping` with a 5 s timeout. A call drops
  its connection only on a transport failure (`tauri:250`), never on a refusal.
  Forwarded: `Session`, `ApprovalRequested`, `ApprovalResolved`,
  `TemporaryChanged`, `Resync`; git events go to their own channel.
- **Agent store** (`ts/store.svelte.ts`, 800 lines): lives with the window,
  also while the panel is hidden. Holds connection, agents, sessions, events by
  session, pending approvals, queues, permission, host access, the chosen agent
  (saved per computer, not per vault), `creating`, `busy`, `error`. Incoming
  events are applied in batches of 40 ms.
- **Feed reducer** (`ts/feed.ts:84` `buildSessionView`, `:253` `mergeEvents`):
  events to messages, thoughts, tools, approvals, changes and notices.

## Screen: tab, connection, empty states

### agent-01 · Empty and error states

Spec `desktop-agent-panel` · scope **UI**

- Sees: one state in place of the feed. Connecting: "Connecting to the Cerbo daemon…". Unreachable: "The Cerbo daemon is not reachable", "The agent runs in the background daemon, cerboid. Cerbo tried to start it and could not connect.", the reason, button "Retry". No agent: "No agent installed", "Install one of these, then check again. Cerbo looks for the command on your PATH.", a list of the commands `opencode`, `claude-agent-acp`, `cerbo-agilo`, `codex-acp`, `agy` with the reason each was not found, button "Check again". Signed out: "<Agent> is not signed in", "Sign in from a terminal: <hint>. Then check again.", button "Check again"; hints `opencode auth login`; `claude, then /login`; `codex login`; `agy`. Agilo signed out shows its own form instead.
- Order of checks: connection, no agent, not signed in, feed (`panelView`).
- A failed session keeps its feed and adds "The agent stopped: <reason>" with a collapsible "Agent output" (end of stderr). There is no separate "start a new session" button in it: the header `+` and simply sending do that.
- Backend: `AgentList` `rpc:1424`, `sess:573`; `AgentInfo` `rpc:378`. Port `ts/status.ts:30-71`, `ts/EmptyState.svelte`.
- Tests: `e2e/agent-panel-no-agent` "says no agent is installed and offers to check again", "still has no agent after checking again". No e2e for the unreachable daemon or for Retry.

### agent-02 · App connects or starts the daemon

Spec `add-cerboid-daemon: desktop-daemon-client` · scope **UI**

- Sees: nothing when it works; the connection dot in the Agent header goes "Connecting…" then "Connected".
- Backend: `find_daemon_binary` `launch:22` (`CERBOID_BIN`, else beside the app, else PATH), `connect_or_start` `launch:103`, `connect_or_replace` `launch:145`; the loop is only in `tauri:144-350`.
- Tests: `tauri:881` forwards_events_and_reconnects_after_the_daemon_drops, `tauri:953` an_unreachable_daemon_is_reported_and_retried, `tauri:971` backoff; `e2e/agent-panel` "is connected, shows the picked agent and starts read only".

### agent-03 · Daemon unavailable

Spec `add-cerboid-daemon: desktop-daemon-client` · scope **UI**

- Sees: notes stay usable; only the Agent tab says so (state above) and its tab mark reads "Agent not connected".
- Not implemented by the old app: an app-wide notice. Vault work never needed the daemon, so nothing else is blocked.
- Backend: status message from the link; Retry wakes the loop at once (`tauri:213`).
- Tests: `tauri:953` only; no e2e.

### agent-04 · Live updates from agents

Spec `add-cerboid-daemon: desktop-daemon-client` · scope **UI**

- Sees: an agent's edit appears in the open page without a reload when the page is clean; with unsaved edits the external-change dialog asks (editor area). New pages appear in the tree; renamed ones change their title.
- Backend: `SessionEventBody::PageChanged` `rpc:645`; `ts/store.svelte.ts:764` refreshes the open page. The vault watcher also reports the file.
- Tests: `e2e/agent-panel` "shows an approval card, applies the change on Approve and refreshes the open page"; `e2e/external-change` "asks when the open page changes on disk while it has unsaved edits", "reloads without asking in write mode when nothing is unsaved"; `cerboid/tests/daemon.rs:992`.

### agent-05 · App leaves a started daemon running

Spec `add-cerboid-daemon: desktop-daemon-client` · scope **UI**

- Sees: closing the window does not end the session; reopening shows it with what was said meanwhile.
- Not implemented by the old app: the spec wants the quit prompt to say that an agent keeps working. The prompt is only "Quit Application?" / "Are you sure you want to quit?" (`src/lib/window-chrome.ts:7`). Worth adding: the store knows a working session.
- Backend: never send a stop; the daemon is a separate process.
- Tests: `e2e/agent-panel` "keeps the session across closing and reopening the app, with the messages made meanwhile".

### agent-06 · Daemon connection at startup

Spec `add-cerboid-daemon: application-lifecycle` · scope **UI**

- Sees: the window and the last vault open at once; the connection is made beside it.
- Not implemented as written: the spec opens the vault after the daemon connection. The old app opens it in-process through `core` and the change's tasks 7.1 to 7.6 are open. Do the same.
- Backend: `tauri:748` `start`.
- Tests: none for the order.

### agent-07 · Version match

Spec `add-cerboid-daemon: cerboid-daemon` · scope **UI**

- Sees: after an update the old daemon is replaced silently, then one notice line under the header: "Restarted Cerbo's background service after an update". A newer daemon than the app is an error in the unreachable state.
- Backend: `connect_or_replace` `launch:145`; the note text and its hand-over to the status are in `tauri:137-200`.
- Tests: `cerboid/tests/handover.rs:297-516`; `tauri:910` a_handover_left_by_the_connector_is_noted_in_the_status.

### agent-08 · Header controls

Spec `desktop-agent-panel` · scope **UI**

- Sees: the right panel has a tab "Agent" (robot icon, 4th of Attachments, Links, Outline, Agent, History; Ctrl+Alt+4). The hotkey opens a hidden panel on the tab, switches from another tab, hides on the same one. The tab's mark and accessible name: "Agent not connected", else "Agent waiting for approval", else "Agent working" (also while starting), else "Agent connected", in this order.
- Header row: agent name ("OpenCode", "Claude Agent", "Agilo", "Codex", "Antigravity", or "No agent"), a dot with "Connected" / "Connecting…" / "Not connected", then icon buttons New session (`+`), Sessions (history), Agent settings (gear; tooltip "Agent settings · <permission>[, N host paths]"). Sessions and settings open below the header and push the feed; settings take at most half the height and scroll.
- Panel order from the top: header, notice, sessions list, settings, model row, sandbox warning, feed, error line, composer.
- Settings order: agent, Agilo form (only when Agilo is chosen and ready), permission, host access, MCP servers (not for Agilo), defaults.
- Agent picker: label "Agent", order opencode, claude, agilo, codex, antigravity; one that is not found is disabled with the hint "Not found". First choice: the saved one if available, else the first available (`ts/status.ts:71`). Choosing the agent of the live session does nothing; choosing another starts a session, unless it is signed out: then its set-up shows.
- Backend: `ts/status.ts:16` deriveAgentStatus, `ts/store.svelte.ts:466` chooseAgent. `AgentList` again each time the tab becomes visible.
- Tests: `e2e/agent-panel` "is connected, shows the picked agent and starts read only"; `e2e/right-panel-tabs` "marks the Agent tab with its status and names it", "opens a hidden panel with the hotkey, switches, and hides on the selected tab"; `e2e/codex-antigravity` "offers both in the picker and starts a session with each".

### agent-09 · Supported agents

Spec `agent-sessions` · scope **UI**

- Sees: the five agents in the picker, each with its availability and sign-in state.
- Backend: `AgentKind` `rpc:365`, `cerboid/src/agents.rs:151` command_of, `:162` name_of. Panel labels are in `ts/status.ts:44` and match `sess:316`.
- Tests: `cerboid/tests/sessions.rs:248`, `:331`; `e2e/codex-antigravity`.

## Screen: composer

### agent-10 · Composer

Spec `desktop-agent-panel` · scope **UI**

- Sees: a field that grows with its text, placeholder "Ask the agent… (@ names a page)"; above it a row of chips; attach button, Send, and Cancel (square) while the agent works.
- Keys: Enter sends, Shift+Enter breaks the line, Enter during an IME composition does neither.
- `@` at the start or after a space opens a list of at most 8 pages matched by title or path; Up and Down move, Enter or Tab choose, Esc closes. The choice becomes a pill followed by a space; Backspace after a pill removes it whole. In the message it is `[Title](cerbo:///<uuid>)` with `\`, `[` and `]` escaped; sent messages show it as a pill again.
- Send is allowed with text or at least one chip or attachment. Tooltips: "Send (Enter)", "Send when the agent is done (Enter)", "The agent is initializing".
- While the agent works or starts, a message is queued: a list above the field with a clock and a button "Do not send". They go out one by one, each after the turn before it ends.
- Cancel stops the turn and puts the queued messages back into the field, joined by blank lines, with their chips and files.
- Sending into an ended session starts a new one, with the agent chosen now, that resumes the shown one when `resumable` is set; the message stays in the field until the agent is ready. Errors: "the agent did not start in time" (60 s), "the agent failed to start", "the session ended".
- Backend: `SessionSend` `rpc:1445`, `sess:1429`. The daemon refuses a second message ("the agent is still working on the previous message"), so the queue is client work: `ts/queue.ts` (71), `ts/store.svelte.ts:499-660`. Text rules: `ts/composer.ts:18-139`; pill field: `ts/composer-field.ts`.
- Tests: `e2e/agent-panel` "starts a session on the first message and streams the reply with a tool row", "queues messages written while the agent works and sends them one by one"; `e2e/agilo-agent` "gets a page named with @ as a link in its text, shown as a pill". Port `composer.test.ts` (22) and `queue.test.ts`.

### agent-11 · Starting a session

Spec `agent-sessions` · scope **UI**

- Sees: the first message starts a session with the chosen agent; nothing has to be created by hand. `+` starts an empty one and ends the live one before it, but only after the new one was made.
- Backend: `SessionCreate` `rpc:1433`, `sess:591`; it answers at once with state `starting`, the rest comes as `State` events. While starting, `SessionSend` is refused.
- Tests: `cerboid/tests/sessions.rs:1309`, `:1335`, `:1350`; `e2e/agent-panel` "starts a session on the first message…".

### agent-12 · New session shows immediately

Spec `agent-new-session-placeholder: desktop-agent-panel` · scope **UI**

- Sees: on `+` or on another agent the old chat leaves at once and a spinner says "Initializing <Agent>…"; typing is possible, Send says "The agent is initializing". If creation fails, the old chat comes back with the error line.
- Backend: client only, `ts/store.svelte.ts:374-414` (`creating`, `activeId = null`, restore on failure).
- Tests: `store.test.ts`; no e2e.

### agent-13 · Stop and cancel

Spec `agent-sessions` · scope **UI**

- Sees: Cancel in the composer; the feed says "Stopped", the session stays usable, open approval cards become "Cancelled".
- There is no "end session" button in the old panel: a session ends when `+` or another agent replaces it, by the CLI, or when it is deleted after its end.
- Backend: `SessionCancel` `rpc:1458`, `sess:1514`; `SessionEnd` `rpc:1460`, `sess:1533`.
- Tests: `cerboid/tests/sessions.rs:1053`, `:1082`; `e2e/agent-attachments` "cancelling the turn brings a waiting attachment back".

### agent-14 · Attach files to a message

Spec `desktop-agent-panel` · scope **UI**

- Sees: paperclip button (file chooser, several files), drop onto the chat, paste. Each file is a chip: thumbnail for a picture, else an icon; name; size such as "1.4 KB"; a remove button.
- Errors in the composer: "A message takes at most 10 files.", "<name> is too large: a file may be at most 10 MiB.", "<name> does not fit: the files of a message may be 20 MiB together." Files that fit are still added.
- After sending, the user bubble shows the same chips; tooltip "<name> · <size>".
- Backend: limits `rpc:526-530`, `MessageFile::from_bytes` `rpc:545` (base64 and type). Port `ts/attachments.ts:47-95` and `read_dropped` `tauri:427` (errors "<name> is over 10 MiB", "<name> is not a file").
- Tests: `e2e/agent-attachments` "a dropped and a chosen file go out with the text, as links for an agent that takes no pictures", "a message can be its attachment alone, and an agent that takes pictures gets the picture", "a removed attachment is gone", "a file over 10 MiB is not attached, and the composer says why".

### agent-15 · Paste from the system clipboard

Spec `desktop-agent-panel` · scope **UI**

- Sees: Ctrl+V of a picture makes one chip `pasted-image.png`; files copied in a file manager become chips and not their paths; text stays plain text.
- Order: file URIs first, then a picture, then text. "the picture on the clipboard is over 10 MiB" when too big.
- Backend: `tauri:461-518` (agent_clipboard_files, linux_clipboard, pasted_picture) and `src-tauri/src/page.rs:319` linux_clipboard_uris (`text/uri-list`, else `x-special/gnome-copied-files`). Rune: `El::on_input_paste` gets every form of the clipboard.
- Tests: `e2e/agent-attachments` "a pasted picture becomes a chip with a thumbnail, and the text stays", "pasted text is still plain text and no attachment", "Ctrl+V of a picture makes one chip", "files copied in a file manager are attached, not pasted as their path". "a picture the webview did not expose…" is a webview problem and falls away.

### agent-16 · Attachments of a message

Spec `agent-sessions` · scope **SHARED**

- The daemon stores the files with the session and gives them as pictures or links, by what the agent takes. The client sends `attachments` and shows `AttachmentInfo` (`rpc:559`).
- Backend: `cerboid/src/sessions/attachments.rs:32`, `:129`, `:150`; `cerboid/src/sessions/store.rs:172`.
- Tests: `cerboid/tests/sessions.rs:1865`, `:2035`, `:2053`, `:2072`.

### agent-17 · A message names its stored files

Spec `agent-sessions` · scope **SHARED**

- A note with the stored paths goes to the agent, so that it can add a file to the vault. Backend: `cerboid/src/sessions/attachments.rs:129`. Tests: `cerboid/tests/sessions.rs:1908`.

## Screen: context of a message

### agent-18 · Context of a message

Spec `agent-sessions` · scope **UI**

- Sees: chips over the composer for everything added by hand; nothing is added by itself. An object chip shows its title; a quote chip shows the quote in curly quotes cut at 40 characters, its source, and the comment cut at 30. Each has a remove button. After sending, the chips are part of the user bubble and the row is empty.
- Backend: `PageRef` `rpc:511` (path, title, quote, comment); `sess:1681` build_prompt. Client: `ts/composer.ts:90-127` (quote cut at 20,000 characters; the same key replaces an entry, so a new comment updates the chip), `ts/context.svelte.ts`.
- Tests: `e2e/agent-panel` "sends no context unless the person adds some"; `sess` unit tests `:1928-1974`.

### agent-19 · Add a selection to the chat context

Spec `desktop-agent-panel` · scope **UI**

- Sees: with text selected in the note (write or preview mode) or in the chat, right-click offers "Add selection to chat context"; it shows the Agent tab, adds a quote chip and focuses the composer.
- Backend: client only. `ts/selection.ts:20-63`; source title is the page's, or "Agent chat".
- Tests: `e2e/agent-panel` "quotes a selection of the note, in the editor and in the preview", "quotes the agent chat".

### agent-20 · Comment on a selection

Spec `desktop-agent-panel` · scope **UI**

- Sees: a small "Comment" bubble above a finished selection (hidden while dragging, follows on scroll), and "Comment…" in the right-click menu. Dialog: the source ("<title>" or "The agent chat"), the quote, a field "Comment for the agent… (Enter sends)", buttons Cancel and "Add to chat context" (disabled while blank). Enter adds, Shift+Enter breaks the line, Esc cancels. The quote with its comment becomes one chip; it can be sent with no other text.
- Backend: client only. `ts/SelectionBubble.svelte` (115), `ts/CommentDialog.svelte` (144), `ts/composer.ts:107`.
- Tests: `e2e/agent-panel` "comments on a selection through its bubble; the agent gets the passage, the page IRI and the comment", "comments from the editor's menu; cancelling adds nothing, an empty comment cannot be added", "sends the comment with Enter and breaks the line with Shift+Enter", "sends a comment chip alone, with nothing typed"; `e2e/agilo-agent` "gets a commented selection…", "gets a comment on a selection made in Write mode".

### agent-21 · Add the open page from its text

Spec `desktop-agent-panel` · scope **UI**

- Sees: right-click in the note with nothing selected offers "Add page to chat context". In the chat with nothing selected no Cerbo item appears.
- Backend: client only, `ts/SelectionMenu.svelte`.
- Tests: `e2e/agent-panel` "adds the open page from a right-click in its text, with nothing selected". "leaves the native menu alone in the chat without a selection" is about the webview menu; the Rune twin is "no agent items".

### agent-22 · Add an object to the chat context

Spec `desktop-agent-panel` · scope **UI**

- Sees: "Add to chat context" in the menu of a tree row, for every object type, not for folders or missing objects.
- Backend: client only; the entry is a `PageRef` with the uuid as path.
- Tests: `e2e/agent-panel` "adds a page from the tree and sends it as context".

### agent-23 · The agent knows what is open

Spec `agent-sessions` · scope **UI**

- Sees: nothing. Every message carries the open object and the active view; the daemon tells the agent only when they changed.
- Backend: client fills `OpenState` `rpc:572` (`OpenRef` `:584`) as in `ts/open-state.ts:39`; `sess:1782` open_note.
- Tests: `e2e/agilo-agent` "tells the agent which page and view are open, only when they change"; `sess:1982`.

## Screen: feed

### agent-24 · Chat feed

Spec `desktop-agent-panel` · scope **UI**

- Sees, oldest on top: user messages in a right-aligned bubble (text with pills, object chips, quote cards of at most 3 lines with source and comment, file chips); agent text as markdown without a bubble; "Thinking", collapsed; tool groups; approval cards; changed objects; notices as quiet centred lines.
- Markdown: headings, lists, task lists, tables, quotes, code with its language and "Copy code", pictures, mermaid diagrams. Hover on an agent message offers "Copy message". Text and code can be selected.
- Notices: "Stopped", "The agent stopped: it reached its length limit", "The agent stopped: it reached its request limit", "The agent declined to continue", "The agent stopped: <reason>", "The agent stopped unexpectedly", "Session ended[: <reason>]", "Session resumed", "Session resumed from its transcript".
- Scrolling: follows new text while the end is within 24 px; otherwise it stays and a button "Jump to the newest message" appears.
- Long chats: the last 150 entries, "Show N earlier of M" adds 150 and keeps the place. A message over 4000 characters is cut with "Show more" / "Show less".
- Empty: "Ask the agent about this vault."; loading: "Loading the session…". The agent text streams in as it comes.
- Backend: `SessionEvents` `rpc:1470`, `sess:1598`; `SessionEventBody` `rpc:645`. Port `ts/feed.ts` (454) with `feed.test.ts` (43).
- Tests: `e2e/agent-panel` "starts a session on the first message and streams the reply with a tool row". No e2e for Show earlier, Show more, copying or the jump button.

### agent-25 · Vault objects in replies are links

Spec `desktop-agent-panel` · scope **UI**

- Sees: a `cerbo:` link opens the object; one into another registered vault switches the vault first. Unknown vault: "The link points to a vault that is not registered here (<id>)."; unknown object: "Nothing in this vault has the id …". Web links open in the browser; `#` links scroll.
- Backend: `core/src/uri.rs:61` parse_object; decisions in `ts/markdown.ts:59-77` and `src/lib/stores.svelte.ts:1518`, `:1554`.
- Tests: `e2e/object-tree-memory-links` "opens a memory from a cerbo link and from a wikilink in the preview" (page preview). No agent-feed e2e for a link click.

### agent-26 · Changed pages are visible

Spec `desktop-agent-panel` · scope **UI**

- Sees: a row "Changed: <title>" per object and turn. A press opens, in the main area, "Changes by the agent" with a word diff: removed text red and struck through, added green, one part per file with a heading when there is more than one; "· no changes in the text" when equal; "This file is too large to show its changes."; button "Close diff"; opening any object closes it. Without file texts the row opens the object.
- Several changes of one object in a turn are one row from the first old text to the last new one.
- Backend: `PageChanged` with `FileTexts` `rpc:780`; `ts/feed.ts:298-309`; `src/lib/word-diff.ts` (33); `src/lib/stores.svelte.ts:1421` openDiff; `src/lib/object-types.ts:76` fileHeading. The diff view is shared with History.
- Tests: `e2e/agent-panel` "opens what the agent changed in a turn as a word diff", "opens what the agent changed in a database as a diff of its files".

### agent-27 · An object change carries its files' texts

Spec `agent-sessions` · scope **SHARED**

- The daemon sends old and new text of each changed file. Backend: `sess:540`, `rpc:780`. Tests: the two cases above.

### agent-28 · Agent failures are reported

Spec `agent-sessions` · scope **UI**

- Sees: a red notice with the reason and "Agent output" to unfold (end of stderr); open approval cards are cancelled; the session's row says failed. An API error of Agilo is a normal message and the session goes on.
- Backend: `SessionState` `rpc:500`, `sess:515`, `sess:1318`.
- Tests: `cerboid/tests/sessions.rs:1113`, `:1136`; `feed.test.ts`. No e2e.

### agent-29 · A client that falls behind catches up

Spec `agent-sessions` · scope **UI**

- Sees: nothing; no gap in the chat after a lost connection.
- Must do: on `Resync` and after each reconnect read the session list, the events after the last contiguous number (pages of 500), and the approvals. A gap in the numbers triggers the same read.
- Backend: `Event::Resync` `rpc:810`; `ts/store.svelte.ts:218`, `:345`; `ts/feed.ts:253`.
- Tests: `cerboid/tests/sessions.rs:1399`; `store.test.ts`. No e2e.

### agent-30 · Sessions survive the window

Spec `agent-sessions` · scope **UI**

- Sees: on start the newest live session of the vault is shown, with all it did while no window was open. Changing the vault changes the session list, approvals, permission and host access.
- Backend: `SessionList` `rpc:1462`; `ts/events.ts:67` pickActiveSession; `ts/store.svelte.ts:272` setVault.
- Tests: `e2e/agent-panel` "keeps the session across closing and reopening the app, with the messages made meanwhile"; `cerboid/tests/sessions.rs:1222`.

### agent-31 · Session history

Spec `agent-sessions` · scope **UI**

- Sees: the Sessions button opens a list, newest first: title (first line of the first message, else "New session"), then "<Agent> · <state> · <age>" with ages "now", "N min", "N h", "N d". The open one is marked. A press opens it and closes the list. A trash button is there only for sessions that do not run; it deletes at once, without a question. Empty: "No sessions yet."
- An ended session is read only until a message is sent; that starts a new session that resumes it ("Session resumed" or "Session resumed from its transcript").
- Backend: `SessionList`, `SessionDelete` `rpc:1467`, `sess:1562`; title `sess:355`; resume `resume_from` in `SessionCreate`.
- Tests: `e2e/agent-panel` "lists the sessions of the vault"; `cerboid/tests/sessions.rs:705`, `:1160`, `:1190`. No e2e for deleting or resuming.

### agent-32 · Interrupted sessions end

Spec `agent-sessions` · scope **SHARED**

- A session that a dead daemon left running is listed as ended, with the reason. Backend: `sess:864-900`. Tests: `cerboid/tests/sessions.rs:1455`, `:1692`.

### agent-33 · What an agent sends is bounded

Spec `agent-sessions` · scope **SHARED**

- Texts are cut and a feed has a cap; at the cap the session ends with an error the feed shows. Backend: `sess:469-515`, `cerboid/src/sessions/store.rs:371`. Tests: `cerboid/tests/sessions.rs:1501`, `:1526`.

### agent-34 · Cancel wins over a permission request

Spec `agent-sessions` · scope **SHARED**

- No card appears for a request made while the turn is cancelled. Tests: `cerboid/tests/sessions.rs:1377`, `cerboid/tests/acp.rs:438`.

## Screen: tool calls

### agent-35 · Tool calls in a row are one line

Spec `agent-tool-calls` · scope **UI**

- Sees: consecutive calls are one line. Running: spinner and "<label> · N calls" (one call: only the label). Finished: check mark, or cross when one failed, and "N tool calls" ("1 tool call") with "· M failed". Text, a thought or an approval card between calls starts a new group.
- Backend: client only, `ts/feed.ts:421` groupFeed, `:443` toolGroupSummary; `ts/ToolGroup.svelte` (122).
- Tests: `e2e/agent-panel` "folds tool calls in a row into one line that opens to an accordion".

### agent-36 · The group opens to a dense list

Spec `agent-tool-calls` · scope **UI**

- Sees: one low row per call: chevron, kind icon (read, edit, delete, move, search, execute, think, fetch, else a wrench), label, preview, state icon. Label: `mcp__server__read_page` becomes "Read page". Preview: titles of the objects named by page, view, object, from, to (several joined with an arrow); else command, file, page, url, query, pattern, title or description; else the first text value. Known UUIDs are shown as titles.
- Backend: client only, `ts/feed.ts:361-398`. Needs a uuid to title lookup.
- Tests: `e2e/agent-panel` "shows a cerbo tool call by the page title, and its UUID when opened".

### agent-37 · One call open at a time

Spec `agent-tool-calls` · scope **UI**

- Sees: opening a row closes the other. Details: Tool, Call, Input, Output ("Error" when failed), each long part scrolling at 18 rem, with copy buttons for input and output; JSON is indented.
- A search's result count is in the output text, so it is seen only here, not in the closed row.
- Backend: `ts/ToolRow.svelte` (266), `ts/feed.ts:398`; count from `sess:1650`.
- Tests: the accordion case above; `cerboid/tests/sessions.rs:1613`.

### agent-38 · A finished call stays finished

Spec `agent-tool-calls` · scope **UI**

- Sees: a late "running" update never turns a finished row back into a spinner.
- Status words: completed, done = done; failed, error, cancelled = failed; all others = running.
- Backend: client only, `ts/feed.ts:58-76`. Tests: `feed.test.ts`.

### agent-39 · An opened group is shown in full

Spec `agent-tool-calls` · scope **UI**

- Sees: an open group is never cut by its own small scroll area; the feed scrolls. It stays open while calls are added.
- Backend: client only. Tests: `e2e/agent-panel` "shows every tool call of a group after a long answer".

## Screen: approvals and permission

### agent-40 · Approval cards

Spec `desktop-agent-panel` · scope **UI**

- Sees: a card in the feed: heading, summary, unified diff (added, removed and hunk lines coloured, at most 14 rem, scrolls), buttons Approve and Reject, both disabled while the answer is under way. Then the outcome in place of the buttons: "Applied", "Rejected", "Timed out", "Cancelled". A card the daemon no longer knows says "No longer waiting for an answer".
- Headings: "Create page", "Edit page", "Rename page", "Move page", "Move page to trash", "Add link", "Use tool: <title>", "List a folder outside the vault", "Read a file outside the vault", "Write a file outside the vault", "Create a vocabulary", "Add a type to a vocabulary", "Import an ontology", "Rebuild the index", "Restore a page from the trash".
- Backend: `ApprovalInfo` `rpc:314`, `ApprovalOutcome` `rpc:352`, `ApprovalList` `rpc:945`, `ApprovalAnswer` `rpc:950`, `cerboid/src/approvals.rs:136`. Labels in `ts/ApprovalCard.svelte` and `ts/host.ts:54`; list keeping `ts/events.ts:32`; diff lines `ts/feed.ts:320`.
- Tests: `e2e/agent-panel` "shows an approval card, applies the change on Approve and refreshes the open page", "leaves the page alone on Reject and tells the agent".

### agent-41 · Permission control

Spec `desktop-agent-panel` · scope **UI**

- Sees: in settings "Agent may" with "Read only", "Ask first", "Auto" and hints "The agent can read pages but not change them.", "The agent asks you before each change.", "The agent changes pages, runs commands and uses your tools without asking." New vaults are Read only.
- Raising asks: "Let the agent do more?", "<from> to <to>. <warning>", button "Allow". Warning for Ask first: "The agent will be able to propose changes to pages. Each change waits for your approval."; for Auto: "Edits, commands and calls of your own tools (ssh and your MCP servers included) will run without asking. You can review what happened afterwards in the feed." Lowering is immediate.
- Backend: `core/src/agent.rs:157` get_permission, `:162` set_permission; thin wrappers `tauri:587-609` check that the vault is known. Client rules `ts/permission.ts`; an unknown value counts as Read only.
- Tests: `e2e/agent-panel` "asks before widening the permission, and not before narrowing it", "warns that auto runs commands and the person's tools without asking".

### agent-42 · Permission is set by the user, not the agent

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- The client writes through `core`; an agent connection is refused. Tests: `cerboid/tests/permissions.rs:371`.

### agent-43 · Permission levels

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- The spec's names (read, manage-approve, manage-auto) are not the code's: read, approve, auto (`core/src/agent.rs:157`). Default read. Tests: `cerboid/tests/permissions.rs:139`.

### agent-44 · Read-only blocks every change

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- Tests: `cerboid/tests/permissions.rs:139`, `:173`.

### agent-45 · Auto mode applies at once

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- The client shows the change row in the feed. Tests: `cerboid/tests/permissions.rs:173`.

### agent-46 · Approve mode asks per change

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- The client's part is the card above. Backend: `cerboid/src/approvals.rs:76`. Tests: `cerboid/tests/permissions.rs:227`, `:275`, `:304`.

### agent-47 · Approved edits never overwrite newer changes

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- The refusal comes back as an error of ApprovalAnswer or in the tool's result; show it in the error line. Tests: `cerboid/tests/permissions.rs:502`, `:570`, `:607`.

### agent-48 · Abandoned and excessive requests

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- At most 137 waiting requests per agent (`rpc:194`). Tests: `cerboid/tests/permissions.rs:448`, `:471`, `:640`; `cerboid/tests/sessions.rs:1559`.

### agent-49 · Approvals work headless

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **SHARED**

- A client that connects later reads the queue with `ApprovalList`; the CLI can answer too, so a card may be resolved from outside. Tests: `cerboid/tests/permissions.rs:324`; `cli/tests/daemon_mcp.rs:910`.

### agent-50 · Setting the permission

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **OUT**

- Reason: CLI (`cerbo vault agent`). Tests: `cli/tests/daemon_mcp.rs:1179`.

### agent-51 · Scope of the guarantee

Spec `add-cerboid-daemon: agent-vault-permissions` · scope **OUT**

- Reason: text of the man page and docs.

### agent-52 · Vault permission does not grant host access

Spec `agent-vault-permissions` · scope **SHARED**

- Two separate controls in the settings. Tests: `cerboid/tests/host_access.rs:314`.

### agent-53 · Scope of the guarantee names host access

Spec `agent-vault-permissions` · scope **OUT**

- Reason: text of the man page and docs.

## Screen: model, effort, context pill

### agent-54 · Change model or effort of a session

Spec `agent-model-choice` · scope **UI**

- Sees: a row under the header with Model and Effort, only while the session is idle or working and the agent offers them; an agent that offers only one shows one. A choice acts on this session and becomes the agent's default.
- Backend: `SessionOptionSet` `rpc:1479`, `sess:1132`; `canChoose` `ts/choices.ts:71`.
- Tests: `e2e/agent-model-choice` "shows the session model and effort and changes them for this session"; `cerboid/tests/sessions.rs:1787`.

### agent-55 · A searchable model list

Spec `agent-model-choice` · scope **UI**

- Sees: the Model control opens a list with a field "Find a model…"; the current one is marked; each row has the name and its description, or the id. At most 200 rows, then "N more: type to narrow down."; "Nothing matches." when empty.
- Backend: client only, `ts/ModelChoice.svelte` (91). Rune: `Combobox` with `ComboboxFilter::custom`.
- Tests: `e2e/agent-model-choice` "lists many models in pieces and filters them".

### agent-56 · Flexible model search

Spec `agent-model-choice` · scope **UI**

- Rule: split the query into words, ignore case, accents and punctuation; every word must match label, id or description. Per word: 4 exact word, 3 start of a word, 2 inside a word or across joined words (`gpt5` finds `gpt-5`), 1 letters in order (typos), 0 none. For each query word only options at the best level found count.
- Backend: client only, `ts/choices.ts:78-167`. Port with `choices.test.ts` (7).
- Tests: as above.

### agent-57 · Default model and effort per agent

Spec `agent-model-choice` · scope **UI**

- Sees: at the end of the settings "Model and effort of new sessions": two selects whose first option is "Agent's default". A stored value the agent no longer offers stays, with the hint "Not offered by the agent now". After a change: "Saved. New sessions start with these."; while reading: "Loading…".
- Backend: `AgentOptions` `rpc:1482`, `AgentDefaultsSet` `rpc:1485`, `sess:1157-1173`. `AgentDefaultsSet` replaces both values, so merge first (`ts/store.svelte.ts:421`).
- Tests: `e2e/agent-model-choice` "starts new sessions with the defaults chosen in the settings"; `cerboid/tests/sessions.rs:1838`.

### agent-58 · Remembered choices for the settings

Spec `agent-model-choice` · scope **UI**

- Sees: before an agent's first session only "Agent's default" and the note "The agent's models and effort levels are listed after its first session." Agilo's models come from its API without a session.
- Backend: `known` in `AgentOptionsInfo` `rpc:489`; `cerboid/src/sessions/choices.rs:74`.
- Tests: `e2e/agent-model-choice` "offers only the agent's default before its first session"; `e2e/agilo-agent` "lists the API models for the defaults without a session of its own".

### agent-59 · A chosen model or effort becomes the default

Spec `agent-sessions` · scope **UI**

- Sees: a new session starts with the last choice made in a chat.
- Backend: the merge is only in `ts/store.svelte.ts:421-437`; the daemon applies defaults, `sess:1102`.
- Tests: `store.test.ts`; `cerboid/tests/sessions.rs:1787`.

### agent-60 · Sessions report their model and effort

Spec `agent-model-choice` · scope **SHARED**

- `SessionInfo` and a `SessionEventBody` carry the choices; the client keeps the newest. Backend: `sess:1121`, `AgentChoice` `rpc:417`.

### agent-61 · Context use pill

Spec `agent-context-pill` · scope **UI**

- Sees: at the end of the model row, after the first usage report: "37%" with a small meter, or a token count ("74k") when the window is unknown. Tooltip "Context: 74k of 200k tokens". From 70 % it is highlighted, from 90 % red.
- Backend: `UsageReport` `rpc:713`; `ts/usage.ts:21-41` (rounding of k and M included).
- Tests: `e2e/agent-context-pill` "is not shown before the agent reports usage", "shows the share of the window, and opens to the parts", "turns red when nearly full and says when the agent gives no parts".

### agent-62 · Usage summary

Spec `agent-context-pill` · scope **UI**

- Sees: a press opens "Context window": "74k of 200k tokens" (or "tokens in use"), "Spent in this session", "Cost" as $x.xx when known, "What fills it" with parts, biggest first, each with tokens and share; badge "estimated" when the parts are estimates. Without parts: "This agent tells only the total, not what fills it."
- Backend: `ts/usage.ts:43-117`. Tests: as above; port `usage.test.ts`.

### agent-63 · Context window summary look

Spec `agent-context-pill` · scope **UI**

- Sees: a ring gauge, a bar in proportion to the parts with "Other" and "Free", and a ledger (dot, label, share bar, tokens, percent). Colours: system prompt indigo, tools violet, conversation sky, files emerald, reasoning amber, media pink, others hatched.
- Backend: `ts/ContextSummary.svelte` (359), `ts/usage.ts:70`; colours `src/app.css:71-80`, `:197-205`, both themes.
- Tests: "shows the share of the window, and opens to the parts".

## Screen: host access

### agent-64 · Host access is a separate setting

Spec `agent-host-access` · scope **UI**

- Sees: settings block "Files outside the vault", off by default, with a switch and a summary ("Off", "Host access on: every path asks", "Host access on: N allowed paths, others ask"). Turning on asks "Let the agent use files outside the vault?" with the warning in `ts/host.ts:38` (reads and writes outside the vault, listed paths open without asking, credentials stay closed, keep the list short). Turning off is immediate; the note then says "Off: the agent can only reach this vault. Turn it on to let it read, and where you allow it write, files elsewhere."
- Backend: `core/src/agent.rs:176` get_host, `:181` set_host_enabled; wrappers `tauri:652-670`.
- Tests: `cerboid/tests/host_access.rs:96`. No e2e for the switch itself was found by name.

### agent-65 · Allowed paths

Spec `agent-host-access` · scope **UI**

- Sees: a form under the list: field "/path/to/folder", "Browse…" (folder chooser, starts in the home folder), "Allow writing", button "Allow". A refused path shows its reason; a very wide one is accepted with a warning line. Adding with writing asks first. Empty list: "No path is open: the agent asks you for every file."
- Backend: `core/src/agent.rs:213` add_host_path_checked (path and warning), `core/src/host_access.rs:185`; `tauri:671`.
- Tests: `core/src/host_access.rs` unit tests; `cerboid/tests/host_access.rs:110`.

### agent-66 · Allowed paths are a list with a mode switch

Spec `agent-host-paths-panel` · scope **UI**

- Sees: a row per path: path (cut with an ellipsis, full in the tooltip), a "Write" switch, the mode, a trash button "Stop allowing <path>". Raising asks "Let the agent write files?", "The agent will be able to create and replace files under <path> without asking."; lowering and removing are immediate.
- Difference: the spec writes "Read and write"; the app shows "read only" and "read and write".
- Backend: `core/src/agent.rs:189`, `:199`; the trash path is canonicalized in `tauri:687`. Client `ts/HostAccessControl.svelte` (363).
- Tests: `e2e/agent-host-paths` "lists a read path with its mode, a Write switch and a trash button", "asks before raising a path to write, and a cancel keeps it read only", "lowers a path to read only at once, without a question", "removes a path with its trash button".

### agent-67 · Host access is visible

Spec `agent-host-access` · scope **UI**

- Sees: the gear's tooltip names the number of host paths, the settings show the summary, and host actions are tool rows and cards in the feed.
- Backend: `ts/host.ts:47`, `ts/AgentHeader.svelte`. Tests: none by name.

### agent-68 · Anything else asks

Spec `agent-host-access` · scope **SHARED**

- The card says "Read a file outside the vault" and so on, also in an Auto vault. Backend: `server:1301-1360`. Tests: `cerboid/tests/host_access.rs:144`, `:170`, `:189`.

### agent-69 · Paths are resolved before they are checked

Spec `agent-host-access` · scope **SHARED**

- `core/src/host_access.rs:103`. Tests: `cerboid/tests/host_access.rs:260`.

### agent-70 · Some paths are never reachable

Spec `agent-host-access` · scope **SHARED**

- `core/src/host_access.rs:124`; adding such a path fails with a reason to show. Tests: `cerboid/tests/host_access.rs:201`, `:229`.

### agent-71 · Host tools offered only when on

Spec `agent-host-access` · scope **SHARED**

- Tests: `cli/tests/daemon_mcp.rs:467`.

### agent-72 · Set by the user, never by the agent

Spec `agent-host-access` · scope **SHARED**

- Tests: `cerboid/tests/host_access.rs:303`.

### agent-73 · Tightening takes effect at once

Spec `agent-host-access` · scope **SHARED**

- Tests: `cerboid/tests/host_access.rs:272`, `:290`.

### agent-74 · Host actions are recorded

Spec `agent-host-access` · scope **SHARED**

- `core/src/agent.rs:298` read_changes; read by the CLI, no panel shows it. Tests: `cerboid/tests/host_access.rs:110`.

### agent-75 · The agent knows the shared host paths

Spec `agent-sessions` · scope **SHARED**

- `sess:1754`. Tests: `cerboid/tests/sessions.rs:1970`, `cerboid/tests/agilo.rs:495`.

### agent-76 · Host access changes are told with the next message

Spec `agent-sessions` · scope **SHARED**

- `sess:1739`. Tests: as above.

## Screen: MCP servers

### agent-77 · Switching in the agent settings

Spec `agent-mcp-switches` · scope **UI**

- Sees: block "MCP servers" with "All N off", "K of N on" or "None in this computer's setup"; a row per server: name, "<source> · <transport>" (source "Claude user", "Claude plugin <name>" or "OpenCode"), a switch. Note: "Kept in the vault's mcp.toml. New sessions get the ones that are on."; after a change "Saved in the vault. New sessions get these." Not shown for Agilo.
- Known flaw: the empty text names the OpenCode or Claude Code setup also for Codex and Antigravity.
- Backend: `core/src/agent_mcp.rs:221` list, `:202` set_switch, `:62` McpHostPaths::from_env; wrappers `tauri:700-720`. Client `ts/mcp.ts` (53).
- Tests: `e2e/agent-mcp-switches` "lists this computer's servers, all off while mcp.toml names none", "turns a server on and keeps the switch in the vault", "turns it off again".

### agent-78 · Switches in the vault

Spec `agent-mcp-switches` · scope **SHARED**

- `mcp.toml` in the vault, by `core/src/agent_mcp.rs:189-220`; it travels with git.

### agent-79 · Sessions get only switched-on servers

Spec `agent-mcp-switches` · scope **SHARED**

- `cerboid/src/sandbox.rs:206`; unit test `:1505`.

## Screen: Agilo set-up

### agent-80 · Choosing an agent that is not set up

Spec `agilo-setup` · scope **UI**

- Sees: choosing Agilo without settings shows its form in place of the feed, no failed session and no "is not signed in" error; an old such error is cleared once the agent is signed in.
- Backend: `ts/store.svelte.ts:246`, `:466`; `logged_in` from `cerboid/src/agents.rs:129`.
- Tests: `e2e/agilo-agent` "asks to be set up, OpenRouter first with only its key"; `cerboid/tests/agilo.rs:330`.

### agent-81 · Quick OpenRouter set-up

Spec `agilo-openrouter` · scope **UI**

- Sees: form "Set up Agilo" with an intro; two choices OpenRouter (first, chosen) and Other API. OpenRouter needs only "API key" (placeholder "sk-or-…") and a note with a link to openrouter.ai/keys. The model is `openrouter/auto` unless another OpenRouter model is stored.
- Backend: `ts/agilo.ts:27-60`. Tests: as above.

### agent-82 · The provider choice is clear

Spec `agilo-setup` · scope **UI**

- Sees: a radio pair, the chosen one filled and with a check mark. The old app has no arrow keys here, only Tab and press; a proper radio group should have them.
- Other API: "Base URL" (starts with https://api.openai.com/v1), "Model" (placeholder gpt-4.1-mini), "API key" (placeholder "sk-…  (empty for a local server)").
- Errors: "Paste your OpenRouter API key", "The base URL must start with https:// or http://", "Enter the model name".
- Backend: `ts/AgiloSettings.svelte` (448), `ts/agilo.ts:63`. Tests: `e2e/agilo-agent` "refuses a form without a model".

### agent-83 · A stored key is shown masked

Spec `agilo-setup` · scope **UI**

- Sees: a masked hint of the key and a trash button, never the key; the field says "Stored: leave empty to keep it". Trash asks "Remove the key?" with "Remove" and "Keep".
- Backend: `core/src/agilo.rs:52` key_hint, `:123` view. A key is kept only for the provider it was stored for (`ts/agilo.ts:83`).
- Tests: `e2e/agilo-agent` "changes its settings from the panel settings and keeps the key", "removes the stored key with the trash, after asking once".

### agent-84 · A new key is checked without spending tokens

Spec `agilo-setup` · scope **UI**

- Sees: "Checking the key…", then "Saving…"; a refused key shows the API's reason and nothing is saved. Unchanged keys are not checked.
- Backend: `core/src/agilo.rs:85` check_key (blocking HTTP, 10 s); the order normalize, check, save, view exists only in `tauri:622-650`. Must run off the UI thread.
- Tests: `e2e/agilo-agent` "checks a new key with the API and does not save a refused one".

### agent-85 · An OpenRouter key is set up on paste

Spec `agilo-setup` · scope **UI**

- Sees: a pasted key is checked and saved at once; a typed one 800 ms after the last key, from 20 characters on; OpenRouter only. Save is hidden for OpenRouter with a stored key.
- Backend: client only, `ts/agilo.ts:88-100`. Tests: `e2e/agilo-agent` "becomes ready once saved, without a restart"; `agilo.test.ts` (13).

### agent-86 · Agilo settings

Spec `agilo-agent` · scope **UI**

- Sees: the same form, compact, titled "Agilo", in the settings; "Saved. New sessions use these settings."; note "The key is stored on this computer only, readable by you alone. A new key is checked with the API first, without using tokens."
- Backend: `core/src/agilo.rs:118` load, `:143` normalize, `:158` save.
- Tests: `e2e/agilo-agent` "changes its settings from the panel settings and keeps the key".

### agent-87 · Agilo in the agent panel

Spec `agilo-agent` · scope **UI**

- Sees: Agilo behaves as every other agent in picker, feed, sessions and approvals.
- Tests: `e2e/agilo-agent` "answers through the API and the vault tools".

### agent-88 · Agilo offers its models

Spec `agilo-openrouter` · scope **SHARED**

- The model control above shows them. `cerboid/src/agilo/choices.rs:28-61`. Tests: `cerboid/tests/agilo.rs:400`; `e2e/agilo-agent` "offers the API's models and sends the chosen effort".

### agent-89 · Agilo offers effort

Spec `agilo-openrouter` · scope **SHARED**

- `cerboid/src/agilo/choices.rs:17`. Tests: as above.

## In lists and links

### agent-90 · Memory icon in lists and links

Spec `agent-memory` · scope **UI**

- Sees: a memory has a brain icon and the type name "Agent memory" in the tree, search, links and backlinks; it is hidden in the tree by default (with attachments) and can be shown by the tree's filter; it opens in the page editor.
- Backend: `core/src/memory.rs:113` is_memory; `src/lib/object-icons.ts:19`, `src/lib/cerbo-open.ts:28`, `src/lib/page-like.ts`.
- Tests: `e2e/object-tree-memory-links` "opens a memory from a cerbo link and from a wikilink in the preview", "shows the memory icon in backlinks and opens it from there", "marks the memory with its icon in search and opens it".

### agent-91 · Memory object

Spec `agent-memory` · scope **SHARED**

- `core/src/memory.rs:119-228`. The client must not treat it as an unknown type. Tests: `cerboid/tests/memory.rs:145`.

## Done by the daemon: nothing to build

### agent-92 · A session works on one vault

Spec `agent-sessions` · scope **SHARED**

- `vault` in `SessionCreate`; the panel shows only the open vault's sessions. `sess:913`. Tests: `cerboid/tests/sessions.rs:598`.

### agent-93 · The agent runs in a sandbox

Spec `agent-sessions` · scope **SHARED**

- One visible part: when `SessionInfo` has a warning, show it over the feed ("The agent runs without a sandbox."). `cerboid/src/sandbox.rs:256-311`. Tests: `cerboid/tests/sandbox_bwrap.rs`, `cerboid/tests/sessions.rs:1662`. No e2e for the line.

### agent-94 · The agent can search the web and run commands

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/sandbox.rs:818`. The calls appear as tool rows and, below Auto, as cards. Tests: `cerboid/tests/sessions.rs:966`.

### agent-95 · A vault cannot configure its agent

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/sandbox.rs:844-934`. Tests: its unit tests `:1476`, `:1559`.

### agent-96 · The session socket is agent-only

Spec `agent-sessions` · scope **SHARED**

- Tests: `cerboid/tests/sessions.rs:791`, `:835`.

### agent-97 · Codex sign-in

Spec `agent-sessions` · scope **SHARED**

- The client shows `logged_in` and the hint. `cerboid/src/agents.rs:129-173`. Tests: `cerboid/tests/sessions.rs:262`, `:331`.

### agent-98 · Antigravity sign-in and token hand-off

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/antigravity_auth.rs:19-33`. Tests: `cerboid/tests/sessions.rs:262`.

### agent-99 · Codex and Antigravity login stores are private

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/sandbox.rs:802-959`; unit test `:1150`.

### agent-100 · OpenCode sign-in detection

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/agents.rs:129`. Tests: `cerboid/tests/sessions.rs:354`.

### agent-101 · OpenCode model credentials reach the agent

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/opencode_auth.rs:177-222`.

### agent-102 · OpenCode credential files are private

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/opencode_auth.rs:466`.

### agent-103 · OpenCode provider configuration is a login source

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/opencode_auth.rs:288`. Tests: `cerboid/tests/sessions.rs:542`; `e2e/agent-opencode-provider` "signs the agent in without auth.json and reaches the sandbox home".

### agent-104 · OpenCode provider configuration reaches the agent

Spec `agent-sessions` · scope **SHARED**

- `cerboid/src/opencode_auth.rs:338`. Tests: as above.

### agent-105 · Tool search for the Claude agent

Spec `slim-claude-agent-prompt: claude-agent-tools` · scope **SHARED**

- `cerboid/src/sandbox.rs:818`, `:877`; unit test `:1519`. The change's check in a real session (task 2.1) is still open.

### agent-106 · No claude.ai connectors in the Claude agent

Spec `slim-claude-agent-prompt: claude-agent-tools` · scope **SHARED**

- `cerboid/src/sandbox.rs:579`, `:884`; unit test `:1519`.

### agent-107 · Agent session history tools

Spec `agent-session-history` · scope **SHARED**

- MCP tools session_list, session_read: `cerboid/src/mcp/mod.rs:750-760`. Tests: `cli/tests/daemon_mcp.rs:327`.

### agent-108 · Session history stays within the bound vault

Spec `agent-session-history` · scope **SHARED**

- Tests: `cerboid/tests/sessions.rs:654`.

### agent-109 · Memory tools

Spec `agent-memory` · scope **SHARED**

- `cerboid/src/mcp/mod.rs:678-737`. Tests: `cli/tests/daemon_mcp.rs:1660`.

### agent-110 · Memory write validation

Spec `agent-memory` · scope **SHARED**

- `core/src/memory.rs:165`. Tests: `cli/tests/daemon_mcp.rs:426`.

### agent-111 · Page tools skip memories

Spec `agent-memory` · scope **SHARED**

- `cerboid/src/ops.rs:276-345`, `server:1007`. The person's own search does show memories. Tests: `cerboid/tests/memory.rs:145`, `cerboid/tests/daemon.rs:525`.

### agent-112 · Memory changes need no approval

Spec `agent-memory` · scope **SHARED**

- `server:1663`. No card appears. Tests: `cerboid/tests/memory.rs:107`, `:133`.

### agent-113 · Each memory change is its own commit

Spec `agent-memory` · scope **SHARED**

- `server:1945`. Tests: `cerboid/tests/memory.rs:172`, `core/tests/vault_git_commit.rs:404`.

### agent-114 · Memory index at session start

Spec `agent-memory` · scope **SHARED**

- `core/src/memory.rs:241`, `cerboid/src/mcp/mod.rs:1490`. Tests: `cli/tests/daemon_mcp.rs:1660`.

### agent-115 · One memory per vault session

Spec `agent-memory` · scope **SHARED**

- Guidance and sandbox settings, `cerboid/src/sandbox.rs`; unit test `:1493`.

### agent-116 · Linked memories come with the page

Spec `agent-memory-recall` · scope **SHARED**

- `cerboid/src/ops.rs:116-128`. Tests: `cerboid/tests/memory.rs:205`.

### agent-117 · Recall reflects the files

Spec `agent-memory-recall` · scope **SHARED**

- `core/src/memory.rs:228`. Tests: `cerboid/tests/memory.rs:205`.

### agent-118 · Linked memories come with databases, views and ontologies

Spec `agent-memory-recall` · scope **SHARED**

- `cerboid/src/ops.rs:135-144`. Tests: `cerboid/tests/memory.rs:251`.

### agent-119 · Agilo is a built-in agent

Spec `agilo-agent` · scope **SHARED**

- Tests: `cerboid/tests/agilo.rs:212`. The in-process variant (`:344`, `:358`) is for Android.

### agent-120 · Agilo talks to an OpenAI-compatible API

Spec `agilo-agent` · scope **SHARED**

- `cerboid/src/agilo/openai.rs:126-202`. Tests: `cerboid/tests/agilo.rs:225`.

### agent-121 · Agilo runs the model's tool calls

Spec `agilo-agent` · scope **SHARED**

- `cerboid/src/agilo/agent.rs:456-574`, at most 25 rounds (`:21`). Tests: `cerboid/tests/agilo.rs:225`.

### agent-122 · API errors end the turn, not the agent

Spec `agilo-agent` · scope **SHARED**

- Tests: `cerboid/tests/agilo.rs:272`.

### agent-123 · Agilo's tools are the session's MCP servers

Spec `agilo-agent` · scope **SHARED**

- `cerboid/src/agilo/mcp.rs:193-256`.

### agent-124 · Agilo knows the vault

Spec `agilo-agent` · scope **SHARED**

- `cerboid/src/agilo/prompt.rs:103`.

### agent-125 · Cancel stops an Agilo turn

Spec `agilo-agent` · scope **SHARED**

- Tests: `cerboid/tests/agilo.rs:294`.

### agent-126 · Agilo shows pictures to the model

Spec `agilo-agent` · scope **SHARED**

- `cerboid/src/agilo/prompt.rs:171-217`. Tests: `cerboid/tests/agilo.rs:635`.

### agent-127 · Soul

Spec `agilo-identity` · scope **SHARED**

- `cerboid/src/agilo/prompt.rs:96`. Tests: `cerboid/tests/agilo.rs:450`, `:538`.

### agent-128 · Session facts

Spec `agilo-identity` · scope **SHARED**

- `cerboid/src/agilo/agent.rs:239`. Tests: `cerboid/tests/agilo.rs:450`.

### agent-129 · MCP instructions

Spec `agilo-identity` · scope **SHARED**

- `cerboid/src/agilo/prompt.rs:103`; unit test `:317`.

### agent-130 · Model switch

Spec `agilo-identity` · scope **SHARED**

- Tests: `cerboid/tests/agilo.rs:450`.

### agent-131 · Compaction

Spec `agilo-identity` · scope **SHARED**

- `cerboid/src/agilo/agent.rs:259`; the feed gets a plain agent message in brackets about it, also when it fails. Tests: `cerboid/tests/agilo.rs:555`, `:592`.

### agent-132 · One daemon per user

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- `cerboid/src/instance.rs:36`. Tests: `cerboid/tests/daemon.rs:234`, `:247`. Both clients can run at once on one daemon.

### agent-133 · Local socket for the owner only

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- Paths `core/src/daemon_paths.rs:27`. Tests: `cerboid/tests/daemon.rs:260`.

### agent-134 · Daemon owns vault access

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- True for agents and the CLI; the desktop app itself still reads and writes through `core` in-process. Tests: `cerboid/tests/daemon.rs:893`.

### agent-135 · Daemon serves every registered vault

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- `cerboid/src/registry.rs:136`. Tests: `cerboid/tests/daemon.rs:319`, `:394`.

### agent-136 · Change events

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- `Subscribe` `rpc:933`. The old desktop link does not use page events for the tree; it relies on the window's own watcher and `PageChanged`. Tests: `cerboid/tests/daemon.rs:968`, `:992`, `:1013`.

### agent-137 · Keeps automatic rewrites away

Spec `add-cerboid-daemon: cerboid-daemon` · scope **SHARED**

- Tests: `cerboid/tests/daemon.rs:954`.

### agent-138 · Read tools

Spec `add-cerboid-daemon: cerbo-mcp` · scope **SHARED**

- `cerboid/src/mcp/mod.rs`. Tests: `cli/tests/daemon_mcp.rs:389`.

### agent-139 · Write tools

Spec `add-cerboid-daemon: cerbo-mcp` · scope **SHARED**

- Tests: `cli/tests/daemon_mcp.rs:910`.

### agent-140 · Tools hidden by permission

Spec `add-cerboid-daemon: cerbo-mcp` · scope **SHARED**

- Tests: `cli/tests/daemon_mcp.rs:306`, `:682`.

### agent-141 · Scoped to one vault

Spec `add-cerboid-daemon: cerbo-mcp` · scope **SHARED**

- Tests: `cerboid/tests/permissions.rs:708`.

## Out of scope

### agent-142 · Headless run

Spec `agent-sessions` · scope **OUT**

- Reason: CLI.

### agent-143 · List and stop from the CLI

Spec `agent-sessions` · scope **OUT**

- Reason: CLI. Its effect (a session ended from outside) reaches the panel as a state event.

### agent-144 · Daemon commands

Spec `add-cerboid-daemon: cerboid-daemon` · scope **OUT**

- Reason: CLI. Tests: `cli/tests/daemon_mcp.rs:1288-1328`.

### agent-145 · Stdio MCP server

Spec `add-cerboid-daemon: cerbo-mcp` · scope **OUT**

- Reason: CLI (`cerbo mcp`), started by the daemon for its sessions.

### agent-146 · Man page documents daemon and MCP commands

Spec `add-cerboid-daemon: cli-man-page` · scope **OUT**

- Reason: CLI documentation.

### agent-147 · Flake exports a Home Manager module

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling (`flake.nix`, `nix/home-manager.nix`).

### agent-148 · Enabling runs a systemd user service

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling.

### agent-149 · Package option

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling.

### agent-150 · Socket activation

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling. The client connects to the same socket either way.

### agent-151 · Declarative vault permissions

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling.

### agent-152 · Service does not break the app

Spec `add-cerboid-daemon: home-manager-module` · scope **OUT**

- Reason: build tooling. The rule for the client is the version hand-over above.

## In the code, in no spec

Port these too; a person would miss them.

- agent-153. Copy buttons: message, code block, tool input and output.
- agent-154. "Show N earlier of M", "Show more" / "Show less", "Jump to the newest message".
- Session ages (part of agent-31); the notice line after a daemon hand-over (part of agent-07); the settings tooltip (part of agent-08).
- agent-155. "No longer waiting for an answer" on a card that the daemon forgot.
- agent-156. The sandbox warning line over the feed.
- agent-157. "Not offered by the agent now" for a stored default.
- agent-158. Object titles instead of UUIDs in tool rows.
- `@` list limited to 8 pages (part of agent-10); quotes cut at 20,000 characters (part of agent-19).
- agent-159. The chosen agent is remembered per computer; agents are looked up again each time the tab opens.
- agent-160. The warning for a very wide host path.
- agent-161. Zoom of diagrams and pictures in the chat.

## Specified, not done by the old app

- Quit prompt that says an agent keeps working.
- App-wide notice when the daemon is unavailable; opening the vault through the daemon.
- A direct "start a new session" action in a failure notice.
- The number of search results in the closed tool row.
- `openspec/specs/desktop-agent-panel/spec.md` is damaged: the heading "Requirement: Composer" is glued to the scenario "Send context alone", whose steps stand further down. Repair it before a delta touches it.

## Without any e2e today

Write these for the new client first, as nothing else guards them: the
"Initializing" placeholder and its failure; reconnect and catching up; daemon
unreachable and Retry; deleting and resuming a session; Show earlier and Show
more; copying; a click on a link in the chat; the sandbox line; turning host
access on and off; a failed session with its output.
