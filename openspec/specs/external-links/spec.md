# external-links Specification

## Purpose

Shows the address of a link before it is followed and opens external link
schemes, including `tg:`, with the system's default application.

## Requirements

### Requirement: Link address popover

Hovering or focusing a link with a non-empty target SHALL show a popover with
the link's address, without changing the page or taking pointer events away
from the link. The popover SHALL hide when the pointer leaves the link, focus
leaves it, the page scrolls, a pointer is pressed elsewhere or `Escape` is
pressed. A link whose target is empty or `#` SHALL NOT show a popover.

#### Scenario: Hover an external link
- **WHEN** the pointer rests on a link with address `https://example.org/137`
- **THEN** a popover shows `https://example.org/137`

#### Scenario: Leave the link
- **WHEN** the pointer moves off the link
- **THEN** the popover disappears

#### Scenario: Telegram link
- **WHEN** the pointer hovers a link with address `tg://resolve?domain=cerbo`
- **THEN** the popover shows `tg://resolve?domain=cerbo`

### Requirement: External link schemes open outside the app

A click on an external link with scheme `http`, `https`, `mailto`, `tel` or
`tg` SHALL hand its address to the system default handler, from the page
preview, the agent chat and canvas markdown, database cells and the global
link guard. Other links SHALL NOT navigate the webview.

#### Scenario: Open a Telegram link
- **WHEN** the person clicks a rendered link `tg://resolve?domain=cerbo` in a page preview
- **THEN** the address is passed to the system URL opener

#### Scenario: Unknown scheme
- **WHEN** the person clicks a link `file:///etc/passwd`
- **THEN** nothing opens and the app stays on the current page

### Requirement: Telegram links are allowed by the desktop shell

The desktop capability scope SHALL allow opening `tg:` URLs with the opener,
and the navigation guard SHALL hand `tg:` URLs to the opener instead of
blocking them silently.

#### Scenario: Navigation guard sees a Telegram URL
- **WHEN** the webview tries to navigate to `tg://resolve?domain=cerbo`
- **THEN** the navigation is refused and the URL is handed to the opener
