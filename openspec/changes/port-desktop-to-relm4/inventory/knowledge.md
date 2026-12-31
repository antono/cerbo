# Inventory: search, similar notes, backlinks, SPARQL console

Area of the relm4 port. Specs covered: `full-text-search`, `hybrid-search`,
`object-search`, `search-history`, `semantic-search`, `semantic-graph-index`,
`desktop-similar-notes-panel`, `backlinks`, `desktop-backlinks-panel`,
`desktop-sparql-console`, `graph-query`, `page-metadata-index`; also the parts of
`command-palette` that live in the search window.

In short, for a reader who does not know the code: Cerbo keeps an index (a small
database of titles, words, links and "meaning vectors") beside the vault. This
area is every place where the desktop app asks that index a question: the search
window, the Links tab of the right panel, and the SPARQL console.

Paths are relative to the repository root. "Front" is the Svelte/TypeScript code
in `src/lib/`. Example counts use 137.

Conventions of the table: weight 1 = small, 2 = normal, 3 = large or central.
"none" in the e2e column means no e2e covers it today.

## 1. Features

### 1.1 Opening and frame of the search window

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-01 | Open search by hotkey | `Ctrl+P` opens the window in Objects mode with an empty field, focused. Not allowed over another dialog. A second `Ctrl+P` while it is open does nothing (it does not close it) | object-search | `actions.ts` `search.pages`, `action-host.ts` | vault/page-search | 3 | port |
| knowledge-02 | Open search from the toolbar | Search icon button in the window toolbar, tooltip `Search pages (Ctrl+P)`; opens Objects mode, empty | object-search | `actions.ts`, toolbar component | vault/window-toolbar, vault/responsive-layout | 1 | port |
| knowledge-03 | Open command mode by hotkey | `Ctrl+Shift+P` opens the window with `>` typed and the caret after it. Pressed again it closes the window. Over another dialog it closes that dialog, then opens | command-palette, Hotkey | `actions.ts` `search.commands` | vault/command-palette | 2 | port |
| knowledge-04 | Open command mode from the overflow menu | First entry of the toolbar's "..." menu, `Show all commands` | command-palette | `actions.ts` | vault/vault-remove | 1 | port |
| knowledge-05 | One transient element | Opening search closes any other dialog or popover first; a confirmation dialog blocks every hotkey | (ui rule in code) | `action-host.ts` `openSearch`, `closeAllDialogs` | indirectly | 2 | port |
| knowledge-06 | Reopen while open | Running `Search pages` from command mode keeps the window: the new prefix is taken, the field refocused, caret at the end | command-palette | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-07 | Close | `Esc` or a click outside the window closes it and opens nothing; no close button. Focus returns to where it was | object-search | `GlobalSearch.svelte` | vault/page-search | 1 | port |
| knowledge-08 | Geometry | Max width 600 px, top edge at 20 % of the window height, result list at most 50 % of the height and scrolls | none | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-09 | Mode by prefix | Query starting with `>` = commands, `?` = text, anything else = objects. Deleting the prefix returns to objects | command-palette; full-text-search | `text-search.ts`, `command-mode.ts` | vault/command-palette, vault/page-search-history | 3 | port |
| knowledge-10 | Mode buttons | Group `Search for` with toggle buttons `Objects`, `Text`, `Commands`; the current one is pressed. A click only swaps the prefix, keeps the typed text (`137` becomes `>137`), refocuses the field, caret at end | command-palette, touch switch | `GlobalSearch.svelte` `withSearchMode` | vault/page-search-history, vault/vault-remove | 2 | port |
| knowledge-11 | Placeholder and accessible name follow the mode | Objects: `Search pages, databases, files...` / `Search objects`. Text: `Search the text of pages...` / `Search text`. Commands: `Run a command...` / `Search commands` | object-search | `GlobalSearch.svelte` | vault/page-search | 1 | port |
| knowledge-12 | Keyboard selection | First row selected on every query change. `Up`/`Down` move and wrap around; the selected row is scrolled into view; focus stays in the field | object-search | `GlobalSearch.svelte` | vault/page-search | 3 | port |
| knowledge-13 | Activate a row | `Enter` activates the selected row, a click activates the clicked one | object-search | `GlobalSearch.svelte` | vault/page-search | 2 | port |
| knowledge-14 | Keys do not leak | Every key pressed in the window stays there (the editor and global hotkeys do not see it), except hotkeys marked `overDialogs` | none | `GlobalSearch.svelte`, `actions.ts` | indirectly | 2 | port |
| knowledge-15 | Footer hints | `↑↓ to navigate`; objects: `↵ to open`, `Ctrl + ↵ to create`, `? for text`, `> for commands`; text: `↵ to open`, `> for commands`; commands: `↵ to run`; always `esc to close` | none | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-16 | Layout-independent hotkeys | A letter hotkey works on a non-Latin layout: if the pressed letter is not Latin, the physical key is used (Russian layout, physical P). Modifiers must match exactly | none | `actions.ts` `pressedKey` | none (unit: `hotkeys.test.ts`) | 2 | port |
| knowledge-17 | Phone-sized search window | Full-width sheet, touch targets, no key hints | none | CSS media queries | phone cases of page-search-history, command-palette | 1 | skip: phone layout |

