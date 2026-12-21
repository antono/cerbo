# Agent Instructions

## Guessing vs Asking

Never guess. Always ask the user if you cannot decide.

## OpenSpec Changes

Every feature (and every change of behaviour) starts as an OpenSpec change in
`openspec/changes/<name>/`: proposal, delta specs, design and tasks, made with
`openspec new change <name>` and the `openspec-*` skills. Write the change
first, then implement it task by task and tick `tasks.md` as you go. Only a
pure refactor, tooling or docs change goes without one.

## Nix Development Environment

The project uses Nix Flakes for managing dependencies and development
environments.

```bash
# Enter the development shell
nix develop

# List all available outputs (packages, devShells)
nix flake show
```

Agents should load `direnv` if they know how (e.g. by running `direnv allow` or
using a tool that supports it) as the project includes a `.envrc` file.

## Package Management

**ALWAYS use bun** for all package management tasks (installing, adding,
removing dependencies). Run them inside the Nix development shell:

```bash
# Native bun commands (inside devshell)
bun install
bun add <package>
bun add -d <package> # for dev dependencies

# Or via nix develop --command (from outside)
nix develop --command bash -c "bun install"
```

## Bun Nix Manifest

When `package.json` or `bun.lock` changes, regenerate `nix/bun.nix` from the
current lockfile with:

```bash
nix develop --command bunx bun2nix -o nix/bun.nix
```

Use `bun install` first if the lockfile needs to be refreshed, then rerun the
command above so the generated Nix manifest stays in sync.

## Building the App

**ALWAYS use nix build** for all build commands:

```bash
# Build the CLI tool
nix build .#cerbo

# Build the Desktop App
nix build .#cerbo-desktop

# Run build checks
nix build .#cerbo .#cerbo-desktop
```

### Rust Workspace

The backend is split into three crates:

- `core`: Shared domain logic (indexing, renames, CRUD).
- `cli`: Standalone `cerbo` binary.
- `src-tauri`: Desktop GUI (`cerbo-desktop`).

### CLI usage (cerbo)

**ALWAYS run cargo commands inside `nix develop`**.

```bash
# Run the CLI tool for vault management (inside devshell)
cargo run -p cerbo -- vault list
cargo run -p cerbo -- vault add 'My Vault' /path/to/vault

# Or via nix develop --command (from outside)
nix develop --command bash -c "cargo run -p cerbo -- vault list"
```

### CLI API Changes

Any change to the CLI API **MUST** be reflected in the man page. When adding,
removing, or modifying CLI commands or arguments, update the man page
accordingly. The man page ships with the `cerbo` CLI tool.

**Primary source: `cli/man/cerbo.md`** — edit this Markdown file only.
`cli/man/cerbo.1` is generated at build time by `build.rs` using `mandown`
and is **not committed to git** (listed in `.gitignore`). Never edit `cerbo.1`
directly; changes will be lost on the next build.

## UI Components (shadcn-svelte)

The design system is [shadcn-svelte](https://shadcn-svelte.com) (style
`vega`, see `components.json`) on bits-ui and Tailwind v4. Its components
live in `src/lib/components/ui/` and are added with its CLI, never written by
hand. The CLI does not read SvelteKit 3's `"extends": "$app/tsconfig"`, so
point `tsconfig.json` at `./.svelte-kit/tsconfig.json` while it runs and put
it back afterwards:

```bash
nix develop --command bunx shadcn-svelte@latest add <component> -y --no-deps-install
```

The CLI writes `$lib/...` imports; this app imports through `#lib/*`
(`package.json` `imports`), with a file and its extension. Rewrite them in the
added files, e.g. `$lib/utils` → `#lib/utils.js` and
`$lib/components/ui/separator/index.js` → `#lib/components/ui/separator/index.js`.

Its colour tokens (`--color-popover`, `--color-accent`, ...) are mapped onto
the app's own variables in `src/app.css` (`@theme inline`); do not let the CLI
rewrite them. New UI uses these components (for a dropdown,
`#lib/components/OptionSelect.svelte`); no native `<select>`.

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

The vault's MCP tools (`cerboid/src/mcp/mod.rs`, spec `mcp-tool-naming`) are
named `<object>_<verb>`, object first, lowercase with underscores:
`page_read`, `memory_update`, `view_list`. A tool about a part of an object
keeps the object first: `ontology_add_type`, `page_backlinks`. Verbs come only
from this set:

