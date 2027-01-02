# Markup: writing over a screen (phase 3)

The pen writes over everything on the main screen, above all over slides. It is a layer in the extension. The user tried the first version with the real pen on 2026-12-29: ink at the tip, pressure, ink that stays while the slides change, and a palm that moves nothing.

## Decisions (user, 2026-12-29)

1. A layer in the extension, not a window of the app.
2. While the pen is near, the mouse and fingers on the main screen wait.
3. Ink stays when the slide changes. Clear is one tap.
4. With a version of GNOME that it was not tested with, Markup is off and says so. The rest of InkDock works.

## Why a layer

"Tried" means in the private desktop, "source" means read in mutter 51.2, GNOME Shell 51.2 or the portal 51.0.

| | A see-through window of the app | A layer in the extension (chosen) |
|---|---|---|
| Only the pen is taken | No. A Wayland window takes pen, mouse and touch together, or none (tried) | Yes, while the pen is away from the screen (tried) |
| Fullscreen slides below | GNOME puts black behind a fullscreen see-through window (tried). Not fullscreen, it stays 32 points short of the screen's height | Ink is above them (tried) |
| Top bar, dock, menus | Below them (source) | Above them. The mouse still works in them |
| Keyboard | The slides lose it (tried) | Stays with the slides. Only Escape is taken (tried) |
| Time until a point is seen | Like the large sketch pad: 37 to 41 ms on average | About 5 ms on average |
| A mistake | Closes the app | Can end the desktop. Mistakes in JavaScript are caught, a crash of GNOME Shell is not |

`tests/draw.sh window` shows how the other way behaves.

## The parts

All in `extension/inkdock@inkdock.org`:

| File | What it does |
|---|---|
| `markup.js` | Starts and ends it, and puts the others together |
| `sheet.js`, `paper.js` | Show the ink on one screen |
| `penlayer.js` | Takes the pen on one part of a screen |
| `scale.js` | Between the two: a place of the pen to a place of the ink |
| `copy.js`, `pointer.js` | The live copy of another screen, and the mouse in it |
| `view.js`, `touches.js` | Zoom and place of the copy, and what two fingers mean. No GNOME in them |
| `screens.js`, `arrange.js` | Which screens there are, and the small picture of them |
| `drawing.js` | The lines, Undo, Redo, the eraser. No GNOME in it |
| `inks.js` | Colors and widths, and what each program starts with |
| `markuppanel.js` | The buttons |
| `escapekey.js` | Takes Escape and gives it back |
| `pressure.js`, `InkDockPen-1.typelib` | Read the pressure |
| `tested.js` | The versions of GNOME that it was tested with |

- **Pen.** `penlayer.js` sees every event first (`Clutter.Event.add_filter`). When the pen comes near, the layer becomes the thing under the pen, and stops being that when the pen leaves. GNOME remembers what is under the pen, so it is made to look again at once. Otherwise a quick tap reaches the slides.
- **Ink.** One picture as large as the screen (2880 x 1800, 21 MB) in the memory of the graphics card. Each new piece of a line is drawn into it once, and GNOME redraws only the small area around that piece. So a full screen costs no more than an empty one. A finished line is one shape, which makes Undo fast. The ink is not written to the disk except with Save.
- **Pieces that do not show.** Two pieces meet at every point, and both cover a part of the same pixels at the soft edge. Drawn over each other they made every joint too dark: dots in a thin line, and a hard edge where the pen was slow. So each piece also knows the one before it, and adds only what it covers more than that. Measured against the same line drawn in one piece, a pixel was up to 134 of 255 off before and is 3 now, at 100 and at 150 percent, for lines of 1.6 to 16 pixels. Drawing with the pen takes as long as before (29 microseconds for a piece, on the processor). The sketch pad and the signing app fill a whole line at once and never had this.
- **Highlighter.** 5 mm wide, 40 percent. The line that is being drawn is opaque in a second picture, which is shown see-through. So it is no darker where it crosses itself.
- **Mark.** A small dot in the pen's color shows where the pen is. It is only moved, and hidden while the pen writes, so it costs the ink nothing.
- **Panel.** On the lower screen beside the toolbar. It looks for a free place, away from docks, the number pad and InkDock's windows. Without a lower screen it is on the main screen, where it can be moved and folded up. It is a part of GNOME Shell and not a window, so it never takes the keyboard.
- **Pressure.** GNOME 51 describes `clutter_event_get_axes` to extensions as one number instead of a list, so JavaScript cannot read the pressure. `InkDockPen-1.gir` describes the same function correctly. It takes GNOME's own `Clutter.Event` and must not describe that type again: then all of GNOME Shell could get events without functions. `extension/describe` has the few lines that `g-ir-compiler` needs for that. It is data and holds no program, but it is made for one version of mutter. Without it all lines have one width.
- **Fullscreen.** While it is on, GNOME may not show fullscreen windows directly (`disable_unredirect`). A fullscreen video needs a little more power meanwhile.

