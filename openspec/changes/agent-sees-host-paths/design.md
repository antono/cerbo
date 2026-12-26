## Context

`Sessions::send` builds the ACP prompt blocks for every agent, Agilo included.
It already adds a hidden note when what is open in the window changes
(`agent-sees-open-object`). Host access is a per-vault setting in `agents.toml`
(`core::host_access::HostSettings { enabled, paths: [{path, write}] }`), read
fresh on every call, so a change applies immediately to host tool calls. The
agent has no way to know the list.

## Decisions

### D1: A hidden prompt note, tracked per live session

`Live` keeps `told_host: Option<HostSettings>`, like `told_open`. On `send`,
cerboid reads `agent::get_host(&ctx, vault)` and, when the effective setting
differs from what was last told, adds a text note to the prompt blocks before
the person's text. A new live session (start or resume) starts with nothing
told, so its first message gets the current state if host access is on. No
restart is needed: the setting is read on each message.

### D2: What the note says

When host access is on it names every allowed path with its mode (`read only`
or `read and write`), and says that other paths ask the person. With host
access on and no paths it says that every path asks. When host access is
turned off after being on, it says files outside the vault are no longer
shared. While host access is off and was never on, nothing is added. Comparing
disabled settings ignores their kept path list, so editing hidden paths while
off does not produce a note; turning it on reports the whole list.

### D3: Every agent, including Agilo

The note goes into the ACP prompt blocks in `build_prompt`, the same path as
the open-object note, so Claude, OpenCode and Agilo all receive it as text
before the person's message. It is not written into `UserMessage`, so the feed
shows only the person's words. Agilo's conversation keeps the note like any
other user text (compaction has the same caveat as the open note).

## Risks / Trade-offs

- A few dozen tokens on each host access change; none when unchanged.
- A long list of paths is repeated after a change; that is the point of the
  feature.
- A note can be lost by Agilo's compaction until the next change; the same
  accepted risk as the open-object note.
