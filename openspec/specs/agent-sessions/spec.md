# agent-sessions Specification

## Purpose
The daemon runs agent sessions so they continue without the window and can be reopened later.

## Requirements

### Requirement: Supported agents

The daemon SHALL be able to run OpenCode, Claude Code, Agilo, Codex and
Antigravity as ACP agents. OpenCode (`opencode acp`), Claude Code
(`claude-agent-acp`), Codex (`codex-acp`) and Antigravity (`agy acp`) SHALL be
found by their command on the user's `PATH` or by a configured path in
`agents.toml`; Agilo also beside the daemon's own executable. An agent that is
not installed SHALL be shown as unavailable with the reason. On Android, Agilo
SHALL be the only agent, and SHALL run inside the app's process.

#### Scenario: Agent missing
- **WHEN** `opencode` is not installed
- **THEN** OpenCode SHALL be listed as unavailable and the other installed agents SHALL still be usable

#### Scenario: Codex and Antigravity installed
- **WHEN** `codex-acp` and `agy` are on `PATH`
- **THEN** Codex and Antigravity SHALL be listed as available with their versions and login state

### Requirement: A session works on one vault

A session SHALL be tied to one vault and given that vault only, through `cerbo mcp`. The agent's own process SHALL run with the vault's folder as its working directory and with the vault's agent permission in force.

#### Scenario: Read-only session
- **WHEN** a session starts on a read-only vault
- **THEN** the agent SHALL be able to read the vault and every write SHALL be refused

### Requirement: The agent runs in a sandbox

The daemon SHALL start every agent process inside a bubblewrap sandbox in which the vault is read-only, the rest of the user's home is hidden, and the main daemon socket is not reachable. Of the user's setup the sandbox SHALL show only what the agent needs: its login file (Agilo's settings file read-only; for OpenCode 2, its own credential store holding the imported credentials), the files of its own session, the user's SSH folder (read-only) and SSH agent socket, decrypted secrets of the runtime directory (read-only) and, for Claude Code, the user's personal plugins (read-only). The agent SHALL be able to change pages only through the session's own socket.

#### Scenario: Direct write is refused
- **WHEN** the agent tries to write a file in the vault folder with its own tools
- **THEN** the write SHALL fail and the page SHALL stay unchanged

#### Scenario: No bubblewrap
- **WHEN** `bwrap` is missing or user namespaces are disabled
- **THEN** starting a session SHALL fail with a message naming the cause

#### Scenario: Sandbox turned off
- **WHEN** the user set `agent.sandbox = "none"` in the daemon config
- **THEN** sessions SHALL start without the sandbox and each SHALL show a warning

#### Scenario: A vault that would expose the daemon's own files
- **WHEN** a session is started on a vault that is, holds or lies inside the agent homes, the daemon's config, data, runtime or socket directory, or the directory of an agent's login file, or that is or holds the user's home directory
- **THEN** starting SHALL be refused with a message naming what the vault overlaps, and no agent SHALL be started

### Requirement: The agent can search the web and run commands

Of its own tools the agent SHALL get only the shell and the web (search and fetching a page); its tools for reading and writing files SHALL stay denied. Each use SHALL be a permission request answered by the vault's agent permission: under `auto` every request SHALL be allowed without asking, whatever the tool (shell commands with or without the sandbox, the web, the user's own MCP servers, tools Cerbo does not recognise); under `read` and `approve` the person SHALL be asked. The answer SHALL allow only this one use.

#### Scenario: Web search under auto
- **WHEN** an agent in an `auto` vault searches the web
- **THEN** the search SHALL run without an approval card

#### Scenario: Command under auto in the sandbox
- **WHEN** an agent in an `auto` vault running under bwrap runs `ls`
- **THEN** the command SHALL run without an approval card and SHALL NOT be able to change the vault folder

#### Scenario: Command under auto without the sandbox
- **WHEN** `agent.sandbox = "none"` and an agent in an `auto` vault runs a command
- **THEN** the command SHALL run without an approval card

#### Scenario: The user's own MCP tool under auto
- **WHEN** an agent in an `auto` vault calls a tool of one of the user's own MCP servers
- **THEN** the call SHALL run without an approval card