**A new version of GNOME:** run `tests/draw.sh` with it, try it with the real pen, then add the number in `tested.js`.

## It cannot lock anybody out

Each of these ends it and leaves a desktop that works. All are tested in `tests/draw.sh` or `tests/toolbar.sh markup`:

- Escape, also in the middle of a line, in the overview and with a dialog of GNOME open. One Escape ends Markup, the next one reaches the slides, also if the first is held down.
- The button on the toolbar, End on the panel, End Markup in the menu. None of them needs InkDock's service. With a copy on the main screen the top bar is under it, and so is the toolbar if it is there too. Then the menu and that button are there only after Pause. End always is.
- A mistake in its own code, also one that comes back while it ends.
- GNOME takes away the ink, the pen layer or the panel.
- The screens change in any way, the screen is locked, or InkDock is turned off as an extension.
- If Escape cannot be had, it does not start.
- If the pen says nothing for 1.5 seconds, mouse and touch work again. A pen that only rested goes on writing.
- It is never on after a login: nothing starts it.

**After the end** only one small button is left, "Bring back", because Escape is also the habit for ending a slide show. It stays for five seconds, and a line on it gets shorter. It goes at once with the first tap, click or pen stroke anywhere else, and the program there still gets it. Without animations in GNOME there is no line, and the five seconds are the same. GNOME also leaves animations out while the screen is shared or recorded. The lines are kept in memory until then. The lock screen forgets them at once.

- Touches, and presses on parts of GNOME Shell, can be seen with a filter for events. A press of the mouse or the pen on a window cannot: GNOME gives it to the window before any filter. But it then says `focus-window`, each time, also for the window that has the focus already, and the event of the press is still the current one. When a window comes, goes or is brought to the front by a program there is no such event, so that ends nothing.
- A touch beside the button does not count while the pen is near, because it is a palm.

Not covered: GNOME Shell itself crashes or hangs. And a program that has asked GNOME for all keys, such as a virtual machine or a remote desktop, gets Escape instead of Markup. The three buttons work then, with a copy only End until Pause. GNOME offers extensions no way around that.

## Times

From the moment the imitated pen reports a point until a picture with ink at that point is ready, in the private desktop on the UX8402VV. The screen itself and the real pen add their own time, which is not in here. Milliseconds:

| | Average | 95 of 100 under | Worst |
|---|---|---|---|
| Short lines | 5.8 | 9.3 | 10.5 |
| One long line | 5.4 | 8.9 | 38.7 |
| Short lines on a full screen | 6.1 | 9.3 | 47.9 |
| Highlighter, short lines | 5.8 | 9.3 | 10.1 |
| Highlighter, one long line | 6.2 | 10.3 | 23.4 |
| Pen, with 500 lines there | 5.9 | 9.2 | 9.9 |
| Highlighter, with 500 lines there | 5.8 | 9.3 | 32.4 |
| For comparison: the sketch pad, short lines | 23.3 | | |
| For comparison: the large sketch pad, short lines | 36.7 | | |

The worst ones are single points in about a thousand, and differ from run to run. The two rows of the sketch pad were measured with the first version.

| With 500 lines | Work, average | On the screen after, average | At most |
|---|---|---|---|
| Undo | 1.1 | 3.6 | 6.5 |
| Redo | 1.1 | 3.9 | 6.6 |
| Clear, once | 0.7 | 1.4 | 1.4 |
| Undo after Clear | 1.7 | 4.5 | 15.3 |

- **Processor,** of one core: GNOME Shell needs about 1 percent more or less than without Markup when nothing is drawn, and about 22 percent while the pen writes without a stop.
- **Memory of GNOME Shell,** its own and for graphics: 120 and 590 MB before, 122 and 652 with Markup on, 290 and 937 with 500 lines. After ten quick starts and ends in a row the graphics part was 1684 MB, and 516 MB ten seconds later: the driver keeps memory for a while, and gives it back.

Repeat it with the commands in [tests/draw/README.md](../tests/draw/README.md).

## Markup on another screen

For a projector, or a monitor without touch. The laptop's main screen shows a live copy of the other screen, and the pen writes on the copy. The ink is on both. `tests/draw.sh far` and the parts whose names begin with it test this.

**Start.** With no other screen connected nothing changes. With others, the panel shows them as they are arranged, with the last one marked. That is two taps in all: Markup, then the screen. With "always ask for the screen" off in Settings it is one tap. "Screen" in the panel changes to another one. While it asks, nothing is taken: the pen, the mouse and Escape work as always.

**The copy.** Everything that GNOME draws on that screen: windows, top bar, dock, menus, messages. The other way, a copy of the windows only, leaves out all but the windows, and costs a little less with a film. The mouse is in neither, so `pointer.js` draws it into the copy. What GNOME puts beside all that is left out, such as another copy or its own screenshot flash.

