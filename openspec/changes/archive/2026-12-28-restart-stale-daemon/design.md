# Design

## Context

`core/src/rpc/client.rs` checks the daemon's protocol on connect and returns `ConnectError::VersionMismatch`. `client::admin(socket, AdminAction::Status)` works on daemons new enough to support admin lines (`AdminError::Unsupported` otherwise); `foreign_pid` reads the pid file.

## Decisions

### D1. Who replaces whom
Only a client whose protocol is higher than the daemon's replaces it. A client with a lower protocol fails with "this cerbo (protocol N) is older than the running cerboid (protocol M); update Cerbo". Equal protocols never trigger a handover.

### D2. Asking the old daemon to exit
1. `AdminAction::Shutdown { reason: "update", from_protocol }` when the daemon supports admin lines (the daemon exits only when `from_protocol` is higher than its own, so a request that reaches a new daemon started meanwhile by another client is only answered; a plain `stop` fallback for daemons without this line is sent only after `status` again reports the same old pid and a lower protocol): it stops accepting connections, drains the write queue, ends agent sessions and rejects pending approvals with reason "Cerbo was updated", then exits. The client waits up to 10 s for the socket to go away.
2. `AdminError::Unsupported` (too old): read the pid file (daemons that old wrote none: then the `cerboid` process behind the socket via `SO_PEERCRED`), check that pid owns the socket (on Linux via `/proc/<pid>/fd` or `SO_PEERCRED` on a test connection), send SIGTERM, wait up to 10 s.
3. Still running: fail with the current hint text, naming the pid.

Then the client starts cerboid as it does when none is running. Two clients racing: the existing start lock decides; the loser connects to the winner's new daemon.

### D3. Desktop
The desktop connect path uses the same client code, so the handover happens on app start. The app shows a short note "Restarted Cerbo's background service after an update" in its status area.

## Risks / Trade-offs
- [An agent session of the old daemon is cut] → it could not serve the new client anyway; the session ends with a clear reason.