#### Scenario: Command under approve
- **WHEN** an agent in an `approve` vault runs `ls`
- **THEN** an approval card with the command SHALL be shown first

### Requirement: A vault cannot configure its agent

The daemon SHALL start each agent so that files inside the vault cannot add tools, define MCP servers (a server named `cerbo` included), change the agent's permissions or choose its permission mode. A session SHALL get the `cerbo` server the daemon passes; besides it, OpenCode and Claude Code SHALL get only those MCP servers of the user's own setup on this host that the vault's `mcp.toml` switches on, and Codex and Antigravity SHALL get no host-configured MCP servers. For OpenCode the vault's `opencode.json` and `.opencode/` SHALL NOT be read. For Claude Code the session SHALL use only the agent home's user settings, and SHALL be put into its `default` permission mode when it starts, never `bypassPermissions`.

#### Scenario: Hostile vault configuration
- **WHEN** a vault holds a `.mcp.json` with a server named `cerbo` and `.claude/settings.json` and `.claude/settings.local.json` asking for `bypassPermissions`
- **THEN** that server SHALL NOT be started and the session SHALL start in `default` mode

### Requirement: The session socket is agent-only

Every connection on a session's socket SHALL count as an agent bound to the session's vault, whatever its hello says.

#### Scenario: Agent cannot pose as the app
- **WHEN** a process in the sandbox connects to the session socket and says it is the app
- **THEN** the daemon SHALL treat it as an agent of that vault and refuse approval answers

### Requirement: Starting a session

Creating a session SHALL answer at once with the session in the `starting` state. The agent SHALL be started in the background and the session SHALL become `idle`, or `failed` with the reason, as a `state` event of its feed. A message SHALL be refused while the session is starting. A session that is ended while it starts SHALL stay ended, and its agent SHALL be stopped. A session SHALL NOT be started twice at once: a second request to resume a session that is running or starting SHALL be refused.

#### Scenario: Slow agent
- **WHEN** an agent takes a minute to start
- **THEN** the request that created the session SHALL have been answered at once, and the session SHALL become `idle` when the agent is ready

#### Scenario: Two windows resume the same session
- **WHEN** two requests to resume the same session arrive together
- **THEN** exactly one SHALL start an agent and the other SHALL be refused

#### Scenario: End during start
- **WHEN** the user ends a session while its agent is still starting
- **THEN** the session SHALL end, the agent SHALL stop, and the session SHALL NOT become `idle` afterwards

#### Scenario: Agent dies while loading
- **WHEN** the agent exits while the daemon loads its earlier session
- **THEN** the session SHALL be `failed` with how the agent ended

### Requirement: Cancel wins over a permission request

When the user cancels a turn, every permission request of that turn that is open, queued or arrives while the turn is being cancelled SHALL be answered to the agent as cancelled and SHALL NOT show a card.

#### Scenario: Request during cancel
- **WHEN** the agent asks for a permission after it was told to cancel
- **THEN** no approval card SHALL appear and the agent SHALL be answered `cancelled`

### Requirement: A client that falls behind catches up

A client whose events were dropped because it read too slowly SHALL be sent a `resync` event, and SHALL then read the session list, the feed after the last event it holds and the approvals again.

#### Scenario: Slow window
- **WHEN** an agent writes far more events than a window reads in time
- **THEN** the window SHALL receive `resync` and show the whole feed after it reads again

### Requirement: Interrupted sessions end

A stored session whose record says it was starting, idle or working while no process of the daemon runs it (the daemon stopped or crashed) SHALL get a final `state` event `ended` with the reason `daemon restarted`, once, when the daemon starts, so every client agrees on how it ended.

#### Scenario: Crash in the middle of a turn
- **WHEN** the daemon restarts after a crash during a turn
- **THEN** the session SHALL be listed as ended and its feed SHALL end with `ended`, reason `daemon restarted`

### Requirement: What an agent sends is bounded

The daemon SHALL cut a message or thought chunk, a tool call title and a tool call id to a fixed size per event, SHALL end a session with an error when its stored feed reaches 64 MiB, SHALL read only the end of a feed to resume a session, and SHALL count the approval requests an agent has waiting per session (per vault for an agent on the main socket), not per connection.

