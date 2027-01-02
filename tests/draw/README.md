# Tests of Markup

`tests/draw.sh` runs in a private desktop with an imitated pen. Nothing appears in your session. It draws on the processor, not on the graphics chip, see [docs/dev-tools.md](../../docs/dev-tools.md). How Markup works, and what was measured, is in [docs/draw-on-screen.md](../../docs/draw-on-screen.md).

Parts of the full check, `scripts/check.sh`:

- `draws`: writing, pressure, widths.
- `tools`: the buttons, Undo, highlighter, eraser, pictures.
- `below`: what reaches the slides below.
- `ends`: everything that can go wrong ends with a desktop that works.
- `odd`: moments that a review of the code found.
- `far`: writing on a copy of another screen.
- `far_ends`: nothing of the copy stays behind, however it ends, also when screens change.
- `far_sizes`, `far_upright`: screens of other sizes and scales, one that is upright, several at once.
- `alone`: without the lower screen.
- `colors`, `colors_both`, `colors_palm`: custom colors, with the sketch pad open too, and with a palm.
- `main_toolbar`: with the toolbar on the main screen.
- `lower_main`: a copy on the lower screen, and the lower screen going off.
- `bare`: a laptop without a lower screen, with an external one and without.
- `real`: InkDock as it is installed, with its own toolbar and settings.
- `taps`: not Markup, but it needs the imitated pen: buttons of the PDF window, its drop-downs and the sketch pad work at the first tap, also when it slides. A tap beside a drop-down only closes it.
- `taps_bar`, `taps_bar_lower`: the other buttons of the PDF window the same way: Signature, Erase, Clear page, Undo, Redo and Save a copy.

Parts for pictures and for comparing:

- `INKDOCK_UI_SHOTS=<folder> tests/draw.sh pictures`: the picture for the README, and those for a review.
- `tests/draw.sh share`: what others see when the screen is shared, through the portal, and when one window is shared.
- `tests/draw.sh window`: how a see-through window of a program behaves instead.
- `tests/draw.sh far_share`: the same for the other screen, the main one with the copy, and one window.
- `INKDOCK_UI_SHOTS=<folder> tests/draw.sh far_pictures`: the picture with three screens for the README, and those for a review.

Parts that measure. **They use the real graphics chip and can freeze your whole desktop.** It has hung three times in tests. Save your work and end every recording and call first. They are never part of the full check.

- `INKDOCK_DRAW_LIMIT=150 tests/draw.sh --real-chip heavy`: the highlighter, Undo with 500 lines, and the memory.
- `INKDOCK_DRAW_LIMIT=150 tests/draw.sh --real-chip far_speed far_speed_4k`: the times, processor and memory with a copy.
- `tests/draw.sh --real-chip copy`: the experiment before it: a copy of the windows only, or of everything.
- `INKDOCK_DRAW_LIMIT=240 INKDOCK_PROGRAMS=$PWD/target/release tests/draw.sh --real-chip speed sketch sketch_large`: the times. Needs `scripts/limited.sh cargo build --release --locked -p sign-app` first.
