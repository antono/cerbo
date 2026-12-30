# Design

## Context

`core` already gives everything a UI needs to read and write a vault, and `cerbo-desktop` calls it in-process. `cerboid` watches the vault for changes, so a second client that writes through `core` needs no new protocol.

[Rune](https://github.com/anomalyco/rune) is pre-release: it has no versions, changes many times a day, and must be pinned to a commit.

## Goals / Non-Goals

**Goals:**

- Find out whether Rune can carry Cerbo's editor, with numbers.
- Keep everything that is not drawing free of Rune, so the toolkit can be swapped.

**Non-Goals:**

- A shared component layer or design system.
- A viewer plugin contract (its own change, see the research).

## Decisions

### D1. Its own directory, its own workspace

`cerbruno/` is a Cargo workspace of one crate, with its own `Cargo.lock`, and uses `core` by path. Nothing in the main workspace refers to it.

Joining the main workspace was tried first. Cargo then needs every member's sources and every locked dependency, so each Nix build of `cerbo`, `cerboid` and `cerbo-desktop` would fetch Rune (a 322 MB repository) and rebuild on every `cerbruno` edit. The price of the split: the two lock files can drift. `cerbruno/Cargo.lock` started as a copy of the main one, and joins it if `cerbruno` becomes the main app.

### D2. One text field holding the raw Markdown

```
 page.md ──► TextEdit (raw text) ──► pulldown-cmark ──► spans, concealed ranges ──► field
                    ▲                                                                 │
                    └──────────────────────── typing ─────────────────────────────────┘
```

The page is one Rune `text_input` over the raw text. Each change is parsed with [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark), already used by `core`, and becomes display-only styling: `El::spans` for size, weight and colour, `El::conceal` to hide syntax. The model text is never transformed, which gives "The text is never rewritten" for free.

Alternatives:

- One field per Markdown block. Faster on long pages in Rune's own study, but selection, undo and arrows across blocks become our job.
- Rune's rich blocks and marks. They do not hold Markdown, so every save would rewrite the page.

### D3. Layers

| Module | Knows Rune | Does |
|---|---|---|
| `vault` | no | opens a vault, lists its tree, reads and saves pages |
| `worker` | no | one thread for all file work, in order |
| `preview` | no | text and selection in, styled and hidden ranges out |
| `app` | yes | state, view, input |

### D4. Conflict check before writing

A save reads the page again and compares it with the text that was opened or last saved. If they differ, nothing is written, the page stays open, and the person picks a version. A writer that lands between the check and the write can still be lost; `cerbo-desktop` has the same window.

### D5. Run-time libraries

Rune opens Wayland, X11, Vulkan and font libraries with `dlopen`, and on NixOS they are on no default path. `devenv.nix` puts their path in `CERBRUNO_LIBRARY_PATH`, and `cerbruno/run.sh`, Cargo's runner there, gives it to the program. Setting `LD_LIBRARY_PATH` for the whole shell would change what every other tool loads.

### D6. Tests

`vault` and `preview` have plain unit tests. The app is driven headlessly through Rune's `Runtime`, with no display and no WebDriver.

## Risks / Trade-offs

- [Rune breaks its API between commits] → one pinned revision; only `app` depends on it.
- [Typing in long pages is slow] → measured: 2.4 ms at 50 KB, 10–11 ms at 200 KB, so the 8 ms goal is missed there. Parsing is 4 ms of it. Next: parse incrementally, then fall back to one field per block.
- [Nothing in CI builds `cerbruno`, so a `core` change can break it] → accepted while it is experimental; a CI job comes with packaging.
- [Images and tables inside the text] → out of this change; Rune has inline images for a field, tables need research. Until then a table is monospace text with its inline syntax hidden.
