# Agent Instructions

## Guessing vs Asking

Never guess. Always ask the user if you cannot decide.

## OpenSpec Changes

Every feature (and every change of behaviour) starts as an OpenSpec change in
`openspec/changes/<name>/`: proposal, delta specs, design and tasks, made with
`openspec new change <name>` and the `openspec-*` skills. Write the change
first, then implement it task by task and tick `tasks.md` as you go. Only a
pure refactor, tooling or docs change goes without one.

When a change is finished — all tasks ticked and the verification green —
propose archiving it yourself with the `openspec-archive-change` skill (sync
its delta specs into `openspec/specs/`, move it to `openspec/changes/archive/`);
do not wait for the user to ask. Archive only after the user agrees.

## Development Environment (devenv)

The development shell is [devenv](https://devenv.sh) (`devenv.nix`). The
flake (`flake.nix`) only builds and installs Cerbo and has no dev shell;
`devenv.nix` takes its tools from the nixpkgs revision in `flake.lock`.

```bash
# Enter the development shell
devenv shell

# One command in it (from outside)
devenv shell -- bash -c "<command>"

# List the flake's packages and checks
nix flake show
```

How to work with it (worktrees, ports, the Android profile, changing the
shell, troubleshooting) is in [docs/devenv.md](docs/devenv.md): read it before
you start a dev server or the e2e suite, or change `devenv.nix`.

Agents should load `direnv` if they know how (e.g. by running `direnv allow` or
using a tool that supports it) as the project includes a `.envrc` file.

### Ports: one set per checkout

The shell gives every checkout (the main one and each git worktree) its own
ports, so agents on different branches run the dev server and the e2e suite
at the same time (`scripts/dev-ports.sh`). The main checkout keeps the
well-known ports; a worktree gets them shifted by 10 times its slot:

| Variable | Used by | Main checkout |
|---|---|---|
| `CERBO_DEV_PORT` | Vite dev server, Tauri's `devUrl` | 1420 |
| `CERBO_DEV_HMR_PORT` | Vite HMR with `TAURI_DEV_HOST` | 1421 |
| `CERBO_E2E_DRIVER_PORT` | `tauri-driver` of the e2e suite | 4444 |
| `CERBO_E2E_NATIVE_PORT` | WebKitWebDriver behind it | 4445 |
| `CERBO_CATALOG_PORT` | design system showcase | 6100 |
| `CERBO_INSPECTOR_PORT` | WebKit inspector of `dev-debug` | 9222 |

Never write one of these ports in a command, a config or a test: read the
variable. Run dev servers and e2e only from the dev shell of the checkout you
work in, and start the Tauri CLI with `bun run tauri` (it passes the port
on). An e2e run starts its own `tauri-driver` and WebKitWebDriver and stops
if its ports are taken; never stop a driver that another checkout started.

## Package Management

**ALWAYS use bun** for all package management tasks (installing, adding,
removing dependencies). Run them inside the Nix development shell:

```bash
# Native bun commands (inside the dev shell)
bun install
bun add <package>
bun add -d <package> # for dev dependencies

# Or via devenv shell (from outside)
devenv shell -- bash -c "bun install"
```

## Bun Nix Manifest

When `package.json` or `bun.lock` changes, regenerate `nix/bun.nix` from the
current lockfile with:

```bash
devenv shell -- bunx bun2nix -o nix/bun.nix
```

Use `bun install` first if the lockfile needs to be refreshed, then rerun the
command above so the generated Nix manifest stays in sync.

## Building the App

**ALWAYS use nix build** for release builds and to verify a change before it
merges (day-to-day cargo builds in the dev shell are fine):

```bash
# Build the CLI tool
nix build .#cerbo

# Build the Desktop App
nix build .#cerbo-desktop

# Build the daemon
nix build .#cerboid

# Before a merge: build the packages, then run the checks. The Rust tests are
# checks (cerbo-tests, cerboid-tests, cerbo-desktop-tests); a package build
# does not run them.
nix build .#cerbo .#cerbo-desktop .#cerboid
nix flake check
```

### Rust Workspace

The backend is split into four crates:

- `core`: Shared domain logic (indexing, renames, CRUD).
- `cli`: Standalone `cerbo` binary.
- `cerboid`: The daemon that owns the vaults, with the MCP server and the
  agent sessions.
- `src-tauri`: Desktop GUI (`cerbo-desktop`).

### Builds: a few at a time, cap the linkers, reuse targets

**At most three compiling builds per machine at a time, four jobs each.** Each
Rust link (`rustc`/`ld`) can take ~2 GiB, and `cargo` defaults to one job per
core, so a single default build on a machine with many cores can take tens of
GiB. Uncapped builds of several agents have run a machine without swap out of
memory, which kills the agents' sessions along with the builds. Three builds
with four jobs stay near 24 GiB. Treat this as a hard rule, not a suggestion.

- Every command that compiles Rust (`cargo build/test/run`, `nix build`, the
  e2e build scripts) goes through `scripts/build-slot.sh`. It takes one of three
  machine-wide slots or waits for one, sets `CARGO_BUILD_JOBS=4`, and gives the
  second and third slot only while 24 GiB are free:

  ```bash
  scripts/build-slot.sh cargo test --locked --no-run -p <crate> --test <name>
  scripts/build-slot.sh nix build .#cerbo --cores 4 --max-jobs 1
  ```

  From outside the dev shell:

  ```bash
  devenv shell -- scripts/build-slot.sh cargo check --locked -p <crate>
  ```

- `nix build` ignores `CARGO_BUILD_JOBS`: always pass `--cores 4 --max-jobs 1`.
- Never pass `-j` above 4 and never raise the number of slots
  (`CERBO_BUILD_SLOTS`) for one command.
- `flock /tmp/cerbo-build.lock`, the only lock before, is slot 1. A checkout
  without the script may still use it; it is counted, but waits for that slot.
- One build per target directory: cargo locks it, so a second one in the same
  checkout only wastes a slot. Several slots are for different checkouts, or
  for a cargo and a Nix build of one.
- Subagents are for reading/editing, not compiling: the parent runs the build
  after the edits are in.
- Hold a slot only to compile. Dev servers, the e2e driver and test runs go
  without one: build with `--no-run` in a slot, then run the tests.
- Prefer `cargo check` first (no linkers). Build/test only the crate/test you
  changed instead of `--all-targets` or the whole workspace.
- Reuse the worktree's existing target directory (`CARGO_TARGET_DIR=$PWD/target`,
  or the area's existing `target/<area>`; in `ui-toolkit-research` the
  `cerbruno` project keeps its own `cerbruno/target`). Do not create a fresh
  `target/<something>` per agent/subagent and never `rm -rf target`: every new
  target dir recompiles and relinks all dependencies.