### 1.2 Objects mode

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-18 | What is searched | Titles of notes, databases, canvases, ontologies, attachments, memories and views; each object once. Left out: the default view `All notes`, temporary objects, objects no viewer can open | object-search | `search-results.ts` | vault/page-search, vault/database-viewer, vault/object-tree-memory-links | 3 | port |
| knowledge-19 | Matching | Case-insensitive, `ё` equals `е`, query trimmed; substring anywhere in the title | object-search | `search-results.ts` `foldText` | vault/page-search, vault/page-search-history | 2 | port |
| knowledge-20 | Ranking tiers | Tier 0 whole title, 1 title starts with, 2 start of a word (previous character is a space, punctuation or symbol), 3 anywhere. Then history rank (high first), then notes before other types, then title in locale order | object-search; search-history | `search-results.ts` `matchTier` | vault/page-search-history | 2 | port |
| knowledge-21 | Limit | At most 15 rows | object-search | `search-results.ts` | none | 1 | port |
| knowledge-22 | Empty query | History first in history order (skipping objects that are gone), then notes in vault order, then other objects by title; 15 in all | search-history | `search-results.ts` | vault/page-search, vault/page-search-history | 2 | port |
| knowledge-23 | Row | Kind icon, title with ellipsis; for anything but a note the type at the right: `Database`, `Canvas`, `View`, `Ontology`, `Agent memory` | object-search | `GlobalSearch.svelte`, object label/icon helpers | vault/database-viewer, vault/object-tree-memory-links | 2 | port |
| knowledge-24 | Attachment type names | Named by viewer: `Image` (png jpg jpeg gif webp avif svg bmp ico), `PDF`, otherwise `File`; icons likewise (image, document, paperclip) | object-search | object label helper | none | 1 | port |
| knowledge-25 | Memory in results | Brain icon, label `Agent memory`, opens in the page editor | agent-memory, Memory icon in lists | object icon helper | vault/object-tree-memory-links | 1 | port |
| knowledge-26 | Open a note | Closes the window, records the visit, opens the page | object-search | `GlobalSearch.svelte` | vault/page-search | 2 | port |
| knowledge-27 | Open another object | Database, canvas, ontology, image, PDF: in its viewer. Other attachment: in the system's app. View: selected in the sidebar, the open page stays. Missing: error `Nothing in this vault has the id <uuid>.` | object-search | `openCerboObject`, `openTarget` | vault/database-viewer, vault/ontology-viewer | 2 | port |
| knowledge-28 | Nothing found | `Nothing found matching "<query>"` and, if the query is not blank, a button `Create page "<query>"` | object-search | `GlobalSearch.svelte` | vault/page-search | 2 | port |
| knowledge-29 | Create a page | The button, `Enter` without results, or `Ctrl+Enter` at any time in Objects mode. Title trimmed; the new page opens in write mode and the window closes | object-search | `GlobalSearch.svelte` | vault/page-search | 2 | port |
| knowledge-30 | Create never duplicates | If a page has the same title in any letter case, that page is opened instead | object-search | `GlobalSearch.svelte` | vault/page-search | 1 | port |
| knowledge-31 | Create failure | Today: logged only, window stays open. Port: keep it open and show the error | none | `GlobalSearch.svelte` | none | 1 | port, show the error |
| knowledge-32 | List follows the disk | After objects change on disk the lists behind search are reloaded without reopening the vault | (vault-outside-changes) | `stores.svelte.ts` `initVaultObjectEvents` | vault/outside-objects | 2 | port |

### 1.3 Search history

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-33 | Record a visit | Only objects opened from the search window (Objects and Text) count; not links, not the tree, not a page created there. A write failure is logged and never blocks opening | search-history | `core/src/search_history.rs` `record` | vault/page-search-history | 1 | port |
| knowledge-34 | Often and recent first | Core ranks by visit count and age (section 2.2); the most visited is first and selected on an empty query | search-history | `core/src/search_history.rs` `ranked` | vault/page-search-history | 1 | port |
| knowledge-35 | History is per vault and local | `<cache>/<vault id>/search-history.toml`; never in the vault. A broken file counts as empty | search-history | `core/src/search_history.rs` | core tests | 1 | port |
| knowledge-36 | Clear search history | Command `Clear search history` (synonyms `forget recent`, `recent pages`); needs an open vault | search-history | `actions.ts` `search.clearHistory` | vault/page-search-history | 1 | port |

### 1.4 Text mode

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-37 | Search the text of pages | `?` then words: hybrid search, matches by words and, when the vault has embeddings, by meaning. At most 20 hits, in backend order. Memories and databases are not included | hybrid-search | `text-search.ts` | vault/page-search-history | 3 | port |
| knowledge-38 | Exact text | A query in double quotes matches only pages holding that exact text | full-text-search | core | core tests | 1 | port (core does it) |
| knowledge-39 | Debounce | Runs 150 ms after the last key | hybrid-search | `text-search.ts` | none (unit) | 1 | port |
| knowledge-40 | Only the newest answer counts | Older answers and `superseded` failures are dropped silently | hybrid-search | `text-search.ts` | none (unit) | 2 | port |
| knowledge-41 | Busy state | Previous hits stay on screen; a spinner named `Searching` shows | none | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-42 | Hit row | Document icon, title, section heading (if any), snippet of at most 2 lines | hybrid-search | `GlobalSearch.svelte` | vault/page-search-history | 2 | port |
| knowledge-43 | Highlighting | Every occurrence of a query word of 2 or more letters is bold in the snippet; case-insensitive, `ё` equals `е` | full-text-search | `text-search.ts` `highlightSegments` | vault/page-search-history | 2 | port |
| knowledge-44 | Note when only words were used | The `note` of the result is shown as a line above the hits (texts in section 3) | hybrid-search | core `semantic/hybrid.rs` | vault/page-search-history | 1 | port |
| knowledge-45 | Failure | `Search failed: <message>`, previous hits stay. Today a busy index shows `[object Object]`; port: use the busy text of the console | hybrid-search | `text-search.ts` | none | 1 | port, fix |
| knowledge-46 | Empty `?` | Pages from the history only (at most 20); without a history `Type to search the text of pages` | search-history | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-47 | No hits | `No page says "<term>"`; no create button, `Ctrl+Enter` does nothing | full-text-search | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-48 | Never downloads | Text mode never downloads the model nor re-embeds changed pages; an undownloaded model falls back to words with a note | semantic-search | `src-tauri/src/semantic.rs` `cached_embedder` | none | 1 | port |

