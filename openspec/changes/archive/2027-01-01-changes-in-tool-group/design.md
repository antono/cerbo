# Design: Changed objects join the tool group

## Context

`groupFeed` folds consecutive `tool` and `thought` items into one entry; a
`page` item (a changed object, one per object and turn) ends the run.

## Decisions

- **D1 `page` items are steps.** `StepItem` includes them, in feed order.
- **D2 The row opens elsewhere.** A diff needs the main area, so the row does
  not unfold: `StepRow` gets a `link` form without the chevron and without
  `aria-expanded`, ending with an arrow. It leaves the group's open step alone.
- **D3 The line counts changes apart from calls.** A change is the result of a
  call, not one more call. The count joins the finished line only; while the
  group runs, the line keeps to what runs now.
- **D4 A lone change is its own row.** Folding one change behind a line would
  add a tap and hide which object changed. This is the usual case in
  `approve` mode, where the approval card ends the group before the change.

## Risks / Trade-offs

- In a group, a change takes one more tap to reach; the count on the line says
  that it is there.