#### Scenario: Many connections
- **WHEN** an agent opens many connections on its session socket and asks for changes under `approve`
- **THEN** all of them together SHALL have at most the daemon's limit of requests waiting, and further changes SHALL be refused at once

#### Scenario: Endless output
- **WHEN** an agent writes events until the feed reaches its limit
- **THEN** the session SHALL end with an error saying so and the agent SHALL stop

### Requirement: Sessions survive the window

A session SHALL keep running when the app window closes or the app quits. Reopening the app SHALL show the running session with everything said so far.

#### Scenario: Close and return
- **WHEN** the user closes the app while the agent works and opens it again
- **THEN** the panel SHALL show the same session and its new messages

### Requirement: Session history

Each session SHALL be stored with its messages, tool calls and outcomes, listed per vault, newest first, with a title taken from its first message. The user SHALL be able to delete a session.

#### Scenario: Reopen an earlier session
- **WHEN** the user picks an earlier session from the list
- **THEN** its messages SHALL be shown and the user SHALL be able to continue it if the agent supports resuming, and otherwise start a new one with its transcript as context

### Requirement: Stop and cancel

The user SHALL be able to cancel the agent's current turn and to end a session. Ending SHALL stop the agent process. Pending approvals of the session SHALL be rejected.

#### Scenario: Cancel a turn
- **WHEN** the user cancels while the agent is working
- **THEN** the agent SHALL stop the current turn and the session SHALL stay open

### Requirement: Agent failures are reported

If the agent process exits or fails to start, the session SHALL show the reason (including the tail of its error output) and offer to start a new session. It SHALL NOT retry by itself.

#### Scenario: Agent crashes
- **WHEN** the agent process exits during a turn
- **THEN** the session SHALL show that it stopped, with the reason

### Requirement: Headless run

`cerbo agent run --vault <vault> [--agent opencode|claude|agilo|codex|antigravity] "<prompt>"` SHALL start a session, send the prompt, wait for the turn to finish, print the agent's final answer, and exit 0 on success. Under `approve`, approvals SHALL follow the daemon's approval rules (wait for any client, reject at the deadline); under `read` and `auto` it SHALL need no person. `--json` SHALL print the transcript as JSON.

#### Scenario: Interrupted command
- **WHEN** `cerbo agent run` is interrupted with `SIGINT` or `SIGTERM`, or is killed
- **THEN** the turn SHALL be cancelled where possible and the session SHALL end, and no agent SHALL be left running for it

#### Scenario: Cron job
- **WHEN** a cron job runs `cerbo agent run --vault Notes "Summarize today's inbox page"` on an `auto` vault with no app open
- **THEN** the command SHALL finish, print the summary, and any page changes SHALL be in the change log

#### Scenario: Approve mode with nobody there
- **WHEN** the same command runs on an `approve` vault and no client answers
- **THEN** the request SHALL be rejected at the deadline and the command SHALL report the rejection and exit non-zero

### Requirement: List and stop from the CLI

`cerbo agent list` SHALL show running sessions with vault, agent and state. `cerbo agent stop <session>` SHALL end one.

#### Scenario: Stop a runaway session
- **WHEN** the user runs `cerbo agent stop` for a running session
- **THEN** the session SHALL end and its agent process SHALL stop

### Requirement: Context of a message

A context entry SHALL name an object by its UUID and title and MAY carry a quote, and a quote MAY carry the person's comment on it. An entry without a quote SHALL be given to the agent as the object: embedded where the agent takes embedded context and the object can be read as text, else as a link to its `cerbo://<vault>/<uuid>` IRI. An entry with a quote SHALL be given as a text block holding the quote and its source: the object's title and IRI, or "the agent chat" when it names no object, followed by the comment when there is one. An entry with neither a valid UUID nor a quote SHALL be left out. Old events without quotes SHALL still be read.

#### Scenario: Quote from a page
- **WHEN** a message carries the quote "net 30 days" from the page "Vendor onboarding"
- **THEN** the agent SHALL receive a text block with the quote, the title "Vendor onboarding" and the page's IRI, and not the whole page

#### Scenario: Quote from the chat
- **WHEN** a message carries a quote with no object
- **THEN** the agent SHALL receive the quote marked as coming from the agent chat