### 1.5 Commands mode

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-49 | List actions | All actions available now, without those marked `hideInCommands` (`Show all commands` itself) | command-palette | `command-mode.ts` | vault/command-palette, vault/page-navigation | 3 | port |
| knowledge-50 | Match and order | Substring of label (first) or of a synonym (second), any case; then recently run, most recent first (in memory, lost on exit); then registry order. No limit | command-palette | `command-mode.ts` | vault/keyboard-help | 2 | port |
| knowledge-51 | Row | Icon, label, hotkey such as `Ctrl+Shift+E` at the right | command-palette | `GlobalSearch.svelte` | vault/command-palette | 1 | port |
| knowledge-52 | Run | The window closes first, then the action runs, so focus lands in a dialog it opens | command-palette | `GlobalSearch.svelte` | vault/command-palette, vault/keyboard-help | 2 | port |
| knowledge-53 | No match | `No commands match "<term>"` | command-palette | `GlobalSearch.svelte` | none | 1 | port |
| knowledge-54 | Actions of this area | `Search pages`, `Show all commands`, `Clear search history`, `SPARQL console`, `Show Links` | command-palette | `actions.ts` | vault/command-palette | 1 | port |

### 1.6 Links tab: backlinks and outgoing links

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-55 | Links tab | Tab of the right panel, `Ctrl+Alt+2`, tooltip `Links (Ctrl+Alt+2)`, the default tab. Panel hidden: show and select; other tab: select; same tab: hide | desktop-right-panel | `right-panels.ts` | vault/right-panel-tabs | 2 | port |
| knowledge-56 | Sections and order | `Backlinks`, `Outgoing links`, `Similar notes`; the last only for a page. Headings look uppercase by styling, the text is not | desktop-backlinks-panel | `LinksPanel.svelte` | vault/right-panel-tabs, vault/database-viewer | 1 | port |
| knowledge-57 | Subject | The object open in a viewer, else the page in the editor. Databases, canvases, ontologies and attachments have the tab too, without similar notes | desktop-right-panel | `panel-subject.ts` | vault/database-viewer, vault/ontology-viewer | 2 | port |
| knowledge-58 | Backlinks list | Objects that link here, each once, by title then uuid | backlinks | core `semantic/backlinks.rs` | vault/right-panel-tabs, vault/views-in-backlinks | 3 | port |
| knowledge-59 | Outgoing list | Objects this one links to, each once, same order | desktop-backlinks-panel | core `semantic/backlinks.rs` | none for the content | 2 | port |
| knowledge-60 | Page entry | Title, tooltip is the title; click opens the page | desktop-backlinks-panel | `LinkListSection.svelte` | vault/right-panel-tabs | 1 | port |
| knowledge-61 | View entry | List-tree icon, tooltip `View: <title>`, accessible name `View <title>`; click selects the view in the sidebar, the page stays open, the choice is saved | desktop-backlinks-panel | `LinkListSection.svelte` | vault/views-in-backlinks | 2 | port |
| knowledge-62 | Memory entry | Brain icon; click opens the memory | agent-memory | `LinkListSection.svelte` | vault/object-tree-memory-links | 1 | port |
| knowledge-63 | Database, canvas, ontology entry | Type icon; click must open its viewer. Today it calls `openPage`, which reads `page.md` and fails; port: use the general open function (knowledge-27) | desktop-backlinks-panel | `LinkListSection.svelte` | none | 1 | port, fix |
| knowledge-64 | Loading and building | `Loading backlinks…`, `Loading outgoing links…`; the same while the index is being built, and the list then appears by itself | desktop-backlinks-panel | `backlinks.ts` | none | 1 | port |
| knowledge-65 | Index busy | `Backlinks are temporarily unavailable: another Cerbo process is using the index.`, likewise `Outgoing links are ...` | semantic-graph-index | `backlinks.ts` | none | 1 | port |
| knowledge-66 | Other failure | `Backlinks are unavailable: <message>`, `Outgoing links are unavailable: <message>` | desktop-backlinks-panel | `backlinks.ts` | none | 1 | port |
| knowledge-67 | Empty | `No pages link here.`, `This page links to no pages.` | desktop-backlinks-panel | `LinkListSection.svelte` | vault/views-in-backlinks | 1 | port |
| knowledge-68 | When lists load | On a change of the open object, when the tab becomes visible, and when the index becomes ready. Not after an ordinary save. Latest request wins | desktop-backlinks-panel | `stores.svelte.ts` about 2220 | vault/right-panel-tabs | 2 | port |
| knowledge-69 | Hidden tab asks nothing | No request while the panel is hidden or another tab is selected; exactly one of each per page when selected | desktop-right-panel | `RightSidebarPanel.svelte` | vault/right-panel-tabs | 2 | port |
| knowledge-70 | Scroll position kept | Switching tabs and back keeps the position | desktop-right-panel | `RightSidebarPanel.svelte` | vault/right-panel-tabs (outline) | 1 | port |
| knowledge-71 | Links in the phone sheet | Same content in a bottom sheet; no similar notes on Android | none | `LinksPanel.svelte` | phone cases of views-in-backlinks, object-tree-memory-links | 1 | skip: phone layout |

