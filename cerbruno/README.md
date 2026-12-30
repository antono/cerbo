# cerbruno

An experimental native desktop app for Cerbo vaults, drawn on the GPU with
[Rune](https://github.com/anomalyco/rune): no webview, no HTML. It lives beside
`cerbo-desktop`, which stays the main app, and uses the same `core` library.

It opens a vault, shows its tree, and edits Markdown pages with live preview:
the syntax is hidden except on the lines you edit. It saves after a short pause,
before you open another page and before the window closes. If the page changed on
disk meanwhile, it writes nothing and asks which version to keep.

## Run

In the dev shell, from this directory (it is a Cargo workspace of its own):

```bash
cargo run --release                                  # the last active vault
cargo run --release -- --vault path/to/notes.cerbo
cargo test
cargo run --release --example typing                 # typing latency
```

`--page <uuid>` opens a page. `--snap view.png` draws one view into a file and
needs no display (`--theme dark|light`, `--size 1100x760`, `--scale 2`,
`--settle`).

Rune loads Wayland, X11, Vulkan and font libraries at run time. `run.sh` gives
their path to the program, and `cargo run` and `cargo test` use it. To start the
built binary by hand: `./run.sh target/release/cerbruno`.

## Measurements

2026-12-30, Ryzen 9 7900X with its integrated GPU, release build, the tutorial
vault, a headless Wayland compositor at 1100×760. `cerbo-desktop` is 0.2.21.

| | cerbruno | cerbo-desktop |
|---|---|---|
| Window opens | 43 ms | 130 ms |
| Page text is on screen | 105 ms | 655 ms |
| Memory (PSS, all processes) | 140 MiB | 332 MiB |
| Program | 59 MiB | 49 MiB |
| Program with its libraries | about 493 MiB | 1237 MiB |

Medians of 4 starts with warm file caches; the first start of cerbruno used 249 MiB.
The two apps do not do the same work: `cerbo-desktop` has far more features, its
number includes the `cerboid` daemon, and it opened a shorter page. The size of
cerbruno is an estimate, because it has no Nix package yet: 248 MiB of it is
ONNX Runtime, which `core` uses for semantic search.

One typed character, from the key to a painted frame, without the GPU:

| Page | Parsing | Median | 95th percentile |
|---|---|---|---|
| 5 KB | 0.3–0.6 ms | 0.4 ms | 0.5 ms |
| 50 KB | 1 ms | 2.4 ms | 3.2 ms |
| 200 KB | 4 ms | 10–11 ms | 11–13 ms |

**The goal of 8 ms at 200 KB is missed.** The next step is to parse only what
changed, see the design of the change `add-cerbruno-native-ui`.

## Limits

- Only pages open. Databases, canvases and attachments show a notice.
- Tables are shown as text in a monospace font, images as their Markdown.
- Links are styled, but a click does not follow them.
- No search, agent panel, git, settings, or creating, renaming and moving pages.
- `--snap` draws no emoji, because it does not wait for the system fonts. The
  window does.
- Linux only, with no Nix package and no CI job.

`assets/IBMPlexMono-Regular.ttf` is under the SIL Open Font License, see
`assets/IBMPlexMono-LICENSE.txt`.
