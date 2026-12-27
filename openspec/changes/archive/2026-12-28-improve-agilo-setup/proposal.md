# Proposal: A clearer Agilo set-up

## Why

Setting Agilo up misleads (reported on 2026-12-20):

- Picking Agilo in the panel settings starts a session at once, so the
  daemon's "Agilo is not signed in" error shows, and it stays after the key
  is saved.
- The OpenRouter / Other API buttons do not show clearly which one is chosen.
- A saved key leaves the same empty key field, so nothing shows that a key is
  stored.
- Nothing happens until Save, and a wrong key is only found at the first
  message.

## What Changes

- Picking an agent that is not signed in starts no session; the set-up form
  shows instead, and no sign-in error is left behind once it is set up.
- The provider choice is a radio group whose chosen side is drawn filled with a
  check mark.
- A stored key shows masked (`sk-or-v1-…a7fd`) with a trash button; the trash
  asks once, then removes the key. The app still never receives the whole key.
- A new key is checked against the API before it is saved, with a request
  that spends no tokens: OpenRouter `GET /key`, other APIs `GET /models`. A
  refused key is not saved and says so.
- With OpenRouter a pasted key is checked and saved on its own, without Save;
  the panel turns into the chat as soon as it is saved.

## Capabilities

### New Capabilities

- `agilo-setup`: how the person sets Agilo up and changes its key in the
  agent panel.

### Modified Capabilities

None (the Agilo spec is still in the unarchived change `add-agilo-agent`).

## Non-goals

- Showing credits or limits of the key.
- Several keys or several providers at once.
- A key check while Agilo runs (it stays the API's answer to a turn).

## Impact

- `core::agilo`: `key_hint` in the settings view, `check_key`, an OpenRouter
  set-up without a key removes the settings.
- `src-tauri`: `agilo_settings_set` checks a new key first, off the main
  thread.
- Frontend: `AgiloSettings.svelte`, `agilo.ts`, the agent store's
  `chooseAgent`; e2e `agilo-agent`.
