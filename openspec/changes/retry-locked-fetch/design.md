# Design: Retry a fetch that meets another one

## Decisions

- **D1 Retry in `git::fetch::fetch`.** Every fetch goes through it. A lock of
  Cerbo's own would not cover the user's `git fetch`, and one inside the
  daemon would not cover the CLI, which is another process.
- **D2 Only a held lock, known by its message.** libgit2 has a code for it,
  `GIT_ELOCKED`, but its ref update returns a plain -1 instead. So the error
  class (`Os`) and the two messages of its lock code are compared. Everything
  else, the network and credentials above all, fails at once as before. A
  lock file that cannot be created for another reason (no permission) has the
  same message: it is reported after the 2 seconds. If libgit2 changes the
  messages, the tests fail.
- **D3 Short and bounded.** A ref lock is held for milliseconds. The waits
  start at 50 ms and double up to 400 ms, for 2 seconds in all. A lock file
  left by a crashed process then still gives the error that names it.
- **D4 The whole fetch is repeated.** Objects already downloaded are kept, so
  a second round is cheap. The credentials of the first round are used again:
  nobody is asked twice.
