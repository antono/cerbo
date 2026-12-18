# Design: Agilo on Android

## Context

`add-agilo-agent` made Agilo an ACP child process started through the sandbox
plan, with `cerbo mcp` as a child of Agilo. On Android `cerboid` runs on a
thread of the app (`src-tauri/src/android.rs`); there is no binary to start.

## Decisions

### D1. An in-process ACP transport

`AcpClient` gets a second constructor, `in_process(start)`, that wires its
reader and writer to `tokio::io::duplex` pipes instead of a child's stdio;
the read and write loops become generic over `AsyncRead`/`AsyncWrite`. The
agent side is Agilo's existing `Agent` on a std thread: a bridge task turns
lines of the pipe into `Input::Line` and Agilo's output into lines. "Kill"
closes the pipes; the exit is reported when the thread ends. Stderr is a
ring the agent writes its warnings into.

### D2. Agilo never exits the process

`Agent::run` returns when its input closes, also in the middle of a turn
(`Wait::Closed`), instead of `std::process::exit`; `cerbo-agilo` exits after
it returns. Worker threads that are still waiting for the API or a tool are
left to end on their own and their reports are dropped.

### D3. The MCP server moves to `cerboid::mcp`

`cli/src/mcp.rs`, `mcp_guide.rs` and `guide/` move to `cerboid/src/mcp/`
(git mv), with `rmcp`. `run` keeps serving stdio; `serve(transport, link
args)` serves any transport. `cerbo mcp` calls it. The skill files test and
the guide paths follow the move.

### D4. `cerbo:in-process` MCP entries

Agilo's `McpHost` opens a connection through a connector. The default one
spawns the entry's command; when the command is `cerbo:in-process` it serves
`cerboid::mcp` over a duplex pipe on a runtime thread, with the entry's args
(`--vault`, `--socket`). Its lines reach Agilo through the same line channel
as a child's stdout, so the rest of the host is unchanged.

### D5. Choosing in-process Agilo

`sessions::Settings` gets `agilo_in_process: bool`, true on Android, false
elsewhere; tests set it on Linux to run the whole Android path, and
`CERBO_AGILO_IN_PROCESS=1` turns it on for a desktop daemon (the e2e spec
`agilo-in-process` runs the phone flow so). The agent picker lists only the
agents the daemon reports. With it the
registry has only Agilo (available, version of the crate, login file
`agilo.toml` in the config dir), the sandbox plan is skipped (`sandboxed:
false`, no warning: the app's sandbox is the boundary), and the session's MCP
entry is `cerbo:in-process` with the session socket.

## Risks / Trade-offs

- [The Android sandbox allows the agent everything the app can do] → Agilo has
  no file or shell tools; it reaches the vault only through the MCP server,
  which talks to the session socket and so to the agent level.
- [Moving the MCP server touches many files] → a pure move with the same
  tests; `cerbo mcp` tests (`cli/tests/daemon_mcp.rs`) run unchanged.

## Testing

- Daemon test on Linux with `agilo_in_process`: registry has only Agilo, a
  session answers through a mock API and runs a real `cerbo__list_pages`
  in-process, ending the session leaves the test process running.
- e2e `agilo-in-process` on a phone-sized window: set-up form reachable,
  ready after saving, an answer with `cerbo__list_pages`, only Agilo in the
  picker.
- Existing `cerbo mcp` and Agilo desktop tests unchanged.
- Cross-compile for `aarch64-linux-android` in `nix develop .#android`.
