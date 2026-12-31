# Development

## Environment

The development shell is [devenv](https://devenv.sh) (`devenv.nix`): Rust,
Bun, Tauri, WebKit, `tauri-driver` and the rest. The Nix flake (`flake.nix`)
builds and installs Cerbo and has no dev shell. `devenv.nix` takes its tools
from the nixpkgs revision in `flake.lock`, so the shell and `nix build` use
the same WebKitGTK and Rust, and `nix flake update` updates both.

```bash
devenv shell                      # enter the dev shell
devenv --profile android shell    # the same with the Android SDK, NDK and Rust target
nix flake show                    # list packages and checks
```

With [direnv](https://direnv.net/) installed, `direnv allow` loads the shell
automatically whenever you enter the directory.

Everything below runs inside that shell (or via
`devenv shell -- bash -c "<command>"`).

The task-by-task guide to the shell (worktrees, Android, changing it,
troubleshooting) is [devenv.md](devenv.md).

### Ports and git worktrees

Several checkouts of the repository (the main one and git worktrees, for
example one per coding agent) can run the dev server and the e2e suite at the
same time. On entry the shell runs `scripts/dev-ports.sh`, which gives the
checkout a slot and exports its ports:

| Variable | Used by | Port |
|---|---|---|
| `CERBO_DEV_PORT` | Vite dev server, Tauri's `devUrl` | 1420 + 10 × slot |
| `CERBO_DEV_HMR_PORT` | Vite HMR with `TAURI_DEV_HOST` | 1421 + 10 × slot |
| `CERBO_E2E_DRIVER_PORT` | `tauri-driver` of the e2e suite | 4444 + 10 × slot |
| `CERBO_E2E_NATIVE_PORT` | WebKitWebDriver behind it | 4445 + 10 × slot |
| `CERBO_CATALOG_PORT` | design system showcase | 6100 + 10 × slot |
| `CERBO_INSPECTOR_PORT` | WebKit inspector of `dev-debug` | 9222 + 10 × slot |

The main checkout is slot 0 and keeps the well-known ports. A worktree takes
the lowest free slot the first time its shell starts and keeps it: the slots
are files in `.git/cerbo-dev-ports/` of the main checkout, each holding the
path of its worktree, and a removed worktree frees its slot. `CERBO_PORT_SLOT`
set before the shell starts forces a slot. Outside the dev shell everything
uses the slot 0 ports.

devenv's own port allocation (`processes.<name>.ports.<port>.allocate`) is
not used for this: it only steps over ports that something listens on while
the shell is evaluated, and the WebDriver ports are taken only during a test
run, so two idle checkouts would get the same ones.

## Day-to-day commands

```bash
bun run tauri dev          # desktop app with hot reload
bun run dev-debug          # same, with the WebKit inspector on 127.0.0.1:$CERBO_INSPECTOR_PORT (9222)
cargo run -p cerbo -- vault list   # run the CLI from source
cargo check --workspace    # type-check all crates
bun run check              # svelte-check
```

Dependencies are managed with **bun** only (`bun add`, `bun add -d`,
`bun install`). After `package.json` or `bun.lock` changes, regenerate the Nix
manifest so `nix build` sees the same lockfile:

```bash
bunx bun2nix -o nix/bun.nix
```

## Building

Release builds go through Nix:

```bash
nix build .#cerbo            # CLI binary          -> result/bin/cerbo
nix build .#cerbo-desktop    # desktop app         -> result/bin/cerbo-desktop
nix build .#cerboid          # daemon              -> result/bin/cerboid
nix flake check              # Rust tests of the three packages, release workflow, version script, atomic writes, Home Manager module, daemon socket activation
```

The packages build without running the Rust tests, so installing Cerbo does
not wait for them. The tests are the flake checks `cerbo-tests` (the CLI and
core), `cerboid-tests` and `cerbo-desktop-tests`: always run
`nix flake check` before merging, or one of them with
`nix build .#checks.x86_64-linux.cerboid-tests -L`. They run again only when
the Rust source, `Cargo.lock` or the build settings change (the desktop's also
when the frontend does).

The e2e suite runs `result/bin/cerbo-desktop`: build it with
`nix build .#cerbo-desktop` (not `--no-link`) before `bun run test:e2e`, or
set `CERBO_DESKTOP_BIN`. It needs the daemon and the fake agent too: see
[End-to-end](#end-to-end).

## Tests

| Suite | Command | Notes |
|-------|---------|-------|
| Rust (core, CLI, daemon, desktop crate) | `cargo test --workspace` | core tests share temp dirs; add `-- --test-threads=1` when isolating a flaky one |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | `core/clippy.toml` forbids raw `fs::write` outside `fsio.rs` |
| Atomic-write guard | `python3 scripts/check-atomic-writes.py core/src` | the same rule without cargo; also a flake check |
| Frontend unit | `bunx vitest run` | `src/lib/**/*.test.ts`, `e2e/fixtures/*.test.ts` |
| Version script | `python3 -m unittest discover -s scripts -p 'test_version.py'` | also a flake check |
| Desktop end-to-end | `bun run test:e2e` | see below; `bun run test:e2e:parallel` is the faster way to run all of it |

### The native desktop

`desktop/test.sh` builds `cerbo-gtk` and runs its unit and e2e tests on
displays of their own (Xvfb), so nothing appears on yours and no vault of
yours is touched. More in [desktop/README.md](../desktop/README.md).

```bash
desktop/test.sh                    # everything
desktop/test.sh tree               # one area
desktop/test.sh --e2e window       # some e2e tests
nix build .#cerbo-gtk              # the package
```

### End-to-end

The e2e suite drives the built desktop app through `tauri-driver` and
WebKitWebDriver (both in the dev shell) with WebdriverIO:

```bash
nix build .#cerbo-desktop   # the app under test, at ./result
nix build .#cerboid -o result-cerboid   # the daemon the app starts
cargo build -p cerbo --bins # cerbo-fake-agent, the scripted ACP agent of the Agent tab specs
bun run test:e2e            # runs e2e/specs on Xvfb (CERBO_E2E_SHOW=1: on the real display)
```

A run starts its own `tauri-driver` and WebKitWebDriver on this checkout's
ports (see [Ports and git worktrees](#ports-and-git-worktrees)) and its own
Xvfb display, so runs in different worktrees do not meet. A second run in
the same checkout stops at once, saying that the port is taken.

`bun run test:e2e:parallel` runs the same suite split into four shards at
the same time, against the same binaries (about 4 minutes instead of 12). It
prints a line per finished spec file and then the failures; the full logs are
kept when something failed. `bun run test:e2e:parallel 2` takes another
number of shards, from 1 to 5: each needs a few CPU cores.

For day-to-day runs, `bun run test:e2e:local` (in the dev shell) builds the
three binaries with cargo instead and runs the suite against them; arguments
go to wdio (`bun run test:e2e:local --spec e2e/specs/vault/agent-panel.e2e.ts`).
After a small change that takes about a minute to build; `nix build` compiles
the project's own crates from the start every time. Run the `nix build` route
before merging: it tests the packaged app.

The Nix packages are built with [crane](https://github.com/ipetkov/crane)
(`nix/pkgs.nix`). Their Rust dependencies are built once for the whole
workspace (`cerbo-workspace-deps`), and only a change to `Cargo.lock`, a
`Cargo.toml` or the build settings repeats that dependency build; the three
packages then reuse it and compile only their own crates, and so do the test
checks. RocksDB is not compiled: on Linux oxigraph links the one of nixpkgs (the feature
`rocksdb-pkg-config` in `core/Cargo.toml`), so a Linux build outside the dev
shell needs RocksDB 9.10 or newer that `pkg-config` finds. Android compiles
oxigraph's bundled copy. The Rust dependency build sees only the Rust crates,
so an edit to the frontend or the docs does not rebuild it, and the frontend
package does not see the crates.

Each spec file gets temporary XDG config, cache, data and runtime
directories, and its own daemon (`cerboid`) on a socket in them; specs under
`e2e/specs/vault/` and `e2e/specs/editor/` also get a fresh copy of
`test-vault.cerbo/` (editor specs with a generated large page added), and specs under
`e2e/specs/migration/` an old-layout (`.cerbo/`) copy of it. Your own vaults,
settings and daemon are never touched. Set `CERBO_DESKTOP_BIN` to test another
binary, `CERBOID_BIN` and `CERBO_E2E_FAKE_AGENT` for the daemon and the fake
agent (by default they are looked for beside the desktop binary, in
`result-cerboid/` and in cargo's `target/`).

The Agent tab specs (`agent-*.e2e.ts`) talk to that daemon; specs with `agilo`
in their name get the built-in Agilo agent instead of the fake one. The fake agent
stands in for OpenCode and does what a script written by the spec says
(`writeAgentScript` in `e2e/session.ts`; the script format is documented in
`cerboid/src/bin/fake-acp-agent.rs`). The daemon runs it in the real
bubblewrap sandbox when `CERBO_BWRAP` names one that works here (the dev shell
sets it) and without the sandbox otherwise. Spec files with `no-agent` in
their name get a configuration in which no agent can be found.
CI runs the suite on pushes to `main` and on pull requests
(`.github/workflows/e2e.yml`).

### Real agents, without a prompt

`cerboid/tests/real_agents.rs` starts the real OpenCode and the real Claude
adapter (`claude-agent-acp`) the way the daemon does (bubblewrap, a fake home
with a placeholder login file) and checks `initialize`, `session/new` and that
the `cerbo` MCP server connects; no message ever goes to a model. The tests are
ignored by default:

```bash
cargo build -p cerbo
CERBO_REAL_CLAUDE_ACP=$(readlink -f $(command -v claude-agent-acp)) \
CERBO_REAL_OPENCODE=$(command -v opencode) \
  cargo test -p cerboid --test real_agents -- --ignored --nocapture
```

They also check the shares of the user's own setup: an MCP server in the fake
home (a Claude personal plugin, a user-scope Claude server, an OpenCode `mcp`
entry) must start, and one in a hostile vault's `.mcp.json` must not.
`CERBO_RECORD_DIR` keeps the recorded exchange; the Claude one is the replay
fixture `cerboid/tests/fixtures/acp/claude-agent-acp-<version>-session.jsonl`
(machine paths replaced by `/vault` and `/nix/store/cerbo/bin/cerbo`).

ssh with your real `~/.ssh` and ssh-agent from inside the sandbox (connects to
the host you name and runs `true`; `CERBO_HEADERS_HELPER` also runs an MCP
header helper and prints only whether it made a header):

```bash
CERBO_SSH_PROBE_HOST=beast \
  cargo test -p cerboid --test sandbox_bwrap -- --ignored --nocapture
```

`nixpkgs#claude-agent-acp` is unfree: build it with
`NIXPKGS_ALLOW_UNFREE=1 nix build --impure nixpkgs#claude-agent-acp`. Set
`CERBO_RECORD_DIR` to keep the recorded ACP exchange of each agent; the replay
fixtures under `cerboid/tests/fixtures/acp/` came from there (paths replaced,
long lists cut).

## Releases

Cerbo follows [semver](https://semver.org). `.github/workflows/release.yml` is
started by hand (workflow dispatch) with a bump: `auto` (the default), `patch`,
`minor` or `major`. It updates the version-bearing files, tags the commit,
builds the Linux `.deb` with the Tauri bundler inside the dev shell, generates
release notes and publishes a GitHub Release.

`auto` reads the [Conventional Commits](https://www.conventionalcommits.org)
since the last `v*` tag: a breaking change (`type!:` or a `BREAKING CHANGE:`
footer) is major, a `feat` minor, anything else patch. Before 1.0.0 each level
moves one down, as Cargo reads 0.x versions: breaking is minor, the rest patch.

`scripts/version.py` does the work and runs locally too:

```bash
python3 scripts/version.py next          # the release `auto` would publish
python3 scripts/version.py dev           # this checkout's build version
```

Builds between releases carry semver build metadata: commits since the
release, the commit and `dirty` for uncommitted changes, as in
`0.1.0+137.g03f65c3.dirty` (`cerbo --version`, About in the desktop app). A
Nix build counts the commits with the flake's `revCount` and
`release-rev-count` in `cli/Cargo.toml`. Nix gives no `revCount` for a
`github:` flake input or a tree with uncommitted changes: such a build shows
`0.1.0+g03f65c3` (`.dirty`). A cargo build asks `git describe` and always has
the count.

## Repository layout

```
core/        cerbo-core: vault store, RDF metadata, semantic index, search
cli/         the `cerbo` binary; cli/man/cerbo.md is the man page source
cerboid/     the daemon: vault owner, MCP server (`cerbo mcp`), agent sessions
src-tauri/   cerbo-desktop: Tauri commands, window, icons
desktop/     cerbo-gtk: the native desktop (GTK 4, libadwaita, relm4), its crates and e2e tests
src/         Svelte 5 frontend (CodeMirror editor, panels, hotkeys)
e2e/         WebdriverIO end-to-end suite
test-vault.cerbo/  fixture vault (flat layout) copied by the e2e suite
nix/         packages, Android shell profile, bun manifest
catalog/     design system showcase (`bun run catalog`)
scripts/     versioning, dev ports, screenshot and check scripts
build-support/  version code shared by the build scripts
devenv.nix   the development shell
docs/        this documentation
openspec/    feature proposals, designs and specs (archived once shipped)
```

The CLI man page is generated at build time from `cli/man/cerbo.md`; every
change to a command or flag goes there. The generated `cerbo.1` goes to
cargo's `OUT_DIR` and is not committed.

## Data on disk

Configuration lives in `$XDG_CONFIG_HOME/cerbo/`, caches in
`$XDG_CACHE_HOME/cerbo/`; `cerbo info` prints both. The full layout, including
what sits in a vault (`cerbo.toml`, `vault/`, `trash/`), is in [storage.md](storage.md).
