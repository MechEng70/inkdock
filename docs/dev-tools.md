# Running the checks

What to install is in [CONTRIBUTING.md](../CONTRIBUTING.md). This page says how the checks work.

`scripts/check.sh` runs formatting, lint, all tests, `cargo audit`, Semgrep and Snyk. `scripts/check.sh --offline` leaves out the last three. A full run took about 10 minutes on the test laptop. It runs through `scripts/limited.sh`:

- It does not start with less than 10 GB of available memory.
- Everything runs in a systemd scope of the user, with at most 8 GB of memory and 1 GB of swap. Above that the checks are killed, not the desktop.
- Only one run at a time, 4 build jobs, never more than one private GNOME session, and at most 15 minutes.
- What is left after a failed or interrupted run is stopped and deleted, at the latest by the next run. Temporary files are in `~/.cache/inkdock-check`, not in `/tmp`, which is memory.

`tests/toolbar.sh`, `tests/ui.sh`, `tests/service.sh` and `tests/install.test.sh` do the same when started alone. Do not work around it, for example to repeat a test many times side by side.

**Why:** a private GNOME session holds about 0.5 to 1 GB, mostly graphics buffers. Those are shared memory that no process list shows. Starting the toolbar test 4 times at once made 24 sessions and used up the memory of a computer.

The checks only read whether the limits are set, so **an out-of-memory message always means a real problem.** The one test that uses too much on purpose is `tests/manual/memory-limit.sh`. Run it only after a change to `scripts/limited.sh`.

A full run holds about 2.5 GB in programs, and up to about 4.5 GB with cached files.

## Snyk

Snyk needs an account. If it should use another organization than your usual one, set `INKDOCK_SNYK_ORG` to its name.

## Pictures for the README

```
INKDOCK_UI_SHOTS=$PWD/docs/images tests/toolbar.sh pictures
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