### 1.7 Similar notes

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-72 | List | Up to 10 pages close in meaning, best first; title and score `<n>%` (score limited to 0..1, times 100, rounded); tooltip `<title> (<n>% similar)`; click opens | desktop-similar-notes-panel | `SimilarNotesSection.svelte` | none | 2 | port |
| knowledge-73 | Loading | `Loading similar notes…` | desktop-similar-notes-panel | same | none | 1 | port |
| knowledge-74 | Empty | `No similar notes yet.` (also for a page not embedded yet) | desktop-similar-notes-panel | same | none | 1 | port |
| knowledge-75 | Off | Explanation (section 3) and button `Enable` when the vault has no embeddings | desktop-similar-notes-panel | `similar-notes.ts` | section presence only | 2 | port |
| knowledge-76 | Enable | Downloads the model once if needed, embeds all pages, links similar ones, then loads the list of the page open at that moment. A second click while running is ignored; it survives navigation | desktop-similar-notes-panel; semantic-search | `similar-notes.ts` | none | 3 | port |
| knowledge-77 | Progress | `Starting…`; `Downloading the embedding model (one time) <done> / <total>`; `Embedding pages <done> / <total>`; `Linking similar pages…` with an indeterminate bar. Bar named `Semantic search progress` | desktop-similar-notes-panel | `SimilarNotesSection.svelte` | none | 2 | port |
| knowledge-78 | Model unavailable | `The embedding model is unavailable. <message>` and `Retry`, which runs Enable again | desktop-similar-notes-panel | same | none | 1 | port |
| knowledge-79 | Busy | `Similar notes are temporarily unavailable: another Cerbo process is using the index.` and `Retry`, which reloads. Reloads itself when the index becomes ready | desktop-similar-notes-panel | same | none | 1 | port |
| knowledge-80 | Other failure | `Similar notes are unavailable: <message>` | desktop-similar-notes-panel | same | none | 1 | port |
| knowledge-81 | Stale answers | An answer for a page no longer open is dropped; quick navigation runs only the last request | desktop-similar-notes-panel | `similar-notes.ts` | none (unit) | 1 | port |

### 1.8 SPARQL console

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-82 | Open and close | `Ctrl+Shift+E` toggles, also over another dialog (which it closes); also a command and a "..." menu entry. `Esc`, close button (`Close (Esc)`), click outside close | desktop-sparql-console | `actions.ts`, `SparqlConsole.svelte` | vault/sparql-console | 2 | port |
| knowledge-83 | Frame | Title `SPARQL Console`; max 960 px wide, 84 % of the height, 8 % from the top | none | `SparqlConsole.svelte` | none | 1 | port |
| knowledge-84 | Query field | Monospace, 6 rows, vertically resizable, accessible name `SPARQL query`, focused on open | desktop-sparql-console | same | vault/sparql-console | 2 | port |
| knowledge-85 | First content | Example query (section 3) until a query was run; `Run a query to see results.` below | desktop-sparql-console | `sparql-console.ts` | vault/sparql-console | 1 | port |
| knowledge-86 | Last query kept | The last query run is restored on reopen and after restart; saved even if it failed; one for the app, not per vault (`last_sparql_query` in `ui.toml`) | desktop-sparql-console | `stores.svelte.ts` | vault/sparql-console (reopen) | 1 | port |
| knowledge-87 | Run | Button `Run`, `Running…` while running, or `Ctrl+Enter`. Disabled for a blank query and while running | desktop-sparql-console | `SparqlConsole.svelte` | vault/sparql-console | 2 | port |
| knowledge-88 | Predeclared prefixes | Known prefixes, including those of the vault's ontologies, need no `PREFIX` line. Hint `Ctrl + ↵ to run · read-only, prefixes predeclared` | graph-query | core `semantic/query.rs` | vault/sparql-console | 1 | port |
| knowledge-89 | SELECT table | Sticky header of variables in query order, rows, status `137 rows` / `1 row` (announced politely) | desktop-sparql-console | `SparqlConsole.svelte` | vault/sparql-console | 3 | port |
| knowledge-90 | No rows | `No results.` and `0 rows` | desktop-sparql-console | same | vault/sparql-console | 1 | port |
| knowledge-91 | Page cell | IRI of a page of this vault is shown as a link with its title, tooltip is the IRI; click closes the console and opens the page. Only notes (`page_list`), not memories or databases | desktop-sparql-console | `sparql-console.ts` `mapTerm` | vault/sparql-console | 2 | port |
| knowledge-92 | IRI cell | Shortened to `prefix:local` by the longest matching namespace, tooltip is the full IRI | desktop-sparql-console | `compactIri` | none (unit) | 1 | port |
| knowledge-93 | Literal, blank node, unbound | Text plus a faint `@en` or `^^xsd:integer`; `_:id`; empty cell | desktop-sparql-console | `mapTerm` | none (unit) | 1 | port |
| knowledge-94 | ASK | `true` or `false` | desktop-sparql-console | same | vault/sparql-console | 1 | port |
| knowledge-95 | CONSTRUCT, DESCRIBE | Turtle as monospace text; an empty graph is `# Empty graph` | desktop-sparql-console | same | vault/sparql-console | 1 | port |
| knowledge-96 | Truncation | First 1000 only, with `The result was truncated: only the first 1000 rows are shown.` (`triples` for a graph) | desktop-sparql-console | `src-tauri/src/semantic.rs` 417-439 | none | 1 | port |
| knowledge-97 | Syntax and evaluation errors | Backend text with line and column, as an alert; the previous result is removed. During a run the old result stays | desktop-sparql-console | `sparql-console.ts` | vault/sparql-console | 1 | port |
| knowledge-98 | Read-only | INSERT, DELETE and the like: `Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE).` | graph-query | same | vault/sparql-console | 1 | port |
| knowledge-99 | Index busy | `The index is busy: another Cerbo process is using it. Try again in a moment.` | semantic-graph-index | same | none | 1 | port |

