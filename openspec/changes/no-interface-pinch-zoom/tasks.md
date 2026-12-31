## 1. Pinch

- [x] 1.1 `pinch.rs` stops the touchpad pinch before WebKit and sends it to the page. Verify: a synthetic GDK pinch scales a plain WebKitGTK view and not one with the handler
- [x] 1.2 `touchpad-pinch.ts` turns it into Ctrl+wheel under the pointer. Verify: vitest, and e2e `canvas-viewer` zooms the board from the app's event, on desktop and phone
