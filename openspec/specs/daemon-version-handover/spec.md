# daemon-version-handover Specification

## Purpose

Lets an updated Cerbo client replace a running cerboid of an older protocol version without the user's help.

## Requirements

### Requirement: Replace an older daemon
When a client finds a running cerboid whose protocol version is lower than its own, it SHALL ask that daemon to exit, wait up to 10 seconds for it to exit, then start its own cerboid and connect to it. The user SHALL NOT need to stop the daemon by hand.

#### Scenario: Desktop after an update
- **WHEN** the desktop app of protocol 14 starts while a cerboid of protocol 7 runs
- **THEN** the old cerboid exits, a new cerboid starts, and the app works with it

#### Scenario: Two clients at once
- **WHEN** two updated clients start at the same time while an old cerboid runs
- **THEN** exactly one new cerboid runs afterwards and both clients are connected to it

### Requirement: Graceful exit on update
A daemon asked to exit for an update SHALL stop accepting connections, finish the writes in its queue, end agent sessions and reject pending approvals with the reason "Cerbo was updated", then exit.

#### Scenario: Pending write
- **WHEN** a page write is queued as the exit request arrives
- **THEN** the write is on disk before the daemon exits

### Requirement: Daemon too old to be asked
When the old daemon does not understand the exit request, the client SHALL send SIGTERM to the pid in the daemon's pid file, only after checking that this pid owns the daemon socket. If the daemon still runs after 10 seconds, the client SHALL fail naming the pid and telling the user to stop it.

#### Scenario: Pid file of another process
- **WHEN** the pid file names a process that does not own the socket
- **THEN** no signal is sent and the client fails naming the pid

### Requirement: Older client never replaces a newer daemon
When a client's protocol version is lower than the running daemon's, it SHALL NOT stop the daemon, and SHALL fail saying that this Cerbo is older than the running service and needs an update.

#### Scenario: Old CLI
- **WHEN** a `cerbo` of protocol 7 connects to a cerboid of protocol 14
- **THEN** it fails with that message and the daemon keeps running