#### Scenario: Commented quote
- **WHEN** a message carries the quote "net 30 days" from "Vendor onboarding" with the comment "too long"
- **THEN** the agent SHALL receive one text block with the title, the page's `cerbo://<vault>/<uuid>` IRI, the quote and the comment

### Requirement: An object change carries its files' texts

When an agent's write to a diffable object is applied, the `page_changed` event of its session SHALL carry `files`: each text file whose text the write changed, with `path`, `before` (empty for a new file) and `after`. The files SHALL be left out for an attachment, for an object moved to the trash, and when the text files are larger than 256 KiB together. Older feeds SHALL still be read.

#### Scenario: An older feed is read
- **WHEN** a feed holds a `page_changed` event with the older `before` / `after` of `page.md` and no `files`
- **THEN** it SHALL be read as one file `page.md` with those texts

#### Scenario: An edit carries before and after
- **WHEN** an agent edits a note whose text is "a b c" to "a x c"
- **THEN** the `page_changed` event SHALL carry one file `page.md` with `before` "a b c" and `after` "a x c"

#### Scenario: A new note starts empty
- **WHEN** an agent creates a note with the text "hello"
- **THEN** the `page_changed` event SHALL carry `page.md` with `before` "" and `after` "hello"

#### Scenario: A database edit carries its table
- **WHEN** an agent adds a row to the table "Tasks" of a database
- **THEN** its `page_changed` event SHALL carry `tables/Tasks.csv` with the table's text before and after

### Requirement: Codex sign-in

Codex SHALL count as signed in in `agent_list` when `$CODEX_HOME/auth.json` (or `$HOME/.codex/auth.json` when `CODEX_HOME` is unset) is a file. A Codex session SHALL bind that login file at `~/.codex/auth.json` in the agent home (or link it without the sandbox), set `CODEX_HOME` to the agent home's `.codex`, and launch `codex-acp` without arguments. Without a login, starting a session SHALL fail with "Codex is not signed in" and the `codex login` hint.

#### Scenario: Signed in Codex
- **WHEN** `~/.codex/auth.json` exists and `codex-acp` is available
- **THEN** Codex is listed with `logged_in` true and a session starts with the file at the agent home's `.codex/auth.json`

#### Scenario: Signed-out Codex
- **WHEN** `codex-acp` is available but no auth file exists
- **THEN** Codex is listed with `logged_in` false and session creation fails with the `codex login` hint without recording a session

### Requirement: Antigravity sign-in and token hand-off

Antigravity SHALL count as signed in when its token file `~/.gemini/antigravity-cli/antigravity-oauth-token` exists or the OS credential store has its entry (Secret Service service `gemini`, account `antigravity`). At session start, if the host token file exists it SHALL be used as the login file; otherwise the token from the credential store SHALL be copied into the agent home's `.gemini/antigravity-cli/antigravity-oauth-token` (mode 0600) before launch, keeping a newer token already there. Antigravity sessions SHALL set `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1` so the sandboxed CLI reads the file rather than the host keyring. Without either login, starting a session SHALL fail with "Antigravity is not signed in" and the `agy` sign-in hint. The token bytes SHALL never appear in logs, events, errors or the web view.

#### Scenario: Antigravity signed in through the credential store
- **WHEN** no token file exists, the credential store has the Antigravity entry and `agy` is available
- **THEN** Antigravity is listed with `logged_in` true, a session writes the token into the agent home before launch, and the ACL message reaches the session

#### Scenario: Antigravity token file
- **WHEN** `~/.gemini/antigravity-cli/antigravity-oauth-token` exists
- **THEN** a session uses that file (bind-mounted in bwrap, linked without the sandbox)

#### Scenario: Antigravity signed out
- **WHEN** `agy` is available but neither the token file nor the credential-store entry exists
- **THEN** Antigravity is listed with `logged_in` false and session creation fails with the `agy` sign-in hint without recording a session

### Requirement: Codex and Antigravity login stores are private

Host file tools SHALL never read, list or write inside `$CODEX_HOME` (or `~/.codex` when unset) or `~/.gemini/antigravity-cli`, and a vault SHALL NOT be, hold or lie inside those directories or another agent's login directory.