| Verb | Meaning |
|---|---|
| `list` | several objects, short entries |
| `read` | one whole object (never `get`) |
| `create` | a new object; returns its uuid |
| `update` | replace an existing object as a whole; takes `read`'s `version` as `base_version` |
| `edit` | apply one small edit (an operation) to an object too large to resend |
| `delete` / `restore` | to the vault trash / back from it |
| `rename` / `move` | change the title / the virtual path |

Files outside the vault (`host_*`) are files, not objects: they use `read`
and `write`. A new object type gets the full set it needs (`list`, `read`,
`create`, `update` or `edit`, `delete`) under these names. Renaming a tool
renames it everywhere (guides, skills, `AGENTS.md` text, man page, tests),
with no alias for the old name. The daemon's own calls (`Call::*`) and their
action words are a separate protocol and keep their names.

## Non-Interactive Shell Commands

**ALWAYS use non-interactive flags** with file operations to avoid hanging on
confirmation prompts.

Shell commands like `cp`, `mv`, and `rm` may be aliased to include `-i`
(interactive) mode on some systems, causing the agent to hang indefinitely
waiting for y/n input.

**Use these forms instead:**

```bash
# Force overwrite without prompting
cp -f source dest           # NOT: cp source dest
mv -f source dest           # NOT: mv source dest
rm -f file                  # NOT: rm file

# For recursive operations
rm -rf directory            # NOT: rm -r directory
cp -rf source dest          # NOT: cp -r source dest
```

**Other commands that may prompt:**

- `scp` - use `-o BatchMode=yes` for non-interactive
- `ssh` - use `-o BatchMode=yes` to fail instead of prompting
- `apt-get` - use `-y` flag

## Session Completion

When ending a work session:

1. **Run quality gates** (if code changed) - Tests, linters, builds
2. **Clean up** - Clear stashes, prune remote branches
3. **Hand off** - Provide context for next session

<!-- cerbo:begin -->
# Working in this Cerbo vault

This folder is a Cerbo vault: Markdown pages with RDF metadata, each page
stored under its UUID. A vault folder is always named `<name>.cerbo` and its
git repository `<name>.cerbo.git`; `cerbo vault rename` renames the vault and
its folder together.

## Layout

- `cerbo.toml` - the vault's id and its ontology prefixes (`[prefixes.*]`).
- `vault/<uuid>/` - one folder per object. A page has `page.md` (its text),
  `meta.ttl` (title, type and folder) and `annotations.ttl` (links and
  annotations taken from the text). Attachments sit in their own object
  folders.
- `trash/<timestamp>-<uuid>/` - deleted objects, one folder per deletion
  holding the object's files unchanged, until someone restores or removes
  them.
- `cerbo/` - a local tree of symbolic links by title, rebuilt by
  `cerbo symlink`; it is not part of the vault data.
- `README.md` and `AGENTS.md` - guides. Cerbo rewrites only the text between
  its `cerbo:begin` and `cerbo:end` markers.

## Memory

What an agent remembers about this vault is kept here too, as Memory
objects (`rdf:type cerbo:AgentMemory`, in the folder `Agent memory`), so it
travels with the vault. Read and change them with the Cerbo MCP memory tools
(`memory_list`, `memory_read`, `memory_create`, `memory_update`, `memory_delete`), not by hand.

## Links

Pages link to each other with `cerbo:///<uuid>`, for example
`[Groceries](cerbo:///<uuid>)`. Folders and titles live in `meta.ttl`, so a
rename or a move never breaks a link.

## Changing the vault

Change the vault through the `cerbo` command line tool (run `cerbo --help`)
or the Cerbo MCP tools (`cerbo mcp`), not by editing files under `vault/` by
hand. They keep `meta.ttl`, `annotations.ttl`, the search index and
`README.md` in step; a hand edit leaves them out of date.

## Commits

Cerbo writes its own commit messages, with `Cerbo-*` trailers naming the
objects that changed. The format is described in the COMMIT MESSAGES
section of the cerbo manual (`man cerbo`). Do not write `Cerbo-*`
trailers yourself.
<!-- cerbo:end -->
