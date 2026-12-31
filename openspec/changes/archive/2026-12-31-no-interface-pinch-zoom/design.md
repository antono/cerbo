# Design

## Context

WebKitGTK attaches a `GtkGestureZoom` to its widget and scales the page from
it. GTK emits a widget's `event` signal before gestures of the bubble phase
get the event, and a handler that stops the event keeps it from them.

## Decisions

- **D1 Stop the pinch before WebKit.** A handler of the webview's `event`
  signal stops `GDK_TOUCHPAD_PINCH`. It touches no private part of WebKit, and
  touch-screen pinches (other events) stay as they are.
- **D2 Hand it to the page as Ctrl+wheel.** The app sends the pointer's place
  and the scale since the last event to the page, which dispatches a
  cancelable Ctrl+wheel event on the element there. That is how browsers
  report a pinch, so the canvas, the schema view and the picture viewer need
  no code of their own. A dispatched event has no default action: where nobody
  handles it, nothing happens.
- **D3 Place as a share of the view.** GTK counts widget pixels and the page
  CSS pixels, which differ under interface zoom; a 0..1 share fits both.

## Risks / Trade-offs

- WebDriver cannot make a touchpad pinch: the e2e test sends the app's event,
  and the native part is checked with a synthetic GDK event outside the suite.
