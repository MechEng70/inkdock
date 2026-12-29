# Contributing to InkDock

InkDock is a beta run by one person.

**Issues are welcome. Pull requests are not accepted yet.** This may change after the beta.

What helps most:

- A **laptop report**, above all from a UX8402VV with a fresh Fedora 45, with SELinux and Secure Boot on. That was only tried in a virtual machine, without the ASUS hardware.
- A **review of the root helper** in `crates/helper`. See [SECURITY.md](SECURITY.md).
- A **bug report** with clear steps.

The rest of this page is for people who want to build InkDock, run its checks or change their own copy. The license allows that.

Read [README.md](README.md) and [docs/design.md](docs/design.md) first.

## Memory: read this before you build or test

The tests start private GNOME sessions. Each holds about 0.5 to 1 GB of memory. Running several at once has frozen a desktop before.

- Run **every** build and test through the wrapper, also a quick one:
  ```
  scripts/limited.sh cargo build --locked
  scripts/limited.sh cargo clippy --workspace --all-targets --locked
  scripts/limited.sh cargo test --workspace --locked
  ```
  `scripts/check.sh`, `tests/toolbar.sh`, `tests/ui.sh` and `tests/service.sh` use the wrapper by themselves.
- The wrapper needs **10 GB of available memory** to start. It stops the run above 8 GB of memory plus 1 GB of swap, or after 15 minutes. It uses at most 4 build jobs.
- One run at a time, one test desktop at a time. Do not start test runs side by side, by hand or with agents.
- `tests/manual/memory-limit.sh` causes a real out-of-memory message on your desktop. Run it only if you changed `scripts/limited.sh`.

## Tools

On Fedora 45:

```
sudo dnf install rust cargo clippy rustfmt gcc gcc-c++ clang-devel gtk4-devel libadwaita-devel poppler-glib-devel qpdf-devel pulseaudio-libs-devel mutter-devkit qpdf poppler-utils bubblewrap ShellCheck python3-gobject nodejs-npm pipewire-utils pipewire-pulseaudio pulseaudio-utils v4l-utils firefox
```

|                 |                                                                                                                                                                                                                      |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| What it changes | Installs system packages                                                                                                                                                                                             |
| Why root        | Installing system packages needs it                                                                                                                                                                                  |
| If you skip it  | The build or some tests fail                                                                                                                                                                                         |
| Undo            | Note which packages dnf says are new before you agree. Remove those with `sudo dnf remove --no-autoremove NAME` and read dnf's list first. Do not use `dnf history undo`: it can remove libraries that InkDock needs |

The browser tests also need Google Chrome (`google-chrome`), which is not in the standard Fedora repositories. The packages for building were enough on a new Fedora 45. The others in this list, for the tests, have not been tried there.

Then, for the JavaScript checks:

```
npm ci
```

Use Fedora's Rust. Do not use rustup, and do not add a `rust-toolchain` file.

## Run the checks

```
scripts/check.sh --offline
```

This runs formatting, lint and all tests. `--offline` skips `cargo audit`, Semgrep and Snyk. The full run (`npm run check`) needs those tools and the maintainer's Snyk account. You do not need it.

## Other sudo commands you may see

You do not need these to contribute.

- `scripts/screen-power-test.sh` is a one-time hardware experiment. It must be run with sudo (`sudo bash scripts/screen-power-test.sh`), because it writes to the screen's power switch and reads debug data from the firmware. It turns the lower screen off for about 10 seconds and sets a system timer to turn it back on. Before it starts, it prints this rescue command:
  ```
    sudo bash /run/inkdock-screen-test/restore
  ```
  It tries to turn the lower screen on again. It needs root for the same reason. It changes only the screen's power and brightness. If you skip it while the screen is dark, see "Get it back" in the README. There is nothing to undo.

## Logs and issues

Never include a signed document, a picture of your signature, pen data or personal file names. Use made-up PDFs.

## How InkDock is built

- A failing test comes first, and every bug that is fixed gets a test.
- The scripts never run sudo for the user. They print the command, what it changes and how to undo it.
- Signature data is never logged or saved. That includes pen coordinates.
- Screens and devices are found by ID, never by connector or port.
- InkDock is GPL-3.0-or-later. Copyright (C) 2026 MechEng70.
