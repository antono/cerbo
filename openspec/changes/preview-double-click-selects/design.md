# Design

The page is a `GtkTextView`, which selects a word on a double click by itself.
The code that turned it into a switch of the mode, and dropped the selection
again, is removed together with its event. The view still counts the presses
itself, so that a double click on a link opens it once.
