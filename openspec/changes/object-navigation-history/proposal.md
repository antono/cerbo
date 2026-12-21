# Proposal

## Why

Back and forward (`nav.back` Alt+←, `nav.forward` Alt+→) only know pages.
A canvas, a database or an ontology opened from the tree, a link or search
leaves no step in the history: after opening one, Back stays off, and Back
from the next page skips it. Any object a person looked at should be a step
they can return to.

## What Changes

- The navigation history holds every object opened in the main area: a page,
  and any object shown in a viewer (canvas, database, ontology).
- Back and Forward reopen each step the way its kind opens. A step whose
  object is gone (deleted, or from another vault) is skipped.
- Back and Forward are offered whenever there is a step to go to, whether a
  page or a viewer is open.
- Views (they change the sidebar) and attachments (they open in another
  application) stay out of the history.

## Capabilities

### New Capabilities

- `navigation-history`: what enters the back/forward history and how a step
  is reopened.

### Modified Capabilities

None.

## Non-goals

- A history list or menu; history across restarts or vaults.
- Views and attachments in the history.

## Impact

- `src/lib/stores.svelte.ts` (`openCerboObject`, `goBack`, `goForward`),
  `src/lib/actions.ts` (`nav.back`, `nav.forward` availability).
- e2e: `e2e/specs/vault/canvas-viewer.e2e.ts` (desktop and phone).
