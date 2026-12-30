# markdown-rendering Specification

## Purpose

Defines how Cerbo turns markdown into HTML for reading: the page preview and
the agent's chat messages share one renderer, render the same features, and
render a large page once and fast.

## Requirements

### Requirement: Markdown features rendered
The renderer SHALL render CommonMark with the GFM extensions Cerbo pages use:
tables, task lists, strikethrough and autolinks, plus emoji shortcodes and
heading anchors. Pages that rendered with the previous editor SHALL render with
the same structure.

#### Scenario: Fixture page renders fully
- **WHEN** the 137 KB fixture page is shown in preview
- **THEN** every heading, list, task list, quote, table, link and fenced code block of the page is present in the rendered HTML

#### Scenario: Emoji shortcode
- **WHEN** a paragraph contains `:rocket:`
- **THEN** the preview shows the rocket emoji

#### Scenario: Heading anchors
- **WHEN** the page has `## Section 137`
- **THEN** the rendered heading carries an id the outline can scroll to

### Requirement: Cerbo extensions rendered
The renderer SHALL render Cerbo's own syntax: `cerbo:` links and `[[Title]]`
wikilinks as navigable links styled resolved or broken; `[Text]{prefix:Type}`
mentions as annotated spans; ```` ```mermaid ```` blocks as diagrams; and
`cerbo:` images as the attachment's image or its not-downloaded placeholder.

#### Scenario: Wikilink to an existing page
- **WHEN** the page contains `[[Index]]` and a page titled `Index` exists
- **THEN** the preview shows a link that opens that page

#### Scenario: Mention
- **WHEN** the page contains `[Berlin]{schema:Place}`
- **THEN** the preview shows `Berlin` as a mention annotated with `schema:Place`

#### Scenario: Mermaid block
- **WHEN** the page contains a ```` ```mermaid ```` block
- **THEN** the preview shows the drawn diagram instead of the code

### Requirement: Code highlighted near the viewport
Fenced code SHALL be highlighted with the theme's colours. On a page whose
code blocks do not all fit on screen, a block SHALL be highlighted when it
comes near the visible area, and the first render SHALL NOT wait for blocks
far from it.

#### Scenario: Highlight on scroll
- **WHEN** the user scrolls the 137 KB fixture page to its last code block
- **THEN** that block shows syntax colours within one second

#### Scenario: Theme change
- **WHEN** the user switches between light and dark theme
- **THEN** highlighted blocks use the colours of the new theme

### Requirement: Rendered once per change
Opening a page SHALL render its markdown once. The preview SHALL be rendered
again only when the text changes or a value it depends on changes (object
titles, attachments, prefixes, theme).

#### Scenario: Open a page
- **WHEN** the user opens a page in preview
- **THEN** its markdown is parsed exactly once

### Requirement: Agent messages sanitized
The agent chat SHALL render its messages with the same renderer and features
except page-only ones (task toggling, outline). The HTML of agent messages
SHALL be sanitized: no scripts, styles, forms, frames or event handlers, and
only `http`, `https`, `mailto`, `tel`, `cerbo` and `asset` URLs.

#### Scenario: Script in an agent message
- **WHEN** an agent message contains `<script>` or an `onerror` attribute
- **THEN** the rendered message contains neither

#### Scenario: Table in an agent message
- **WHEN** an agent message contains a GFM table
- **THEN** the chat shows it as a table

### Requirement: Wide tables measured without page relayouts
Tables in rendered markdown SHALL stay wrapped in a sideways-scrolling box with
edge shadows and sortable headers. Measuring which edges hide content SHALL
read the sizes of all tables before changing any of them, so the page is laid
out once per pass, not once per table.

#### Scenario: Page with 137 tables
- **WHEN** a page with 137 tables is rendered
- **THEN** measuring the edge shadows of all tables takes less than 20 ms