### CLI usage (cerbo)

**ALWAYS run cargo commands inside the dev shell (`devenv shell`)**.

```bash
# Run the CLI tool for vault management (inside the dev shell)
cargo run -p cerbo -- vault list
cargo run -p cerbo -- vault add 'My Vault' /path/to/my-vault.cerbo

# Or via devenv shell (from outside)
devenv shell -- bash -c "cargo run -p cerbo -- vault list"
```

### CLI API Changes

Any change to the CLI API **MUST** be reflected in the man page. When adding,
removing, or modifying CLI commands or arguments, update the man page
accordingly. The man page ships with the `cerbo` CLI tool.

**Primary source: `cli/man/cerbo.md`** — edit this Markdown file only.
`build.rs` converts it at build time with the `mandown` program into
`cerbo.1` in cargo's `OUT_DIR`, and the `cerbo` Nix package installs that
page. Nothing generated is committed.

## UI Components (shadcn-svelte)

The design system is [shadcn-svelte](https://shadcn-svelte.com) (style
`vega`, see `components.json`) on bits-ui and Tailwind v4. Its components
live in `src/lib/components/ui/` and are added with its CLI, never written by
hand. The CLI does not read SvelteKit 3's `"extends": "$app/tsconfig"`, so
point `tsconfig.json` at `./.svelte-kit/tsconfig.json` while it runs and put
it back afterwards:

