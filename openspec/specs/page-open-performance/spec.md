# page-open-performance Specification

## Purpose

Keeps moving between pages immediate: opening, switching and leaving a page,
large ones included, shows the text quickly and never freezes the window.
Budgets are measured on the 137 KB fixture page on the reference machine.

## Requirements

### Requirement: Text visible soon after opening
After the user selects a page, its text SHALL be visible within 300 ms in
preview and in Write mode, for pages up to 137 KB of markdown, on the
reference developer machine.

#### Scenario: Open the large page in preview
- **WHEN** the user clicks the 137 KB fixture page in the page list while a small page is open in preview
- **THEN** the page's first heading and the start of its text are visible within 300 ms of the click

#### Scenario: Open the large page in Write mode
- **WHEN** the user clicks the 137 KB fixture page while the editor is in Write mode
- **THEN** the editor shows the page's text within 300 ms and accepts typing

### Requirement: No long freeze while a page opens
Opening a page SHALL NOT run any single main-thread task longer than 200 ms,
including work done after the text is visible (code highlighting, diagrams,
tables, outline).

#### Scenario: Frames while opening the large page
- **WHEN** the 137 KB fixture page is opened and the next 3 s are recorded frame by frame
- **THEN** no gap between two animation frames is longer than 200 ms

### Requirement: Leaving a page is immediate
Leaving a page for another one SHALL NOT spend more than 100 ms on the page
being left: its editor and rendered preview SHALL be torn down without
re-rendering or re-highlighting its text.

#### Scenario: From the large page to a small one
- **WHEN** the user opens a small page while the 137 KB fixture page is open
- **THEN** no gap between two animation frames in the first second is longer than 100 ms

### Requirement: Hidden modes do no work
The mode that is not shown SHALL do no rendering or highlighting of the page:
the preview SHALL NOT render while Write mode is shown, and the editor SHALL
NOT parse or highlight while preview is shown.

#### Scenario: Preview open
- **WHEN** a page is open in preview and its text changes on disk
- **THEN** only the preview is rendered again

### Requirement: Budgets checked by an automated test
The e2e suite SHALL measure the open and leave times and the longest frame gap
for the 137 KB fixture page and print them. It SHALL fail on the budgets only
when asked to (the budgets hold on the reference machine, not on the virtual
display of CI).

#### Scenario: Budget run
- **WHEN** the switch-timing e2e runs with the budget check enabled on the reference machine
- **THEN** it passes only if all budgets of this capability hold