### 1.9 Index life in the app

| id | feature | exact behaviour | spec requirement | source | e2e today | weight | verdict |
|---|---|---|---|---|---|---|---|
| knowledge-100 | Build on open | Opening a vault builds or catches up the index in the background; the window stays usable; panels load when it is ready | semantic-graph-index | `src-tauri/src/index.rs` 472-574 | indirectly | 3 | port |
| knowledge-101 | Follow changes | Saves and outside edits reach the index about 300 ms after the last change | semantic-graph-index; page-metadata-index | same | vault/outside-objects | 2 | port |
| knowledge-102 | Retry when busy | If another process holds the index, the worker tries again every 2 s | semantic-graph-index | same | none | 1 | port |
| knowledge-103 | Background embedding | Every 10 min, if pages changed and the vault already has embeddings; never turns embeddings on | semantic-search | same | none | 1 | port |
| knowledge-104 | CLI and MCP parts of these specs | `cerbo sparql`, `cerbo search`, `cerbo index`, MCP tools and type/annotation filters have no desktop UI | graph-query, page-metadata-index, full-text-search, semantic-search | `cli/`, `cerboid/` | cli and cerboid tests | 1 | skip: no UI, those crates are unchanged |

## 2. Backend

The Tauri app calls `cerbo_core` in its own process for this whole area; it does
not go through the daemon. A daemon route exists (`cerboid/src/ops.rs`:
`backlinks`, `search_text`, `search_hybrid`, `search_semantic`, `similar`,
`sparql`), but its operations use `IndexOptions::default()`, which refreshes
embeddings before answering, and the daemon reports no progress. Recommendation:
keep calling core in-process, as now.

### 2.1 Commands

| command (arguments) | returns | behind it |
|---|---|---|
| `search_text_hybrid(query, limit?)` | `{hits:[{uuid,title,score,matched:[words, meaning],section?,snippet?}], note?}` | `semantic::hybrid::search(&VaultContext, &str, &SearchOptions, &mut dyn Embedder, IndexOptions)`, `core/src/semantic/hybrid.rs:187`. Limit default 20, clamped 1..50; `exclude_memories: true`, `refresh_embeddings: false` |
| `similar_get(uuid, limit?)` | `{uuid, notes:[{uuid,title,score,section?}]}` | `semantic::similar`, `core/src/semantic/similarity.rs:832`. Limit default 10, clamped 1..100; `refresh_embeddings: false` |
| `embeddings_refresh()` | `{embedded, removed}` | `semantic::refresh_embeddings`, `core/src/semantic/similarity.rs:761`, with a progress callback |
| `sparql_query(query)` | `{form: results, json, truncated, limit}` or `{form: graph, turtle, truncated, limit}` | `semantic::query(&VaultContext, &str, IndexOptions)`, `core/src/semantic/session.rs:556`, returns `QueryOutput::{Solutions{variables, rows: Vec<Vec<Option<Term>>>}, Boolean, Graph(Vec<Triple>)}` |
| `prefix_map_get()` | map prefix to namespace | `PrefixMap::load_vault`, then `semantic::query_prefixes(map, vault_id)`, `core/src/semantic/query.rs:128` |
| `backlinks_get(vaultId, uuid)`, `outgoing_links_get(vaultId, uuid)` | `[{uuid,title,objectType}]` | `SemanticIndex::open`, catch-up if stale, then `index.backlinks(id)` / `index.outgoing_links(id)`, `core/src/semantic/backlinks.rs`. `vaultId` is ignored: always the active vault |
| `search_history_read()`, `search_history_record(uuid)`, `search_history_clear()` | `[{uuid,rank,last}]`, nothing, nothing | `core/src/search_history.rs` `ranked`, `record`, `clear`; vault id from `vault_identity::read` |
| `page_list()` | `[{uuid,title,virtualPath}]` by title, without memories | `core/src/page.rs:222` |
| `vault_objects_list(vaultId)` | `[{uuid,title,objectType,file?,notDownloaded}]`, unsorted | `core/src/vault.rs:111` `list_vault_objects` |
| `view_list()` | `[{uuid,title,default}]`, default first | `core/src/view.rs` `view_list` |
| `page_create(title, slug: null, virtualPath: null)` | the new page | `core/src/page.rs` |
| `attachment_open(...)` | nothing | opens the file in the system's app (`gtk::FileLauncher` in the port) |
| `object_types()` | type table with labels | `core/src/object.rs`, `ObjectType::label` |
| `ui_settings_set_active_view(vaultId, viewId)` | nothing | `core/src/ui_settings.rs` `set_active_view` |
| `ui_settings_load()`, `ui_settings_save(...)` | `rightPanelTab`, `last_sparql_query`, ... | `core/src/ui_settings.rs` `load_ui_settings`, `merge_ui_settings`, `save_ui_settings` |

`pages_of_class` also lives in `src-tauri/src/semantic.rs` but belongs to the
database area.

### 2.2 Events

| event | payload | use |
|---|---|---|
| `semantic://progress` | `{phase: download, embed or similarity; done, total}` | progress of Enable |
| `semantic-index-ready` | none | reload backlinks, outgoing links, and similar notes if they were busy. Sent on a change *to* Ready only, so not after every save |
| `vault-objects-changed` | `{vaultId}` | reload pages, objects, views, prefix map |
| `page-file-changed` | `{vaultId, uuid}` | editor area; comes from the same watcher |

In relm4 these become typed messages of the index service, not strings.

### 2.3 Logic in core worth knowing

- History (`core/src/search_history.rs`): at most 10 visits per object and 200
  objects. A visit weighs 100 (under 4 days), 70 (under 14), 50 (under 31),
  30 (under 90), else 10. Order: rank, last visit, uuid.