```bash
devenv shell -- bunx shadcn-svelte@latest add <component> -y --no-deps-install
```

The CLI writes `$lib/...` imports; this app imports through `#lib/*`
(`package.json` `imports`), with a file and its extension. Rewrite them in the
added files, e.g. `$lib/utils` → `#lib/utils.js` and
`$lib/components/ui/separator/index.js` → `#lib/components/ui/separator/index.js`.

Its colour tokens (`--color-popover`, `--color-accent`, ...) are mapped onto
the app's own variables in `src/app.css` (`@theme inline`); do not let the CLI
rewrite them. New UI uses these components (for a dropdown,
`#lib/components/OptionSelect.svelte`); no native `<select>`.

The widgets and their states are cataloged in the design system showcase:
`bun run catalog` (dev shell) serves it at http://localhost:6100 (in a
worktree at `$CERBO_CATALOG_PORT`), and its
sources live in `catalog/` (a standalone Vite page, not part of the app's
build). A widget change is looked at there in both themes before it ships.
Dialogs also share the global widget classes at the end of `src/app.css`
(`.dialog-modal`, `.primary-btn`, `.secondary-btn`, `.field-label`); a dialog
keeps only its own overrides instead of a second copy of them.

## Mobile e2e

Every view and feature is tested e2e on a phone-sized window as well as on
the desktop one. Use `e2e/specs/phone.ts`: `asPhone()` / `asDesktop()` to
switch sizes, `expectOnScreen()` for anything the person must reach
(buttons, list options, dialog footers) and `expectScrollsToEnd()` for
content that may be taller than the screen. A dialog also gets a run where
`enlarge()` makes it taller than the screen and `expectReachable()` still
reaches its buttons (the real phones are Android Pixels, whose system bars
and text size WebDriver cannot reproduce). A change to a view or a feature
is not done until its phone test passes.

## MCP Tool Naming

The vault's MCP tools (`cerboid/src/mcp/mod.rs`; spec `mcp-tool-naming` in
change `consistent-mcp-tool-names`) are
named `<object>_<verb>`, object first, lowercase with underscores:
`page_read`, `memory_update`, `view_list`. A tool about a part of an object
keeps the object first: `ontology_add_type`, `page_backlinks`. Verbs on an
object come only from this set:

| Verb | Meaning |
|---|---|
| `list` | several objects, short entries |
| `read` | one whole object (never `get`) |
| `create` | a new object; returns its uuid |
| `update` | replace an existing object as a whole; takes `read`'s `version` as `base_version` where `read` returns one (pages and memories; not views) |
| `edit` | apply one small edit (an operation) to an object too large to resend |
| `delete` / `restore` | to the vault trash / back from it |
| `rename` / `move` | change the title / the virtual path |

Tools that are not operations on one object keep their own words: `guide`,
`search_hybrid`, `search_text`, `search_semantic`, `sparql_query`,
`index_status`, `index_rebuild`, `ontology_import`, `trash_list` and the
`git_*` tools. Files outside the vault (`host_*`) are files, not objects:
they use `list`, `read` and `write`. `page_delete` and `page_restore` also
serve databases and canvases, which have no `delete` of their own. A new
object type gets the full set it needs (`list`, `read`,
`create`, `update` or `edit`, `delete`) under these names. Renaming a tool
renames it everywhere (guides, skills, `AGENTS.md` text, man page, tests),
with no alias for the old name. The daemon's own calls (`Call::*`) and their
action words are a separate protocol and keep their names.

## Before pushing

Always make sure the E2E suite is green before pushing: wait for the E2E
GitHub Actions check of the branch or pull request to pass, or run the e2e
suite of this checkout (`bun run test:e2e:parallel`, or `bun run test:e2e`
without the split). Never push while E2E is failing, cancelled or still
running.

## Session Completion

When ending a work session:

1. **Run quality gates** (if code changed) - Tests, linters, builds
2. **Clean up** - Clear stashes, prune remote branches
3. **Hand off** - Provide context for next session