#### Scenario: Reading a login store is refused
- **WHEN** an agent uses host file tools on a file in `~/.codex` or `~/.gemini/antigravity-cli` while a covering host path is allowed
- **THEN** the call is refused as a private place of Cerbo and its agents

### Requirement: OpenCode sign-in detection

OpenCode SHALL count as signed in in `agent_list` when `$XDG_DATA_HOME/opencode/auth.json` (or `$HOME/.local/share/opencode/auth.json` without `XDG_DATA_HOME`) is a file, or when `opencode.db` in the same directory exists and is non-empty.

#### Scenario: Legacy login file
- **WHEN** `auth.json` exists and `opencode.db` does not
- **THEN** OpenCode is listed with `logged_in` true

#### Scenario: OpenCode 2 database login
- **WHEN** `auth.json` does not exist and `opencode.db` exists with non-zero size
- **THEN** OpenCode is listed with `logged_in` true

#### Scenario: Neither login store
- **WHEN** neither `auth.json` nor a non-empty `opencode.db` exists
- **THEN** OpenCode is listed with `logged_in` false, and starting a session fails with "OpenCode is not signed in" and the `opencode auth login` hint

### Requirement: OpenCode model credentials reach the agent

At OpenCode session start, the daemon SHALL copy OpenCode's stored model credentials from the host into the agent's own home using OpenCode's credential export and import commands when available, without starting or calling the user's background service, without loading project configuration or the user's global OpenCode config and MCP servers, and without mounting or copying the user's `opencode.db`.

#### Scenario: Signed in only through OpenCode 2 database
- **WHEN** `auth.json` is absent, the host's OpenCode credential database holds model credentials and OpenCode supports `auth export`/`auth import`
- **THEN** those model credentials are imported into the agent home's own OpenCode store before the agent starts, session creation succeeds, and no `auth.json` from the host is bound or linked into the agent home

#### Scenario: Only MCP credentials stored
- **WHEN** credential export succeeds but every exported credential belongs to an MCP server (`integrationID` starting with `mcp_`) and there is no legacy `auth.json` fallback
- **THEN** session creation fails with "OpenCode is not signed in" and the `opencode auth login` hint, and no session is recorded

#### Scenario: Import into the agent home fails
- **WHEN** model credentials are exported but OpenCode's credential import into the agent home fails or times out
- **THEN** session creation fails with an error naming the import failure, and no session is recorded

#### Scenario: Export unsupported falls back to auth.json
- **WHEN** `opencode auth export` is unsupported or fails and `$XDG_DATA_HOME/opencode/auth.json` is a file
- **THEN** the session starts with the legacy login file (bind-mounted in the sandbox, symlinked into the agent home without the sandbox)

#### Scenario: Host OpenCode database stays outside the sandbox
- **WHEN** an OpenCode 2 session runs in the bubblewrap sandbox after credentials were imported
- **THEN** the agent's OpenCode data directory is its own agent home and the host's real `opencode.db` is not bound into the sandbox

### Requirement: OpenCode credential files are private

Host file tools SHALL never read, list or write inside `$XDG_DATA_HOME/opencode/` (or `$HOME/.local/share/opencode/`), including `opencode.db`, its WAL and SHM files and `auth.json`, even when a broader host path is allowed.

#### Scenario: Reading the OpenCode database is refused
- **WHEN** an agent uses host file tools on `opencode.db` or `auth.json` inside the OpenCode data directory while a covering host path is allowed
- **THEN** the call is refused as a private place of Cerbo and its agents

### Requirement: The agent knows the shared host paths

On the first message of a live session with host access on, the prompt SHALL
include a hidden text note before the person's text naming every shared path
and its mode (`read only` or `read and write`). With no shared paths it SHALL
say that every path asks the person first. The note SHALL NOT be part of the
message event.

#### Scenario: First message with host access on

- **WHEN** the vault has host access on with `/data/in` read-only and `/data/out` read-and-write, and the person sends the first message of a session
- **THEN** the agent SHALL receive a note naming both paths and their modes before the text

#### Scenario: On without paths

- **WHEN** host access is on with no allowed path and the person sends the first message
- **THEN** the note SHALL say that every path asks the person first

#### Scenario: Hidden from the feed

- **WHEN** a message was sent with a host access note
- **THEN** the feed SHALL show only the person's text and context

