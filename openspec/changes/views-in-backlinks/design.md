## Decisions

### D1: Membership is `schema:hasPart` of a View object
`write_view` already writes one `schema:hasPart` per page node into the view's `meta.ttl`, and the index holds it. The backlinks query becomes a UNION of `schema:citation` from pages and `schema:hasPart` from objects typed `schema:ItemList` (View). The default view has no nodes, so it writes no `hasPart` and never shows. Query nodes are left out (the person chose so).

### D2: One list, typed entries
`BacklinkEntry { uuid, title, objectType }` with `objectType` `Page` or `View` (the `ObjectType` names already used by the tree). Pages and views share one list ordered by title then UUID.

### D3: A view entry shows the view
In the panel a view entry has the view icon (as in the view switcher) and a click calls `setActiveView(uuid)`, which shows it in the sidebar; the open page stays.
