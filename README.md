# InkDock (beta)

A touch toolbar for laptops with a second screen below the main one. Sign, redline and highlight PDFs with the pen, sketch, write over your slides, type on a number pad, and switch the camera, the microphone and the lower screen. Made for the ASUS Zenbook Pro 14 Duo OLED. Free, for GNOME on Fedora.

![Two screens. Main screen: a slide with thin red notes and a yellow highlighter line. Lower screen: the toolbar at the left edge, and the buttons of Markup](docs/images/markup.png)

Taken in a test session with made-up content. [More pictures](docs/features.md#pictures)

## Read this before you install

- **This is a beta.** Expect bugs. Use it at your own risk: it comes with no warranty, and it switches a screen and your cameras.
- **A small helper runs as root,** to switch the lower screen and the cameras. You install it yourself, with two commands. After that, any program running as you can turn your camera on or off.
- **Tested on one laptop only:** a UX8402VV with Fedora 45, GNOME 51 and Wayland, with Secure Boot and SELinux off.
- **Laptops with one screen were only tested on a simulated one.** No real one has run InkDock yet.
- **No independent security review.** AI tools and scanners have checked it. That does not count as one. See [SECURITY.md](SECURITY.md).
- **The signature is a drawing, not a digital signature.** It does not prove who signed, and it does not protect the file from changes.
- **Camera off is a convenient switch, not protection against harmful software.** After a restart the cameras work until about 3 seconds after you log in. See [its limits](docs/camera-and-microphone.md).
- **Only open PDFs you trust.** They are opened without a sandbox.
- **Not affiliated with, made by or supported by ASUS.**
- **Built with Claude Code,** an AI coding tool.

Read [Lower screen dark?](#lower-screen-dark) too, or keep it on your phone.

## What it does

- **Toolbar:** large buttons on the lower screen. You choose which, where, and how they look. On a laptop with one screen it hides at the edge of that.
- **PDF window:** sign, redline and highlight a PDF with the pen, all in one window. It saves one new file and never changes the original. After you save and close the window, the marks can't be changed any more.
- **Sketch:** draw with the pen, then copy it into any program, or save it as PNG or SVG.
- **Markup:** write over everything on the screen, such as slides, also on a projector. Escape ends it. Anyone who sees your whole screen sees the ink. [Good to know](docs/markup.md)
- **Number pad:** types into the program you are using.
- **Camera and Mic:** one tap turns off every USB camera, or mutes every microphone. The microphone key can do the same, if you turn that on in Settings.
- **Lower screen:** turn it on or off with Super+F8, and change its brightness.

Everything in detail: [What InkDock does](docs/features.md).

## Compared with ScreenXpert

ScreenXpert is ASUS's own Windows software for these laptops. This is what its public guides list, and what InkDock has.

| Feature                                                | ScreenXpert (Windows) |      InkDock (Linux)       |
| ------------------------------------------------------ | :-------------------: | :------------------------: |
| Brightness of the lower screen                         |           ✓           |             ✓              |
| Camera on and off                                      |           ✓           |             ✓              |
| Microphone on and off                                  |           ✓           |             ✓              |
| Number pad                                             |          ✓ *          |             ✓              |
| Show Desktop                                           |           ✓           |          Planned           |
| Quick keys, such as Copy and Paste                     |          ✓ *          |          Planned           |
| Keyboard off                                           |           ✓           | Planned, also the touchpad |
| Move windows between screens, or stretch one over both |           ✓           |             No             |
| Launcher and app groups                                |           ✓           |             No             |
| Lower screen as a touchpad                             |           ✓           |             No             |
| Handwriting to text                                    |          ✓ *          |             No             |
| **More in InkDock**                                    |                       |                            |
| Sign PDFs with the pen                                 |          **           |             ✓              |
| Redline and highlight PDFs                             |           -           |             ✓              |
| Sketch pad                                             |           -           |             ✓              |
| Write over slides, also on a projector                 |           -           |             ✓              |
| Laptops with one screen                                |           -           |             ✓              |

\* Only in the guide for the older ScreenPad 2.0. \*\* ScreenPad 1.0 had Adobe Sign. "-" means that the guides do not mention it. Your laptop may not have everything. Guides: [ScreenPad Plus](https://www.asus.com/us/support/FAQ/1047765), [ScreenPad 2.0](https://rog.asus.com/us/support/FAQ/1044627), read on January 1, 2027.

## What it runs on

- **Fedora 45 with GNOME 51.** Not KDE Plasma, COSMIC or another desktop, and not Silverblue. `install.sh` checks this first and stops on another desktop, another GNOME version or Silverblue.
- **Linux 7.3.4 or newer.** Check with `uname -r`. Some older versions switch the lower screen the wrong way round. Update Fedora and restart first.
- **The ASUS UX8402VV, or a laptop with one screen.** `install.sh` stops on another ASUS with a lower screen.
- **Other systems with GNOME 51,** such as Arch, may work, but nobody has tested them. Please tell us if you try.
- **With Secure Boot on,** InkDock is expected not to switch the lower screen. The rest should work. Do not turn Secure Boot off just for InkDock.

What works where, what was never tested, and known gaps: [What was tested](docs/tested.md).

## Install

There is no package yet, so you build it.

```
sudo dnf install git rust cargo gcc gcc-c++ clang-devel gtk4-devel libadwaita-devel poppler-glib-devel qpdf-devel pulseaudio-libs-devel
git clone https://github.com/MechEng70/inkdock
cd inkdock
scripts/build.sh
./install.sh
```

1. The first command needs root, because it installs Fedora's build tools. The build downloads Rust libraries. The build needs about 3 GB of free memory, so a laptop with 8 GB is enough.
2. `install.sh` installs for your user only and never uses sudo. It takes over Super+F8, Super+F4 and Super+F5 if there is a lower screen, and fills in missing pen settings. Uninstalling puts them back. The microphone key stays as it is until you choose it in Settings. [Everything it changes](docs/install.md#what-inkdock-changes-on-your-computer)
3. It then prints **two commands that need root**. They copy the helper to `/usr/local/libexec/inkdock`, and add the rule that lets you use it without a password. Without them, everything works but the lower screen's switch and the camera's. A third command is optional: it keeps a camera off that you plug in later.
4. **Read [what each command does and how to undo it](docs/install.md#3-run-the-root-commands-that-installsh-prints)** and compare before you run them.
5. Log out and back in. Keep the folder: you need it to uninstall.

[Update](docs/install.md#update) | [Turn it off](docs/features.md#turn-inkdock-off) | [Uninstall](docs/uninstall.md)

## Lower screen dark?

If `uname -r` shows a version older than 7.3.4, or InkDock has no Screen button, go straight to [Get it back](docs/get-it-back.md#the-lower-screen-is-dark). Otherwise:

1. **Press Super+F8.** Super is the Windows key. Unlock the screen first.
2. **Use the menu:** the InkDock icon in the top bar, then **Turn lower screen on**.
3. **Use a terminal** on the main screen: `~/.local/bin/inkdock screen on`

Still dark, a camera that stays off, a pen on the wrong screen, or a desktop that will not start? [Get it back](docs/get-it-back.md) has all steps.

## Roadmap

Plans, not promises. Reports from testers come first. Not planned right now: what has a "No" in the table, and other desktops than GNOME.

1. Typed text and shapes in the PDF window: cloud, box, oval and straight line
2. The size of the toolbar
3. Show Desktop
4. A panel with quick keys
5. Turning off the laptop's own keyboard and touchpad while you draw
6. A package for Fedora on the GitHub release page, so that nobody has to build it. With it comes a guided screen test, so that the lower screen can be switched on more laptops

## Help and more

- **Report a problem** with the [issue forms](https://github.com/MechEng70/inkdock/issues/new/choose). Never attach a signed document or a picture of your signature. Security problems go [here](SECURITY.md), not in a public issue.
- **Build and change it:** [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/design.md](docs/design.md). What is new: [CHANGELOG.md](CHANGELOG.md).

## License

Copyright (C) 2026 MechEng70

InkDock is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It comes with no warranty. The full text is in [LICENSE](LICENSE). This includes the icons in `data/icons`, which were made for this project. Libraries: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

ASUS, Zenbook and ScreenPad are trademarks of ASUSTeK Computer Inc. GNOME and GTK are trademarks of the GNOME Foundation. Fedora is a trademark of Red Hat, Inc. They are used here only to say what InkDock runs on. None of them makes, supports or endorses it.
