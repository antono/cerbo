# object-viewers Specification

## Purpose
Shows objects that are not Markdown pages inside Cerbo, each with a viewer plugin that is added by adding a folder.

## Requirements

### Requirement: Viewer plugin contract
A viewer SHALL be a folder `src/lib/viewers/<id>/` whose `viewer.ts` default-exports a plugin with `id`, `label`, `matches(object)`, an optional `priority` and `load()`. Plugins SHALL be found without being registered anywhere else, and a plugin's component SHALL be loaded only when an object first needs it.

#### Scenario: Adding a viewer
- **WHEN** a folder `src/lib/viewers/pdf/` with a `viewer.ts` is added and the app is built
- **THEN** the registry lists the `pdf` plugin and no other file changed

### Requirement: Choosing a viewer
The viewer of an object SHALL be the plugin of highest priority whose `matches` accepts it; with none, the object SHALL open as before.

#### Scenario: Two plugins match
- **WHEN** a generic plugin (priority 0) and a `pdf` plugin (priority 137) both match `scan.pdf`
- **THEN** the `pdf` plugin shows it

### Requirement: Opening through a viewer
Opening an object that is not a page and has a viewer SHALL show it with that viewer in place of the page editor. Opening a page SHALL bring the page editor back. A page SHALL always open in the page editor.

#### Scenario: Link to a database
- **WHEN** the user clicks a `cerbo:` link to a database in a page's preview
- **THEN** the database viewer shows in the editor area and the page editor is not shown

### Requirement: Right panel per object kind
The right panel SHALL be about the open object: the object in a viewer, else the page in the editor. Each object kind SHALL name its tabs in its `kind.ts` (`rightPanels`); a page SHALL show every tab, a database Links, Agent and History, and an object of no kind (an attachment) Links, Agent and History. The strip SHALL keep its own order. When the remembered tab is not among the object's tabs, the Agent tab SHALL show and the remembered tab SHALL stay remembered. Links SHALL show similar notes only for a page. The agent's context chip SHALL name the open object. This SHALL hold in the docked panel, the floating panel and the phone sheet.

#### Scenario: Database open
- **WHEN** the user opens a database and shows the right panel
- **THEN** the panel shows the tabs Links, Agent and History, and Links lists the pages that link to the database

#### Scenario: Remembered tab missing
- **WHEN** Outline was the selected tab and the user opens a database
- **THEN** the Agent tab shows, and Outline is selected again on the next page opened