- Hybrid search: reciprocal rank fusion, K = 60, depth `max(50, 5 * limit)`.
- `cerbo_core::uri::object_uuid_in(iri, vault) -> Option<String>` already does
  what `cerbo-uri.ts` does for the console.
- `QueryOutput::to_text()` gives Turtle for a graph.
- The index sits in `<cache>/index/<vault key>/`. Its `LOCK` allows one holder
  at a time, *also within one process*, with a 5 s wait.

### 2.4 Logic missing from core that must be ported

**Rust in `src-tauri`**

1. `IndexGate`, `semantic.rs:34-88`, about 55 lines. A process-wide mutex that
   queues every index user, because a second open in the same process fails on
   `LOCK`. Plus two counters (`latest_similar`, `latest_search`): take a ticket
   before waiting; after getting the gate, if the ticket is not the newest,
   answer `Superseded` without working.
2. Embedder and progress, `semantic.rs:138-262`, about 120 lines. Downloads
   missing model files with progress, wraps the embedder to report batches; after
   the last batch it sends phase `similarity` with 0/0.
3. `cached_embedder` and `model_cached`, `semantic.rs:296-311`. An embedder that
   refuses to download: `ModelUnavailable("it is not downloaded yet")`.
4. `refresh_embeddings_quietly`, `semantic.rs:215-230`. The background pass.
5. Truncation to `SPARQL_ROW_LIMIT = 1000`, `semantic.rs:417-439`. The port can
   truncate `rows` / `triples` directly and drop the JSON round trip.
6. Error mapping, `semantic.rs:90-136`. Kinds: `IndexBusy`, `NoEmbeddings`,
   `Superseded`, `ModelUnavailable`, `ReadOnlyQuery`, `QuerySyntax`,
   `QueryEvaluation`, `NotFound`, `Unavailable{message}`. For links:
   `Building`, `IndexBusy`, `Unavailable{message}`.
7. `with_index`, `index.rs:179-215`. Status Building gives `Building`; Failed
   gives busy or unavailable; else hold the gate, open, catch up if stale or a
   full scan is needed, run the closure.
8. Watcher and workers, `index.rs:64-111, 217-574`, about 350 lines.
   `start_watcher` calls `cerbo_core::semantic::set_sync_watched(true)` (saves
   then leave indexing to the watcher), creates the objects folder, watches it
   recursively and ignores read-only events. Three workers: object list diff
   (200 ms debounce), page file changes (200 ms), index (300 ms debounce, retry
   after 2 s, embeddings every 10 min).

**TypeScript**

1. `search-results.ts:41-136`, about 95 lines: candidates, `foldText`,
   `matchTier`, sort, empty-query list.
2. `text-search.ts:46-128`, about 80 lines: state machine
   `idle | busy(last) | done | failed(message, last)`, debounce, ticket,
   `highlightSegments`.
3. `command-mode.ts`, about 119 lines: filter, rank, recent actions.
4. `similar-notes.ts:57-189`, about 130 lines, pure transitions. State:
   `{uuid, status, notes, message, progress}`; status is one of idle, loading,
   ready, disabled, enabling, modelUnavailable, busy, error. While enabling, a
   page change only updates `uuid`; an answer is applied only if its uuid is
   still the open page and nothing is being enabled; after Enable the page open
   now is loaded (none: idle); progress is accepted only in loading/enabling.
5. `backlinks.ts:21-45`: error to text.
6. `sparql-console.ts:74-172`, about 100 lines: term to cell, `compactIri`
   (longest namespace; the rest must be empty or match
   `^[A-Za-z0-9_][\w.-]*$`, else the full IRI), errors to text.
7. `openTarget` / `openCerboObject`, about 55 lines, shared with other areas.
8. `actions.ts:645-790`: hotkey matching and `pressedKey`, shared.

The unit tests beside these files (`search-results`, `text-search`,
`command-mode`, `similar-notes`, `backlinks`, `sparql-console`,
`right-panel-loading`, `hotkeys`) are exact descriptions of the behaviour: port
them to Rust with the logic.

### 2.5 Where spec and code differ

| topic | spec | code |
|---|---|---|
| Embeddings refresh | semantic-search: a search refreshes changed embeddings first | desktop Text mode and similar notes never do; edits count after the 10 min pass |
| Note without embeddings | object-search says the note tells that search by meaning is not ready; hybrid-search wants it to name `cerbo index --embeddings` | the hybrid-search text is shown as it is: a CLI command in the desktop app, although the app has `Enable` |
| Name of the action | object-search: all objects | label is still `Search pages` |
| Mode switch | command-palette: Pages / Commands | three buttons: Objects, Text, Commands |
| Click on a non-page backlink | opens the object | `openPage` for every type but View; fails for a database |
| Paths | backlinks mentions `.cerbo/objects/` | objects live in the flat vault layout; use `cerbo_core::layout` |

## 3. User-visible strings

"e2e" marks strings that today's tests compare literally. The new suite should
find widgets by a stable name (section 5.11) and use strings only to check text.

