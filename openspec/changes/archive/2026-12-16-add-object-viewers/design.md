# Design

## D1. Plugins are folders, found at build time
`registry.ts` runs `import.meta.glob('./*/viewer.ts', { eager: true })`. The manifests are tiny and loaded eagerly; components are loaded by `load()` only when an object needs them, so a heavy viewer (pdf.js) costs nothing until used. Plugins are in-tree for now; loading plugins from outside the app bundle is not part of this change.

## D2. Matching
`matches(object)` sees `{ uuid, title, objectType, file }`. A database plugin matches on `objectType`; file viewers match on the file extension (`extensionOf(file)`). When several match, the highest `priority` wins, so a specific viewer can take over from a generic one.

## D3. Order when opening
`openTarget`: page → viewer plugin → attachment (system application) → view → missing. Pages come first so a plugin can never take the Markdown editor's place. An attachment with a viewer opens in Cerbo; one without still opens in the system application.

## D4. State
`app.viewer = { uuid, viewer } | null` sits next to `app.currentUuid`, which keeps the last page. While a viewer shows, the editor, its mode toggle and the right panel are not drawn. `openPage` and every vault switch clear `app.viewer`.

## D5. Database files
CSV, not TOML, for rows: one row per line keeps git's line merge useful (vault sync merges in-process, so external merge drivers do not run). `schema.toml` is optional; a CSV the schema does not name is still a table, CSV columns the schema lacks are shown after the schema's, schema columns the CSV lacks are empty. The parser is RFC 4180 (quotes, `""`, CRLF, BOM) with no new dependency.

## Adding a viewer (PDF, image)
1. `src/lib/viewers/pdf/viewer.ts`: `{ id: 'pdf', label: 'PDF', matches: (o) => extensionOf(o.file) === 'pdf', load: () => import('./PdfViewer.svelte') }`.
2. `PdfViewer.svelte` takes `{ object }` and reads `object.file` (through Tauri's asset protocol, as images in pages are shown).
3. A registry test that it matches; an e2e spec.
