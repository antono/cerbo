# visual-zoom Specification

## Purpose

TBD - created by archiving change fullscreen-visual-zoom. Update Purpose after archive.

## Requirements

### Requirement: Open a picture or diagram fullscreen
A click on a picture or on a drawn mermaid diagram SHALL open it in a fullscreen viewer that covers the whole window. This SHALL work in a page's preview, in the agent's messages and in the image attachment viewer, which also has a fullscreen button. A picture inside a link SHALL NOT open the viewer: the click follows the link. A mermaid block that failed to draw SHALL NOT open the viewer.

#### Scenario: Picture in the preview
- **WHEN** the user clicks a picture in a page's preview
- **THEN** the fullscreen viewer SHALL open showing that picture, fitted to the screen

#### Scenario: Diagram in an agent message
- **WHEN** the user clicks a drawn mermaid diagram in an agent message
- **THEN** the fullscreen viewer SHALL open showing that diagram

#### Scenario: Image attachment
- **WHEN** the user opens an image attachment and clicks the picture or the fullscreen button
- **THEN** the fullscreen viewer SHALL open showing the attachment

#### Scenario: Linked picture
- **WHEN** the user clicks a picture that is inside a link
- **THEN** the link SHALL be followed and the fullscreen viewer SHALL NOT open

### Requirement: Zoom and pan
The fullscreen viewer SHALL open with the content fitted to the screen. The mouse wheel and a two-finger pinch SHALL zoom toward the pointer or the fingers; dragging SHALL pan. Buttons SHALL zoom in, zoom out, fit to the screen and show the content at 100%, and the keys `+`, `-` and `0` SHALL zoom in, zoom out and fit. The zoom SHALL stay between 10% and 1000% and SHALL be shown as a percentage. A diagram SHALL stay sharp at any zoom: it is drawn at the zoomed size, not stretched as a bitmap.

#### Scenario: Wheel zoom
- **WHEN** the user turns the wheel up over the content
- **THEN** the content SHALL grow and the point under the pointer SHALL stay under the pointer

#### Scenario: Buttons
- **WHEN** the user presses 100% and then Fit
- **THEN** the content SHALL be shown at its own size, then fitted to the screen again

#### Scenario: Pan
- **WHEN** the user drags the zoomed content
- **THEN** the content SHALL move with the pointer

### Requirement: Close the fullscreen viewer
Esc, the close button and a click on the backdrop outside the content SHALL close the viewer and leave the page as it was. While the viewer is open, the app's other hotkeys SHALL NOT run. On a phone every button of the viewer SHALL be on the screen.

#### Scenario: Esc
- **WHEN** the viewer is open and the user presses Esc
- **THEN** the viewer SHALL close and the page SHALL stay open in the same mode

#### Scenario: Phone
- **WHEN** the viewer is open on a phone-sized window
- **THEN** the zoom and close buttons SHALL be on the screen