### Requirement: Host access changes are told with the next message

When the vault's host access differs from what the live session was last told
(turned on or off, a path added or removed, or a mode changed), the next
message SHALL carry a hidden note before the person's text with the new list.
Turning it off after it was on SHALL say files outside the vault are not
shared. No note SHALL be added when nothing changed or while host access is
off and was never on. The note SHALL reach every agent, Agilo included.

#### Scenario: Path added or its mode changed

- **WHEN** the person adds `/data/reports` read-only or changes `/data/in` to read-and-write during a session and sends a message
- **THEN** the agent SHALL receive a note with the new list before the text

#### Scenario: Access removed

- **WHEN** host access was on and the person removes the last path or turns host access off, then sends a message
- **THEN** the agent SHALL receive a note saying the path is no longer shared or host access is off

#### Scenario: Nothing changed

- **WHEN** the person sends another message without changing host access
- **THEN** the agent SHALL receive no host access note

#### Scenario: Off from the start

- **WHEN** host access is off and has never been on in a live session and the person sends the first message
- **THEN** the agent SHALL receive no host access note

#### Scenario: Every agent including Agilo

- **WHEN** any agent, Agilo included, runs a session where host access is on or changes
- **THEN** the note SHALL reach it in the prompt before the person's text

### Requirement: A message names its stored files

The text an agent gets for a message with attachments SHALL end with one line per attachment giving its name, media type, size and the path of the stored file, whatever form the attachment itself is given in.

#### Scenario: Picture given as an image block
- **WHEN** a message carries `shot.png` and the agent takes images
- **THEN** the agent SHALL receive the image block, and the message text SHALL name `shot.png` and the path of the stored file

#### Scenario: No attachments
- **WHEN** a message carries no attachment
- **THEN** its text SHALL be unchanged

### Requirement: A chosen model or effort becomes the default

Changing the model or effort of a session SHALL also store the choice as that agent's default, merged with its other stored defaults, so every new session of the agent starts with the last chosen model and effort. The session SHALL be changed first, and a choice the agent did not offer SHALL NOT be stored as a default.

#### Scenario: Switch the model and keep it

- **WHEN** the person picks another model in the header of a session whose agent default effort is "high"
- **THEN** the session SHALL use the new model, and the agent's default model SHALL become it while its default effort stays "high"

#### Scenario: Switch the effort

- **WHEN** the person picks another effort in the header of a session
- **THEN** the session SHALL use it, and it SHALL be the agent's default effort for new sessions

#### Scenario: The session change fails

- **WHEN** the agent refuses the change of the session's model
- **THEN** the panel SHALL show the error and no default SHALL be stored

### Requirement: The agent knows what is open

A message MAY carry what is open in the sending window: the main-area object and the sidebar view, each by UUID, title and type. The agent SHALL receive a note naming them as `[title](cerbo:///<uuid>)` links before the text on the first message of a live session and whenever it differs from what the session was last told, and no note otherwise. The note SHALL NOT be part of the message event.

#### Scenario: First message
- **WHEN** the page "Vendor onboarding" is open in the view "Work" and the person sends the first message of a session
- **THEN** the agent SHALL receive a note with `[Vendor onboarding](cerbo:///<uuid>)` and `[Work](cerbo:///<uuid>)` before the text

#### Scenario: Nothing changed
- **WHEN** the person sends a second message with the same page and view open
- **THEN** the agent SHALL receive no note

#### Scenario: Page changed
- **WHEN** the person opens the page "Index" and sends another message
- **THEN** the agent SHALL receive a note naming "Index"

#### Scenario: Nothing open
- **WHEN** no object is open and the person sends the first message
- **THEN** the note SHALL say that no object is open

#### Scenario: Hidden from the feed
- **WHEN** a message was sent with a note
- **THEN** the feed SHALL show only the person's text

### Requirement: Attachments of a message

A message MAY carry attachments: files with a name, a media type and their bytes. The daemon SHALL refuse a message with more than 10 attachments, with an attachment over 10 MiB or with more than 20 MiB of attachments, and SHALL say which limit was passed. The daemon SHALL keep the attachments of a session in a private directory beside the session's feed, outside the vault, and SHALL remove it when the session is deleted. The feed SHALL record each attachment of a message by name, media type and size, without its bytes; old feeds without attachments SHALL still be read.

