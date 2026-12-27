# Design

## Context

`app.history` is a list of uuids with `app.historyIndex`; only `openPage`
pushed onto it and `goBack`/`goForward` reopened steps with `openPage`, which
reads a page. Viewer objects open through `openCerboObject` (`app.viewer`),
so they never entered the history. `nav.back` was offered only when
`historyIndex > 0`.

## Decisions

### D1: One push, in the two places the main area changes

`pushHistory(uuid)` holds the trimming and de-duplication `openPage` had.
`openPage` calls it (when `pushToHistory`), and so does `openCerboObject` for
a viewer target. Every way of opening a viewer object (tree, links, search,
cards, New, diff) already goes through `openCerboObject`.

### D2: Reopen by kind, skip what is gone

`goBack`/`goForward` walk from the current index in their direction to the
first step `openTarget` resolves to a page or a viewer, move the index there
and open it without a push (`openPage(..., {pushToHistory:false})`, or set
`app.viewer`). With no such step, nothing changes. Availability
(`canGoBack`/`canGoForward`) stays index-based: a stale step costs at most
a no-op press, and checking objects in a getter would run on every render.

### D3: Views and attachments stay out

Their targets never call `pushHistory`, as the person chose.

## Risks

- A long history of deleted objects makes one press skip many steps; that is
  the intent.
