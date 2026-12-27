# Proposal

## Why

Dialog widgets look heavier than they should: 3px saturated focus rings, 36px
controls, generous dialog padding and strong blue fills. Worse, most dialogs
carry their own copy of `.dialog-modal`, `.primary-btn` and friends, so the look
drifts from dialog to dialog and a tuning in one place misses the others. There
is also no single place to see the widgets side by side and judge a change.

## What Changes

- Add a Storybook catalog (development only) of the design system: every
  component under `src/lib/components/ui`, `OptionSelect`, and the shared
  dialog widgets, each with its variants, sizes and states, in the light and
  the dark theme.
- Define the shared dialog widget styles once in `src/app.css`
  (`.dialog-modal` with header/body/footer, `.primary-btn`, `.secondary-btn`,
  field labels, inputs) and replace the duplicated per-dialog copies with
  them, keeping only genuine per-dialog overrides.
- Calm and compact the widgets:
  - focus ring 3px → 2px, in a softer ring color;
  - controls one step shorter (36px → 32px, small 32px → 28px);
  - dialog box `p-6 gap-6 rounded-xl` → `p-5 gap-4 rounded-lg`;
  - hover/active fills quieter, and the saturated primary fill kept for the
    main action only (cancel and secondary actions become outline/ghost);
- Keep the phone touch targets: the existing coarse-pointer media queries
  still give 44px controls on touch screens.

## Capabilities

### New Capabilities

- `design-system-catalog`: the Storybook catalog of the design system - what
  it must show and how it is run - so a widget change can be inspected
  visually before it ships.

### Modified Capabilities

- `design-tokens`: control density, focus ring, dialog spacing and action
  hierarchy become shared tokens instead of per-dialog values.

## Impact

- `src/app.css`: shared dialog widget classes and tuned tokens.
- `src/lib/components/ui/**`: button, input, select, textarea, switch, toggle,
  toggle-group, progress, popover, dialog, command, badge, separator,
  input-group, collapsible, spinner - heights, focus rings, hover states.
- About 20 dialog components (`CommitDialog`, `VaultInfoDialog`,
  `ImportVaultDialog`, `SshQuestionDialog`, `RenameObjectDialog`, ...): local
  style copies removed in favor of the shared classes.
- `package.json` / `bun.lock` / `nix/bun.nix`: Storybook dev dependencies.
- `.storybook/**` and `src/**/*.stories.*`: the catalog itself.

## Non-goals

- A new color palette or a redesign of the whole app; only the widgets'
  weight, size and consistency.
- Changing component APIs or dialog behavior (keys, focus trap, semantics).
- Changing phone layouts; touch sizes stay as they are.
- Shipping Storybook in the desktop app bundle.
