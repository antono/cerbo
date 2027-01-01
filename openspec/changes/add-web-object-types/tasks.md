# Tasks

## 1. Check the ground

- [x] 1.1 A WebKitGTK 6 view in `cerbo-gtk` with the Svelte Flow board of a large canvas: frame rate, first picture, memory, install size, Wayland with a GPU
- [x] 1.2 Write the numbers into `design.md`; stop and ask if the board is slower than in the web desktop

## 2. The web view

- [x] 2.1 URI scheme, content security policy, no network, no navigation; tests that try to get out
- [x] 2.2 The script interface, with saving, `flush` before leaving, and theme variables
- [ ] 2.3 Shortcuts, focus, zoom and pinch between the application and the page
- [x] 2.4 The e2e driver can read and act inside the page

## 3. The canvas

- [x] 3.1 Build `src/lib/viewers/canvas` as a page of its own, with an adapter from Tauri's calls to the script interface
- [x] 3.2 Show it in `cerbo-gtk`; with the pickers and dialogs of the page itself (design, decision 9)
- [x] 3.3 The canvas e2e tests pass on it, on a desktop and a phone-sized window, also with a real GPU renderer and with panels opening beside it
- [x] 3.4 Remove the GTK board

## 4. A vault's own types

- [ ] 4.1 Registry and manifest in core; create, list, read, save, trash, history, links
- [ ] 4.2 New menu, tree, icons, palette
- [ ] 4.3 Permission per device, with a hash
- [ ] 4.4 MCP tools and the guide, so that an agent can write a type
- [ ] 4.5 The web desktop and Android list such objects and say what opens them
- [ ] 4.6 An example type with its e2e test

## 5. Finish

- [ ] 5.1 README, man page, `docs/storage.md`, Nix packages
- [ ] 5.2 All suites green
