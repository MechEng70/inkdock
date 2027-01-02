# Running the checks

What to install is in [CONTRIBUTING.md](../CONTRIBUTING.md). This page says how the checks work.

`scripts/check.sh` runs formatting, lint, all tests, `cargo audit`, Semgrep and Snyk. `scripts/check.sh --offline` leaves out the last three. A full run takes about 40 minutes on the test laptop. It is split into turns, because `limited.sh` stops a run after 15 minutes: first everything without a large private desktop, then four turns of `tests/toolbar.sh`, two of `tests/ui.sh` and two of `tests/draw.sh`. Each goes through `scripts/limited.sh`:

- It does not start with less than 10 GB of available memory.
- Everything runs in a systemd scope of the user, with at most 8 GB of memory and 1 GB of swap. Above that the checks are killed, not the desktop.
- Only one run at a time, 4 build jobs, never more than one private GNOME session, and at most 15 minutes.
- The lowest priority for the processor and the disk, and at most three quarters of the processor. One quarter is always left for whoever works on the computer.
- What is left after a failed or interrupted run is stopped and deleted, at the latest by the next run. Temporary files are in `~/.cache/inkdock-check`, not in `/tmp`, which is memory.

`tests/ui.sh redline_speed` is not a part of it. It measures how far the pen is behind on a scan of 600 dpi, drawn with the processor. It prints the numbers.

`tests/toolbar.sh`, `tests/ui.sh`, `tests/draw.sh`, `tests/service.sh` and `tests/install.test.sh` do the same when started alone. Do not work around it, for example to repeat a test many times side by side.

**Why:** a private GNOME session holds about 0.5 to 1 GB, mostly graphics buffers. Those are shared memory that no process list shows. Starting the toolbar test 4 times at once made 24 sessions and used up the memory of a computer.

The checks only read whether the limits are set, so **an out-of-memory message always means a real problem.** The one test that uses too much on purpose is `tests/manual/memory-limit.sh`. Run it only after a change to `scripts/limited.sh`.

A full run holds about 2.5 GB in programs, and up to about 4.5 GB with cached files.

## No test uses the graphics chip

Private desktops and test windows draw on the processor, with Mesa's llvmpipe.

- `tests/desktop/sandbox.sh` has the sandbox for all of them. Its `/dev` has no `/dev/dri` and no `/dev/nvidia*`, so nothing in it can open the chip.
- `tests/desktop/watch.sh` starts each test desktop. It refuses to start if such a device is there. Then it looks twice a second at what every program in the sandbox has open, and ends the desktop if it finds one. If GNOME Shell did not really draw with llvmpipe, the test does not count.
- llvmpipe gets no threads of its own (`LP_NUM_THREADS=0`). With them, the private GNOME Shell crashed in 4 of 10 runs of `layout-looks`, inside Mesa and Mutter. The damaged values looked like parts of a picture. Without them it did not in 10 runs. This was never seen with the real chip.
- `tests/no-chip.test.sh` proves both with the smallest possible desktop, and fails if a script starts a desktop in another way.

**Why:** on 2026-12-30 (twice) and 2026-12-31 the Intel graphics chip of the test laptop hung while `tests/draw.sh` ran, each time in the part `real`. The private desktop shares the chip with the real one, which hung too. The first hang came hours after an update of Mesa to 26.3.3. The cause is not proven.

Measuring speed makes sense only on the real chip: `tests/draw.sh --real-chip <part>`, for the parts `speed`, `far_speed`, `far_speed_4k`, `heavy`, `copy`, `sketch` and `sketch_large`. **It can freeze your desktop.** It says so, and waits 20 seconds. The full check never does it.

## Snyk

Snyk needs an account. If it should use another organization than your usual one, set `INKDOCK_SNYK_ORG` to its name.

## Pictures for the README and features.md

```
INKDOCK_UI_SHOTS=$PWD/docs/images tests/toolbar.sh pictures
INKDOCK_UI_SHOTS=$PWD/target/shots tests/draw.sh pictures   # Copy only markup.png from there.
INKDOCK_UI_SHOTS=$PWD/target/shots tests/toolbar.sh main-small   # main-1080-100-open.png is main-screen.png.
INKDOCK_UI_SHOTS=$PWD/target/shots tests/draw.sh far_pictures   # screen-copy.png is markup-screen.png in docs/images.
```

It takes them on the private test desktop, with made-up content. Look at each one before you publish it.

## Needed to run the finished programs

| Package | Used for |
|---|---|
| gtk4, libadwaita | App window |
| pango, gdk-pixbuf2, graphene, glib2 | Used by GTK |
| cairo, cairo-gobject | Drawing |
| poppler-glib (and poppler) | Showing PDF pages |
| qpdf-libs | Writing the signed copy |
| pulseaudio-libs | The microphone switch |
| libstdc++, libgcc, glibc | Basic system libraries |

If you remove the build tools later, do not use `dnf history undo`. It could remove one of these. Read dnf's list before you agree.
