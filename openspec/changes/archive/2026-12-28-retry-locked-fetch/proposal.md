# Proposal: Retry a fetch that meets another one

## Why

cerboid fetches a vault as soon as it opens it, and then on a timer. `cerbo
git sync` fetches the same repository from its own process. When both update
`refs/remotes/origin/*` at the same moment, git's ref lock lets one through
and the other fails with "failed to lock file …/main.lock". The person sees
sync fail although nothing is wrong, and a daemon test that makes the same two
fetches fails now and then.

## What Changes

- A fetch that finds a remote-tracking ref locked by another process waits a
  moment and tries again, for about two seconds.
- After that it fails with the same message as before.

## Non-goals

- Other failures (network, credentials) are not retried.
- Lock files are never deleted: Cerbo cannot know that their owner is gone.
- Push is unchanged.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `vault-git`: a fetch waits for another fetch of the same vault.

## Impact

- `core/src/git/fetch.rs`, used by the daemon, the CLI and the desktop app.
