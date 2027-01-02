# Working with devenv

The development shell of Cerbo is [devenv](https://devenv.sh). This page is
the how-to: what to type for each task. Why it is built this way is in
[development.md](development.md#environment).

| File | What it is |
|---|---|
| `devenv.nix` | the shell: packages, environment variables, the `android` profile |
| `devenv.yaml`, `devenv.lock` | the input devenv's own modules need (not the tools) |
| `flake.lock` | the nixpkgs revision the tools come from, shared with `nix build` |
| `nix/deps.nix` | the lists of build and development packages |
| `scripts/dev-ports.sh` | gives the checkout its ports when the shell starts |
| `devenv.local.nix` | your own overrides for one checkout (not committed) |

## Enter the shell

```bash
devenv shell                               # an interactive shell
devenv shell -- bash -c "<command>"        # one command, from outside
devenv shell -- cargo run -p cerbo -- --help  # one program with arguments
```

The first call in a new checkout evaluates and builds the shell and takes a
while; later calls are cached. With [direnv](https://direnv.net/), run
`direnv allow` once per checkout and the shell loads when you enter the
directory.

Run cargo, bun, the Tauri CLI and the e2e suite only inside this shell.
`nix build` and `nix flake check` work without it.

## Work in a git worktree

Every checkout has its own ports, so several of them (for example one per
coding agent) run the dev server and the e2e suite at the same time.

```bash
git worktree add ../cerbo-my-branch my-branch
cd ../cerbo-my-branch
devenv shell -- bash -c 'echo "slot $CERBO_PORT_SLOT"; env | grep ^CERBO_ | sort'
```

- The main checkout is slot 0 and keeps the well-known ports (1420, 1421,
  4444, 4445, 6100, 9222).
- A worktree takes the lowest free slot the first time its shell starts and
  keeps it; its ports are the well-known ones plus 10 times the slot.
- `git worktree remove` frees the slot. Nothing else needs cleaning.
- To force a slot, set `CERBO_PORT_SLOT` before the shell starts.

Rules that keep checkouts apart:

- Never write a port number in a command, a config or a test. Read the
  variable: `$CERBO_DEV_PORT`, `$CERBO_DEV_HMR_PORT`,
  `$CERBO_E2E_DRIVER_PORT`, `$CERBO_E2E_NATIVE_PORT`, `$CERBO_CATALOG_PORT`,
  `$CERBO_INSPECTOR_PORT`.
- Start servers and tests from the shell of the checkout you work in. A
  shell of another checkout has that checkout's ports.
- Start the Tauri CLI with `bun run tauri` (not `tauri` directly): it passes
  the checkout's dev port on to Tauri.

## Run things

```bash
bun run tauri dev      # the app with hot reload, on $CERBO_DEV_PORT
bun run catalog        # the design system showcase, on $CERBO_CATALOG_PORT
bun run dev-debug      # the app with the WebKit inspector on $CERBO_INSPECTOR_PORT
bun run test:e2e       # the e2e suite, on its own Xvfb display
bun run test:e2e:parallel   # the same suite in four shards at once
```

An e2e run starts its own `tauri-driver` and WebKitWebDriver on the
checkout's two WebDriver ports and stops them when it ends. Runs in
different checkouts do not meet. A second run in the same checkout stops at
once with "port N is taken". The parallel run takes two ports per shard, the
first pair and the ones after it, all inside the checkout's own ten.

## Android

```bash
devenv --profile android shell
devenv --profile android shell -- bash -c 'bun tauri android build --apk --target aarch64 --debug'
```

The profile adds the Android SDK and NDK, JDK 17, `kotlinc` and a Rust
toolchain with the Android target to the same shell.

`cerbo-rune`, the native client, has an APK of its own, built without Gradle:

```bash
devenv --profile android shell -- cerbruno/android.sh           # release
devenv --profile android shell -- cerbruno/android.sh --debug   # debuggable
```

The head of the script says how to sign it with a key of your own. The two
apps install side by side and keep their vaults apart.

## Change the shell

- **Add a tool**: put the package in `nix/deps.nix` (when the build needs it
  too) or in `packages` of `devenv.nix` (when only development needs it).
  The next `devenv shell` rebuilds.
- **Add an environment variable**: `env.<NAME>` in `devenv.nix`; a value
  that is computed when the shell starts goes into `enterShell`.
- **Update the tools**: `nix flake update` updates nixpkgs for both
  `nix build` and the shell. `devenv update` only updates devenv's own
  modules (`devenv.lock`).
- **Try something in one checkout**: write it in `devenv.local.nix`, which
  devenv merges into `devenv.nix` and git ignores.
- **A new port**: add it to `scripts/dev-ports.sh` with its slot 0 value and
  read the variable where the port is used. Do not use devenv's
  `ports.<name>.allocate` for it: two idle checkouts get the same port.

## When something is wrong

| Symptom | Cause | What to do |
|---|---|---|
| `port N is taken` at the start of an e2e run | another e2e run of this checkout is still going, or one was killed and left its driver | wait for the other run; otherwise `ss -ltnp "sport = :N"` shows the process. Stop it only if this checkout started it |
| the dev server says the port is in use | a dev server of this checkout already runs | use that one or stop it; do not pick another port by hand |
| a worktree has the ports of the main checkout | the command ran outside the dev shell | run it with `devenv shell -- ...` |
| `cargo`, `bun` or `tauri-driver` not found | outside the dev shell | the same |
| two checkouts show the same slot | `CERBO_PORT_SLOT` is set in the environment of both | unset it and enter the shell again |
| the shell is slow to start | the first evaluation in this checkout, or `devenv.nix` / `flake.lock` changed | wait; the next start is cached |