| string | where | e2e |
|---|---|---|
| `Search objects` (accessible name) | search field | yes |
| `Search text`, `Search commands` (accessible names) | search field | no |
| `Search pages, databases, files...`, `Search the text of pages...`, `Run a command...` | placeholders | no |
| `Objects`, `Text`, `Commands` | mode buttons | by test id |
| `Create page "<query>"` | button | yes |
| `Nothing found matching "<query>"` | objects, empty | state only |
| `Type to search the text of pages`, `No page says "<term>"`, `Search failed: <message>` | text mode | no |
| `Embeddings are off in this vault, so these are word matches only. 'cerbo index --embeddings' turns them on and adds matches by meaning.` (backquotes around the command) | note, from core | note is checked |
| `The embedding model is unavailable (it is not downloaded yet), so these are word matches only.` | note, from core | no |
| `No commands match "<term>"` | commands | no |
| `Ctrl+Shift+E` | hotkey of the console row | yes |
| `Database`, `Agent memory` | type labels in search | yes |
| `Backlinks`, `Outgoing links`, `Similar notes` | section headings | yes |
| `No pages link here.`, `This page links to no pages.` | empty lists | no |
| `View: <title>`, `View <title>` | view entry | by test id |
| `Semantic search is off for this vault. Enable it to compute embeddings and see notes close in meaning. The first time, this downloads the embedding model.` | similar, off | no |
| `Enable`, `Retry` | similar | no |
| `SPARQL Console`, `SPARQL query`, `Run`, `Running…` | console | field and button |
| `Run a query to see results.` | console, first | yes |
| `No results.`, `0 rows`, `1 row`, `true` | console results | yes |
| text containing `read-only` | console, INSERT | yes |
| `Nothing in this vault has the id <uuid>.` | general error | no |

The remaining texts of loading, busy and error states are quoted in full in
section 1.

The example query, compared by e2e:

```sparql
SELECT ?page ?title
WHERE { ?page schema:name ?title }
ORDER BY ?title
```

Test ids in use: `toolbar-search`, `search-mode-pages`, `search-mode-text`,
`search-mode-commands`, `search-result-type`, `search-result-section`,
`search-result-snippet`, `search-text-busy`, `search-text-note`,
`backlinks-section`, `outgoing-section`, `backlink-view`, `right-panel-links`.
Classes in use: `.search-modal`, `.search-input`, `.result-item`,
`.result-title`, `.command-item`, `.create-page-btn`, `.similar-section`. Reuse
the test ids as widget names so that old and new specs stay comparable.

## 4. e2e scenarios to carry over

From `e2e/specs/vault/`:

1. Opens empty, lists the pages, first selected, field named `Search objects` (`page-search.e2e.ts`)
2. Filters by title in any letter case (`page-search.e2e.ts`)
3. Arrows wrap around, `Enter` opens the selected page (`page-search.e2e.ts`)
4. A click opens a result (`page-search.e2e.ts`)
5. No match: empty state, `Create page "Search Omega"` creates and opens it (`page-search.e2e.ts`)
6. `Ctrl+Enter` creates; an existing title in another case opens that page, no duplicate (`page-search.e2e.ts`)
7. A click outside closes and opens nothing (`page-search.e2e.ts`)
8. A title that starts with the query comes before one that contains it (`page-search-history.e2e.ts`)
9. `е` finds `ё` (`page-search-history.e2e.ts`)
10. Empty query: most often opened first and selected (`page-search-history.e2e.ts`)
11. `Clear search history` empties it (`page-search-history.e2e.ts`)
12. Text mode shows section and snippet, query words bold (`page-search-history.e2e.ts`)
13. Text mode shows the note when only words were used (`page-search-history.e2e.ts`)
14. Mode buttons keep the text: `boiler` becomes `?boiler` (`page-search-history.e2e.ts`)
15. `Ctrl+Shift+P` opens with `>`, the second press closes (`command-palette.e2e.ts`)
16. `>sparql` shows the hotkey; deleting `>` returns to pages (`command-palette.e2e.ts`)
17. `>folder`, `Enter` opens New Folder with focus in it (`command-palette.e2e.ts`)
18. `>hotkeys`, `Enter` opens the keyboard help (`keyboard-help.e2e.ts`)
19. Go back / forward are listed only when they apply (`page-navigation.e2e.ts`)
20. "..." then `Show all commands`; mode buttons keep `137` (`vault-remove.e2e.ts`)
21. The search icon button opens search (`window-toolbar.e2e.ts`)
22. `libr` finds the database `Library` labelled `Database`; `Enter` opens its viewer (`database-viewer.e2e.ts`)
23. An ontology opens from search (`ontology-viewer.e2e.ts`)
24. A memory in search: brain icon, `Agent memory`, opens (`object-tree-memory-links.e2e.ts`)
25. A memory in backlinks: brain icon, opens (`object-tree-memory-links.e2e.ts`)
26. A view in backlinks: click shows the view, the page stays (`views-in-backlinks.e2e.ts`)
27. A page in no view has no view backlink (`views-in-backlinks.e2e.ts`)
28. The Links tab has the three sections (`right-panel-tabs.e2e.ts`)
29. The selected tab is kept on navigation and after restart; the hotkeys work (`right-panel-tabs.e2e.ts`)
30. A hidden Links tab sends no requests; a visible one sends one of each per page (`right-panel-tabs.e2e.ts`)
31. A database's Links tab lists the page that links to it, no similar notes (`database-viewer.e2e.ts`)
32. Console opens with the example query focused and the first-run text (`sparql-console.e2e.ts`)
33. `Run` gives one row with a page link, IRI tooltip, `1 row` (`sparql-console.e2e.ts`)
34. `Ctrl+Enter` with no matches: `No results.`, `0 rows` (`sparql-console.e2e.ts`)
35. ASK shows `true` (`sparql-console.e2e.ts`)
36. CONSTRUCT shows Turtle (`sparql-console.e2e.ts`)
37. A syntax error replaces the previous result (`sparql-console.e2e.ts`)
38. INSERT is refused as read-only (`sparql-console.e2e.ts`)
39. A blank query disables `Run` (`sparql-console.e2e.ts`)
40. `Ctrl+Shift+E` closes; reopening shows the last query (`sparql-console.e2e.ts`)
41. A page link in a result opens the page and closes the console (`sparql-console.e2e.ts`)
42. `Esc` closes the console (`sparql-console.e2e.ts`)

