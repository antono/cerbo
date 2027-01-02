# Design

## Context

Rune turns fingers into the events the board has already
([`touch_machine.rs`](https://github.com/anomalyco/rune/blob/81485f63ea61d5a818ba020873cd4478aef8242e/crates/rune-runtime/src/runtime/input/touch_machine.rs)):

```
one finger   -> on_drag     Down, Move after 8 points, Up
two fingers  -> on_magnify  the change of their distance, at their middle
             -> on_wheel    the move of their middle
second finger during a drag -> on_drag Up with cancelled(), then the two above
two taps within 40 points   -> clicks == 2
```

So no gesture has to be recognised here. What is missing is how the board answers.

## Decisions

1. **A cancelled touch keeps the view.** `put_back` restores the board and the camera. For a finger only the board and the selection go back: the camera stays, or the board would jump when the second finger lands. A mouse drag ended by Escape still restores both.
2. **The selection is part of the gesture.** A press selects at once. When it turns out to be a pinch, the selection from before the press returns.
3. **Reach depends on the pointer.** `Drag::touch()` says what pressed. A finger reaches 22 points, so a target is 44 wide; a mouse keeps 8. On a card drawn small the reach is at most a quarter of its shorter side, so that its middle still moves it.
4. **Handles look the same.** Only the reach grows. Larger dots would hide small cards.
5. **Tools of 36 points in a narrow window,** the size of `cerbo-desktop`. Eight of them, the lines between and the padding need less than 360 points, the smallest window.

## Non-goals

- Own recognition of gestures with `on_touch`.
- Going on with one finger after a pinch. Rune ends the gesture there; lifting and touching again moves the board.

## Risks

- Tests drive Rune's `Runtime::touch`, not a touchscreen. How it feels has to be tried by hand on a device.
