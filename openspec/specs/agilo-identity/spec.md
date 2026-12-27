# agilo-identity Specification

## Purpose

TBD - created by archiving change agilo-identity. Update Purpose after archive.

## Requirements

### Requirement: Soul

Agilo's system prompt SHALL hold its SOUL: the vault root's `SOUL.md` when
it has text, else the default that ships with Agilo. The default SHALL state
its values (the person, life, knowledge, progress, science, learning and the
growth of the person it talks to; scientific method and humanism first), that
it reports problems, plans and actions openly and honestly, how its memory in
Cerbo works, and that it keeps notes about the person it talks to.

#### Scenario: The default

- **WHEN** the vault has no `SOUL.md`
- **THEN** the system prompt holds the default soul with its values

#### Scenario: The vault's own

- **WHEN** the vault root has a `SOUL.md`
- **THEN** the system prompt holds that text instead of the default

### Requirement: Session facts

Each request's system prompt SHALL end with the session's facts: the model
and effort, the API's host, the context window's size when known, the tokens
spent in the session, the host Agilo works on and today's date.

#### Scenario: Facts in the prompt

- **WHEN** Agilo asks the model in a session on host `beast` with model `x/think-137`
- **THEN** the system prompt names `x/think-137`, `beast` and the tokens spent so far

### Requirement: MCP instructions

The `instructions` an MCP server gives at `initialize` SHALL go into the
system prompt under the server's name.

#### Scenario: The memory index

- **WHEN** the cerbo server's instructions list the vault's memories
- **THEN** Agilo's system prompt holds that list

### Requirement: Model switch

When the person switches the session's model, Agilo's next message to the
model SHALL say from which model to which.

#### Scenario: Switched

- **WHEN** the model changes from `a` to `b` between two prompts
- **THEN** the next user message to the model starts with a note naming `a` and `b`

### Requirement: Compaction

Before a request whose context would exceed 80% of the window (128000 tokens
when the size is unknown), Agilo SHALL summarize the conversation before the
current prompt with the model, keep the summary in its system prompt instead
of those messages, and tell the person. A failed summary SHALL be reported
and the conversation kept.

#### Scenario: Nearly full

- **WHEN** the conversation before a prompt fills 85% of the window
- **THEN** Agilo asks for a summary, drops the earlier messages, keeps the summary in the system prompt and says so in the session