Not carried over: the phone-size cases of these files.

New scenarios, for behaviour nothing covers today:

43. `Enable` with the mock embedder: progress, then a list with percentages
44. Outgoing links list its targets
45. The index held by another process: busy texts in Links, similar notes, console and Text mode, then recovery
46. A query with more than 1000 rows shows the truncation notice
47. A database entry in backlinks opens its viewer (knowledge-63)
48. An image attachment is labelled `Image` in search
49. The last query survives a restart
50. `Ctrl+P` on a Russian keyboard layout

## 5. Hard parts in GTK4

Versions in the pinned nixpkgs: GTK 4.24.1, libadwaita 1.10.0, GtkSourceView
5.22.0. The recommendations below come from reading the code; nothing was
prototyped.

1. **Typing while moving a list selection.** Focus must stay in the field while
   the arrows move the list. Use a `gtk::Entry` or `gtk::Text`, a
   `gtk::ListView` with `SingleSelection` that cannot take focus, and an
   `EventControllerKey` in the *capture* phase on the dialog for
   Up/Down/Enter/Ctrl+Enter/Esc. Scroll with `ListView::scroll_to`. Avoid
   `SearchEntry`: it has its own delay and its own Esc handling.
2. **A window anchored near the top that closes on an outside click.**
   `adw::Dialog` centres itself and has no such placement. Use a
   `gtk::Overlay` layer over the window content: a dimmed full-size box with a
   `GestureClick`, and the panel aligned to the start with a top margin. Make
   the content below insensitive to focus and restore the previous focus on
   close. Reuse the same component for the console.
3. **Hotkeys over dialogs.** Do not scatter accelerators. Keep one action
   registry (id, label, synonyms, hotkey, `overDialogs`, `when`) and one
   capture-phase key controller on the main window that consults it. This works
   over the overlay layers of point 2; a real `adw::Dialog` is inside the same
   window, but a separate toplevel would need the controller attached too.
4. **Non-Latin layouts.** Compare the keyval first. If it is not a Latin letter,
   translate the hardware keycode with the first Latin group
   (`gdk::Display::map_keycode`) and compare that. Test it: GTK's own
   accelerator matching has a fallback, but its rules are not those of
   `pressedKey`.
5. **One index, many users.** Put an `IndexService` in front of core: a worker
   thread that owns the queue, accepts typed requests with a generation number
   and answers through relm4 senders. This replaces `IndexGate`, `with_index`
   and the events. Never open the index on the main thread: it can wait 5 s.
   Enable holds the index for a long time; keep today's order of waiting and
   check it against the busy texts.
6. **Debounced search.** `glib::timeout_add_local_once` of 150 ms, cancel the
   old source on each key, bump a generation number; ignore answers of an older
   generation.
7. **Highlighting.** Pango attributes take *byte* offsets in the original text,
   while matching is done on folded text whose byte lengths can differ. Fold
   character by character and keep a map from folded position to original byte
   offset. Prefer an `AttrList` over markup, so no escaping is needed. Two
   lines: `set_lines(2)`, `set_wrap(true)`, ellipsize at the end.
8. **Result table with unknown columns.** `gtk::ColumnView` over a `ListStore`
   of row objects; on each result remove the columns and add one per variable,
   each with a factory that builds a stack of link button and label. It is
   virtualised, so 1000 rows are fine, and its header stays in place.
9. **Query field.** `gtk::TextView` with a monospace class is enough for parity.
   GtkSourceView adds highlighting and is likely needed by the editor area
   anyway, and version 5.22.0 ships a `sparql` language. The vertical resize handle has
   no direct equivalent: use a `gtk::Paned` between query and results.
10. **Hidden tabs.** A `gtk::Stack` keeps its children, so scroll positions
    survive. Send each page a `Visible(bool)` message and load only when
    visible, else knowledge-69 breaks.
11. **e2e.** WebDriver cannot drive GTK. Give every widget of section 3 a stable
    name and a proper accessible role and label, so either AT-SPI or an
    in-process driver can find it. Two things need help from the app: a request
    counter for knowledge-69, and the mock embedder. Core's
    `default_embedder` honours `CERBO_TEST_MOCK_EMBEDDER` only with its
    `test-utils` feature, and `src-tauri` builds its own embedder that ignores
    it, which is why Enable has no e2e today. Build the relm4 app for tests with
    a feature that passes `test-utils` on. The phone helpers are not needed.
12. **ONNX Runtime.** Core loads it at run time from `ORT_DYLIB_PATH`; the new
    package must set it like the current one does, or Enable fails.
13. **Title order.** The front uses the locale's order (`localeCompare`), core
    sorts titles its own way. Use `glib::CollationKey` in the search list.
14. **Icons.** Lucide icons (brain, list tree, database, waypoints, book) are
    not in Adwaita: bundle them as symbolic SVGs in the GResource file.
15. **Where shared logic goes.** The watcher, the gate and the embedder code are
    needed by both apps while `src-tauri` serves Android. A copy is quick but
    drifts; a small shared crate is cleaner but touches `src-tauri`.

## 6. Open questions

1. May the logic of 2.4 (Rust part) move to a new crate used by `src-tauri` and
   the relm4 app, or is it copied?
2. Do both apps share `ui.toml` and the caches, so that a user can switch
   between them? This document assumes yes.
3. Are the two bugs found (knowledge-45, knowledge-63) fixed in the port only,
   or in the Svelte app too?
4. Should the port offer `Enable` in Text mode instead of the CLI hint? That
   would be a change of behaviour, so it needs a delta spec.
5. AT-SPI or an in-process driver for the e2e suite?
6. Does the action keep the label `Search pages`?