- It cannot show itself, because it lies beside `Main.uiGroup` and not in it.
- Whole screen, true shape, black where it does not fit. A blue frame and "Copy of" with the name say that it is not the real thing.
- It covers the main screen and takes nothing from the programs there. The mouse and fingers cannot press what is hidden below it.
- GNOME would redraw a copy of everything on all screens for each change. The copy therefore says which part of it can be seen, and only that is drawn again. With nothing changing nothing is drawn.
- What GNOME shows of its own would be under the copy, and would still take the keyboard and the buttons: a question for a password, the end of the session, the overview, Alt+Tab, a menu. The copy goes while one of them is open, wherever it is, and comes back by itself with the same zoom.
- A new window that opens on the main screen and takes the keyboard pauses Markup, so that it can be seen. "Go on" is a tap. One that does not take the keyboard stays under the copy until Pause.
- InkDock's own messages are on the lower screen meanwhile. Without one, or if the copy is on the lower screen itself, they are in the panel, because everything else is under the copy. If the panel is folded up or shows another page, they are below its top line. "Screen off" waits until Markup has ended: the lower screen is dark then, and GNOME notices it seconds later.
- The toolbar, if it is on the main screen, is under the copy too. See design.md, "On the main screen".

**Ink.** Lines belong to pixels of the other screen, so they are sharp there, and Save picture has its size. The copy shows the same picture, smaller. A pen width in millimetres is one of the laptop's screen at 100 percent, so writing looks on the copy as it does on the laptop. For the audience it is as wide in relation to the slide. No line is thinner than 2 pixels of the other screen. The zoom does not change the width.

**Zoom.** Only in the copy, the audience sees no difference. The rules are those of `crates/ink-core/src/view.rs` and `touches.rs`, written again in `view.js` and `touches.js`, because the extension cannot call Rust. Two things differ: 100 percent is the whole screen and nothing is smaller than that, and the edge of the screen does not slide into the view. The most is 400 percent.

**Pause** takes the copy away, because what the pen should then work on is below it. The ink stays on the other screen. "Go on" brings the copy back with the same zoom. The column for the zoom comes and goes with the copy. When it comes, the panel gets a new place, so that it never reaches into the other screen. When it goes nothing moves.

**Keyboard and mouse** stay with the program on the other screen. If the keyboard is somewhere else at the start, the topmost window there gets it, so that the slides can be changed at once.

**Sharing** (tested through the portal): the other screen shows the program and the ink, without buttons or copy. The main screen shows the copy with the ink. One window shows no ink.

**Ends.** All those below, and also: that screen is unplugged, or any screen gets another resolution, scale or place, or the lower screen is turned off. "Bring back" offers the ink only if the screen is there with as many pixels as before. If there were two of the same kind and number, only the same plug counts.

**Numbers.** As in "Times", with the main screen at 120 pictures a second and the other one at 60. Milliseconds until the picture is shown:

| | Average | 95 of 100 under | Worst |
|---|---|---|---|
| In the copy, 1920 x 1080 at 100 percent | 7.9 | 11.5 | 12.6 |
| In the copy, at 300 percent | 7.4 | 11.3 | 12.5 |
| On the other screen, 1920 x 1080 | 10.4 | 18.2 | 20.2 |
| In the copy, 3840 x 2160 at 100 percent | 7.9 | 11.5 | 12.8 |
| In the copy, at 300 percent | 7.6 | 11.4 | 12.8 |
| On the other screen, 3840 x 2160 | 10.5 | 18.4 | 42.7 |

A screen with 60 pictures a second shows a new one every 16.7 ms, so a point waits 8.3 ms on average for the next one, whatever a program does. The picture itself is ready after 9.5 ms on average.

Processor, of one core of GNOME Shell, and memory for graphics:

| | 1920 x 1080 | 3840 x 2160 |
|---|---|---|
| Markup off, a still slide | 0.7 percent | 1.2 percent |
| The copy, a still slide | 0.7 | 1.0 |
| Writing without a stop | 47 | 46 |
| Markup off, a film | 8.7 | 4.7 |
| The copy of the film | 28 | 14 |
| Writing beside the film | 59 | 49 |
| Memory for graphics, the copy more than off | 39 MB | 93 MB |

The film of the test has 60 pictures a second at 1920 x 1080 and only 34 at 3840 x 2160, so the two columns cannot be compared for it. After the end the memory for graphics is given back.

## What does not work, or is not known

- While the pen is near the screen, and for up to 0.7 seconds after the start, the mouse and fingers do nothing on the main screen.
- The pen cannot press anything on the main screen while Markup is on. Pause is for that.
- On another screen, a window that opens on the main screen without taking the keyboard lies under the copy until Pause or the end. So begin sharing first.
- The keyboard that GNOME shows on the screen, for use without a real one, is under the copy.
- A mistake in the program while changing screens loses the ink.
- A palm that lands before the pen is near reaches the program below.
- The side button of the pen does nothing in Markup.
- A tap on Save picture needs a moment, about as long as a screenshot.
- Not tested: other versions than GNOME 51, a real call, external monitors and projectors with real hardware, two screens with real pictures at different rates, NVIDIA graphics.