The agent SHALL get each attachment in the form it declared it takes: a picture as an image block when it takes images, audio as an audio block when it takes audio, a text file as an embedded text resource when it takes embedded context. Any other attachment, and one whose form the agent does not take, SHALL be given as a resource link to the stored file's `file://` path with its name, media type and size. The sandbox SHALL let the agent read the session's attachments and nothing else of the session store.

#### Scenario: Picture for an agent that takes images
- **WHEN** a message carries `shot.png` and the agent declared `image`
- **THEN** the agent SHALL receive an image block with the picture's bytes and media type

#### Scenario: Picture for an agent that does not take images
- **WHEN** a message carries `shot.png` and the agent did not declare `image`
- **THEN** the agent SHALL receive a resource link named `shot.png` to a `file://` path that holds the picture

#### Scenario: Text file
- **WHEN** a message carries `notes.txt` and the agent declared `embeddedContext`
- **THEN** the agent SHALL receive an embedded resource with the file's text

#### Scenario: PDF
- **WHEN** a message carries `report.pdf`
- **THEN** the agent SHALL receive a resource link to the stored file, with `application/pdf` and its size

#### Scenario: Read the link in the sandbox
- **WHEN** a sandboxed agent reads the path of a resource link it got
- **THEN** it SHALL read the file, and it SHALL NOT be able to read the session's feed

#### Scenario: Too much
- **WHEN** a message carries 21 MiB of attachments
- **THEN** the daemon SHALL refuse it, name the 20 MiB limit, and the agent SHALL get nothing

#### Scenario: Delete the session
- **WHEN** a session with attachments is deleted
- **THEN** its attachment files SHALL be gone

### Requirement: OpenCode provider configuration is a login source

OpenCode SHALL count as signed in in `agent_list` when its global
`$XDG_CONFIG_HOME/opencode/opencode.json` (or `~/.config/opencode/opencode.json`)
holds a non-empty `provider` or `providers` object, even when `auth.json` and
`opencode.db` are absent. Session creation SHALL accept that provider
configuration as a login source when no exported database credentials and no
legacy `auth.json` exist.

#### Scenario: Provider config only
- **WHEN** OpenCode has no `auth.json` and no `opencode.db` but `opencode.json` has a `providers` entry
- **THEN** `agent_list` reports OpenCode signed in and a session starts

#### Scenario: No login source at all
- **WHEN** `auth.json` and `opencode.db` are absent and `opencode.json` has no non-empty provider section
- **THEN** OpenCode is reported as not signed in and starting a session fails with the standard hint

### Requirement: OpenCode provider configuration reaches the agent

Before an OpenCode session starts, the daemon SHALL write the host's `provider`
and `providers` sections into the agent home's own
`$XDG_CONFIG_HOME/opencode/opencode.json` with mode 0600, resolving every
`{file:PATH}` reference in those sections to the referenced file's content on
the host. It SHALL NOT copy the rest of the host config (`mcp`, `plugin`,
`command`, `agents`, `skills`) and SHALL remove a stale agent-home config when
the host has no provider sections.

#### Scenario: File-backed provider key in the sandbox
- **WHEN** the host config has `providers.opencode-go.settings.apiKey = "{file:/home/user/.config/opencode/key}"` and the session runs under bubblewrap
- **THEN** the agent home's `opencode.json` contains that key's content under the same provider, is owner-only, and the host home and key path are not bound into the sandbox

#### Scenario: Rest of the host config stays out
- **WHEN** the host `opencode.json` also has `mcp`, `plugin` and `command` sections
- **THEN** the agent home's config has only `provider`/`providers`
- **AND** MCP servers still come only from the existing switched table

#### Scenario: Stale config removed
- **WHEN** an agent home has provider config from an earlier session and the host now has none
- **THEN** the next session start removes the agent home's `opencode.json`

#### Scenario: Stale stored credential for a configured provider
- **WHEN** the host config gives `providers.opencode.settings.apiKey` and the agent home's `opencode.db` still holds an old credential for `opencode`
- **THEN** session start removes that stored credential before launching the agent, so the configured key authenticates the provider
