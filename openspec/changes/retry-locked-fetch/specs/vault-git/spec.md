## ADDED Requirements

### Requirement: Fetches of one vault do not break each other
When a fetch finds a remote-tracking ref locked by another process, Cerbo SHALL wait and try again, for about 2 seconds in all, before it reports an error. It SHALL NOT delete the lock file, and SHALL NOT ask for credentials again. A failure to reach the remote or to sign in SHALL be reported at once.

#### Scenario: Sync while the daemon fetches
- **WHEN** the user runs `cerbo git sync` while cerboid fetches the same vault
- **THEN** both fetches SHALL succeed

#### Scenario: A lock that stays
- **WHEN** the lock file of a remote-tracking ref was left behind by a process that crashed
- **THEN** the fetch SHALL fail after about 2 seconds with an error that names the lock file, and the lock file SHALL stay
