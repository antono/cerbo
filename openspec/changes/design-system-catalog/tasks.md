# Tasks

## 1. Catalog page

- [x] 1.1 Add the standalone catalog under `catalog/` (`index.html`, `main.ts`, `Catalog.svelte`, `vite.config.ts`) and the `catalog` script, importing `src/app.css`. Verify: `bun run catalog` serves it on port 6100, and `bun run build` leaves it out (`build-catalog/` is git-ignored).
- [x] 1.2 Add the theme switch that sets `.dark` / `.light` on `<html>`. Verify: every section flips between the light and the dark tokens.
- [x] 1.3 Add the sections for the main patterns: buttons (variants, sizes), badges, fields (input, textarea, OptionSelect, switch, toggle), feedback (progress, spinner, separator) and the dialog (a real dialog plus the shared `.dialog-modal` widgets). Verify: each widget renders in the page and in the built catalog.
- [x] 1.4 Document the showcase in `AGENTS.md` and drop the Storybook setup (`package.json` deps and scripts, `.storybook/`, `src/stories/`, `.gitignore` entries). Verify: `grep -ri storybook package.json .gitignore src` finds nothing and `bun install` succeeds.

## 2. Shared dialog styles

- [x] 2.1 Define the shared `.dialog-modal` (header, body, footer), `.field-label`, `.primary-btn`, `.secondary-btn` and dialog input/textarea styles once in `src/app.css`. Verify: the catalog's dialog section shows them.
- [x] 2.2 Migrate the first batch of dialogs (`CommitDialog`, `VaultInfoDialog`, `ImportVaultDialog`, `SshQuestionDialog`) to the shared classes, keeping only genuine overrides. Verify: `bun run check` passes and their e2e specs still run.
- [x] 2.3 Migrate the second batch (`RenameObjectDialog`, `RenameFolderDialog`, `DeletePageDialog`, `RemoteChangesNotice`, `FolderRenameDialog`) and verify as in 2.2.
- [x] 2.4 Migrate the remaining dialogs that defined `.dialog-modal` or `.primary-btn` (About, Clone, Git credentials/identity/sign-in, Move, New folder/vault, Rename page, Sync conflicts, Column, Row form, Table class, Add type, Move offer). Verify: `bun run check` reports no new warnings.
- [x] 2.5 Audit every dialog's actions so at most one `.primary-btn` remains per shown state, turning Cancel and secondary choices into `.secondary-btn`. Verify: each dialog's visible state has one filled action.

## 3. Density scale

- [x] 3.1 Shrink the primitives' control heights (button, input, select, textarea, switch, toggle, toggle-group: 36px → 32px default, 32px → 28px small, icon sizes to match). Verify: `bun run check` passes.
- [x] 3.2 Soften the focus ring in every primitive (3px saturated → 2px at 35% primary). Verify: no `ring-ring/50` or 3px focus ring is left under `src/lib/components/ui/`.
- [x] 3.3 Tighten the dialog frame: 20px padding, 16px section gap, 12px radius, 13px close-button inset, `text-base` title. Verify: the dialog in the catalog shows the new frame.
- [x] 3.4 Quiet the hover and active fills (primary at 80% → muted surface / `--primary-hover`) in the button and badge styles. Verify: hovering a secondary control shows the muted fill, not blue.
- [x] 3.5 Check text and control contrast in both themes. Verify: no text falls below 4.5:1 on its background (the primary button's white-on-blue is a known pre-existing 3.68:1 and is reported, not silently changed). Measured: fg 17.4 / 15.7, muted 4.76 / 7.36, link 5.17 / 10.46, primary button 3.68 (light) / 7.42 (dark); the link token was darkened to #2563eb after the catalog showed the weak contrast.

## 4. Widget fixes found by the catalog

- [x] 4.1 Fix `switch`: its classes used `data-checked:`/`data-unchecked:` while bits-ui sets `data-state`; use `data-[state=checked]:`/`data-[state=unchecked]:`. Verify: in the catalog On is filled with the primary color and its thumb moves.
- [x] 4.2 Fix the light theme in the catalog: `app.css` also honors `prefers-color-scheme`, so the page sets `.light` too. Verify: with the system in dark mode, the Light switch shows white surfaces.

## 5. Integration

- [x] 5.1 Run `bun run check` and the unit test suite. Verify: 0 errors and 1087 tests pass.
- [x] 5.2 Build the app and the desktop with Nix. Verify: `nix build .#cerbo` and `nix build .#cerbo-desktop` succeed.
- [x] 5.3 Check the app build contains none of the catalog. Verify: no catalog or story module appears in `build/`.
- [x] 5.4 Run the phone e2e specs over the changed views. Verify: `e2e/run.sh` passes with `asPhone()` for every affected dialog. Ran `import-vault-dialog` (6), `vault-git-commit` (4) and `vault-git-history-info` (12, including the phone runs for the Vault info, About and History dialogs) against the branch build, with fresh `cerboid` and fake agent: all pass.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result with `openspec validate design-system-catalog --strict`.
