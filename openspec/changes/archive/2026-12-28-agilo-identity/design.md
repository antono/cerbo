# Design: Agilo's identity

## Decisions

- **D1 SOUL.md where.** The default ships in the binary
  (`cerboid/src/agilo/SOUL.md`, `include_str!`); the vault root's `SOUL.md`
  replaces it whole (decided without the person, who was away: a file next to
  AGENTS.md, synced with the vault, is where they keep the other agent
  instructions). Order of the prompt: Agilo's fixed rules (tools, links),
  the soul, AGENTS.md, MCP instructions, the summary, the facts last (they
  change each turn; what comes before stays cacheable).
- **D2 Host.** The sandbox has its own UTS namespace, so the daemon passes
  its host name as `CERBO_HOST`; Agilo falls back to
  `/proc/sys/kernel/hostname`.
- **D3 Model switch** is a note before the next user text, not a system
  message mid-conversation (some chat templates refuse a system message
  that is not first).
- **D4 Compaction.** Estimate = 4 characters a token over the system
  prompt, tools and messages, or the API's last count when bigger. The
  messages before the current user message are written out as text (tool
  results cut to 2000 characters) and summarized in one request without
  tools; the summary (with earlier summaries folded in) goes into the system
  prompt. Nothing earlier than the current prompt: no cut can split a tool
  call from its result.
