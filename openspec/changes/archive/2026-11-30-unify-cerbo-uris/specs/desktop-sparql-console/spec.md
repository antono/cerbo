## MODIFIED Requirements

### Requirement: Object IRIs open pages

In a result table, a cell holding a `cerbo://<vault>/<uuid>` IRI of a live page of the open vault SHALL show that page's title and SHALL open the page when clicked, closing the console. Other IRIs SHALL be shown in prefixed form when a predeclared prefix matches.

#### Scenario: Navigate from a result
- **WHEN** the user clicks a result cell holding a page IRI
- **THEN** the console SHALL close and that page SHALL open

#### Scenario: Prefixed display
- **WHEN** a cell holds `https://schema.org/Place`
- **THEN** it SHALL be displayed as `schema:Place`
