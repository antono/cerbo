# Design

- Panels may bring buttons of their own (the agent has three). Beside the tabs
  and the window's buttons there is no room for them so they
  go into the title's row. That row keeps its height without buttons, so
  that nothing jumps from tab to tab.
- The height of a line was measured once, when the field was made. It is
  measured again whenever the text's height changes, which a new text size does.
- Three buttons of the window and the tabs need about 300 px, so the panel is at
  least 320 px wide (it was 250) and starts at that width (it was 280).
