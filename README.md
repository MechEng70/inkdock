# InkDock (beta)

A toolbar for the lower screen of the ASUS Zenbook Pro 14 Duo OLED, and a pen app that puts a drawing of your signature on a PDF or lets you sketch.

## Read this first

- **This is a beta.** Expect bugs.
- **It installs a small helper that runs as root,** for the screen and camera switches, and an optional udev rule for newly plugged-in cameras. Every sudo command is explained below. Read it before you run anything.
- **Tested on one laptop only:** ASUS Zenbook Pro 14 Duo OLED UX8402VV, Fedora 45, GNOME 51, Wayland. A part of it was also tried in a virtual machine, without the ASUS hardware. Anything else is untested. See [Not tested](#not-tested).
- **For GNOME only.** It does not work on KDE Plasma, COSMIC or any other desktop. `install.sh` stops there.
- **Use it at your own risk.** It comes with no warranty. It switches a screen panel and your cameras.
- **InkDock is not affiliated with, made by or supported by ASUS.** ASUS, Zenbook and ScreenPad are names of their owners.
- **InkDock was built with Claude Code,** an AI coding tool.
- **It has had no independent security review.** AI tools and scanners have checked it, but that does not count as one. If you can read Rust, a review of the small program that runs as root is very welcome: `crates/helper`. See [SECURITY.md](SECURITY.md).
- **The signature is a drawing, not a digital signature.** It does not prove who signed, and it does not protect the file from changes.

**Dark lower screen, camera that stays off, or a desktop that will not start?** Go to [Get it back](#get-it-back). Read it once before you install, or keep this page on your phone.

## What it does

- **Toolbar** on the lower screen: Sign, Sketch, Number pad, Camera, Mic, Brightness and Screen. In Settings, choose which of them it shows, its side, and whether it hides by itself. Hiding is off until you turn it on. A hidden toolbar comes back with a tap on its tab, a swipe from the edge, or the mouse at the edge.
- **Icon** in the top bar, with a menu. It works even if InkDock is turned off or its service has stopped.
- **Signing app:** open a PDF, click where the signature goes, sign with the pen. It saves a copy as `name-signed.pdf` and never changes the original. If your ink covers form fields, the app asks first. In the copy those fields can stop being fillable. Saving a copy of a digitally signed PDF breaks that digital signature, and the app warns you.
- **Sketch pad:** draw on the lower screen with the pen, then tap Send and paste with Ctrl+V. Save writes a PNG or SVG where you choose. Nothing is saved unless you ask. Resizing never moves the drawing. Pan with two fingers or the Pan button. A button moves it to the main screen and back. Check pen shows whether your pen's eraser and side button work. Without the toolbar, right-click InkDock in the app grid and choose Sketch.
- **Number pad:** types into the program you are using, without taking the keyboard from it. Move it by its bar. A button puts it on the other screen. Settings can put 7 8 9 on top.
- **Keys:** Super+F8 turns the lower screen on or off, also while InkDock is turned off. Where InkDock can't switch the screen, it says why instead. Super+F4 and Super+F5 change its brightness. They do not work on the lock screen.

## What it looks like

Taken in a test session with made-up content. The first two pictures show both screens, each with its name above it. The toolbar is on the lower screen.

![Two screens. Main screen: InkDock's open menu at the top right. Lower screen: the toolbar at the left edge](docs/images/toolbar-and-menu.png)

![Two screens. Main screen: a sample PDF. Lower screen: the toolbar at the left edge, and the signing box with a scribble](docs/images/signing.png)

![The sketch pad on the lower screen, with a drawing of a house and a tree](docs/images/sketch-pad.png)

![The number pad on the lower screen](docs/images/number-pad.png)

![The settings, where you choose the side of the toolbar, auto-hide and the buttons](docs/images/settings.png)

## What works where

|                                         | UX8402VV, Secure Boot off | UX8402VV, Secure Boot on       | Another laptop                                                 |
| --------------------------------------- | ------------------------- | ------------------------------ | -------------------------------------------------------------- |
|                                         | **Tested**                | Expected, **not tested**       | **Not tested,** at your own risk                               |
| Signing app and sketch pad              | Yes                       | Yes                            | Yes. Without the same lower panel they open on the main screen |
| Number pad                              | Yes                       | Yes                            | Yes, as above                                                  |
| Camera and microphone                   | Yes                       | Yes                            | Yes, from the menu if there is no toolbar                      |
| Toolbar on the lower screen             | Yes                       | Yes, without the Screen button | Only with the same lower panel                                 |
| Brightness                              | Yes                       | Yes                            | Only with the same lower panel                                 |
| Each pen on its own screen              | Yes                       | Yes                            | Only with the same pens and screens                            |
| **Turning the lower screen off and on** | **Yes**                   | **No**                         | **No**                                                         |

- "Another laptop" needs `./install.sh --untested-hardware`.
- All of them need Fedora 45, GNOME 51 and Linux 7.3.4 or newer.
- Where turning the lower screen off and on says No, InkDock never touches the screen's power. See [Why is there no Screen button?](#why-is-there-no-screen-button)
- Secure Boot is on in many laptops. Check with `mokutil --sb-state`. Do not turn it off just for InkDock.

## Not tested

- **Any laptop but the one named above.** On another one InkDock never switches the lower screen. The toolbar and brightness need the same lower panel. See the table.
- **Secure Boot itself.** The table says what is expected. One start of the test laptop with the kernel locked down in the way that Secure Boot does it (`lockdown=integrity`) went as the table says: no Screen button, the reason in the menu, and Super+F8 only explained. Camera, microphone, brightness, both pens, signing, sketch pad and number pad worked. That was this one laptop, and Secure Boot was off.
- **A UX8402VV with Secure Boot and SELinux on.** Fedora normally comes with both on. The test laptop has both off. If you try it, please send a laptop report, also if everything works.
- **The camera switch and the microphone switch with SELinux on.** The virtual machine below had no camera and no sound card.
- **Other Linux systems, and other versions of Fedora or GNOME.** `install.sh` stops on any GNOME but 51.

**What was tried in a virtual machine:** a new Fedora 45 with Secure Boot and SELinux on, but without the ASUS hardware. Building, installing with `--untested-hardware`, the menu, signing, the sketch pad, the number pad and uninstalling worked. SELinux blocked nothing of InkDock's. The helper refused to switch the screen there, and refused a login over SSH. This says nothing about the toolbar, the lower screen or the pens.

## Known gaps in this beta

Small things you may notice. They are planned for the next beta.

- **The toolbar does not say why the Screen button is missing.** The reason is in the menu of the top bar icon, and in `~/.local/bin/inkdock status`. Settings may still list a switch for the Screen button. It has no effect there.
- **The menu and "Copy version info" do not show that you installed with `--untested-hardware`.** Please say so in your report. `inkdock status` does show it.
- **`install.sh` asks about crossed pens again at every update,** also if you said no before.
- **Installing or updating replaces a changed Super+F8 command.** If you edited the command of InkDock's own shortcut, note it down first.
- **After a crash of the signing app, the system journal can hold the name and folder of the open PDF.** It stays on your computer. Read logs before you share them.
- **A password window can stay open** after InkDock has given up waiting for it. This should be rare. Choose Cancel.
- **Now and then, the question when you close a sketch may miss a click.** Click again. Your sketch stays until you choose Close.
- **InkDock does not notice a replaced ASUS driver.** It was tested only with the `asus_wmi` driver that comes with the kernel. If you installed another one, do not use the Screen button.

## What you need

- The laptop, system and desktop named above. `install.sh` checks this first and stops on any other laptop, before it changes anything. Testers can go on with `./install.sh --untested-hardware`. InkDock then never switches the lower screen, but the other features can be tried.
- GNOME 51 as the desktop you are logged in to. Having it installed next to KDE Plasma or COSMIC is not enough.
- Not an image-based Fedora such as Silverblue. `install.sh` refuses those for now.
- **Linux 7.3.4 or newer.** Check with `uname -r`. Some older versions, including 7.2.11 on the disc of Fedora 45, switch this lower screen the wrong way round. If yours is older, update Fedora and restart before you install. InkDock also checks for itself how your computer switches the screen. If it can't be sure, it leaves the screen alone, hides the Screen button and says why.
- A build from source. There is no package yet.
- The pen, for signing and sketching by pen. A mouse can draw too, at one width.

## What InkDock changes on your computer

As your user (no password):

- Adds programs to `~/.local/bin`, a GNOME Shell extension, a user service, and an app grid entry.
- Takes over the shortcuts Super+F8, Super+F4 and Super+F5. What they did before is saved, and put back by uninstall.
- Fills in GNOME's pen settings if they are missing or damaged, so each pen works on its own screen. A setting you chose yourself is left alone. If a pen is assigned to the other built-in screen, `install.sh` offers to fix it. The old settings are saved at install, and put back by uninstall.
- Puts your monitor layout back when GNOME moves monitors because the lower screen went off or came back.
- Keeps small files in `~/.local/state/inkdock` and `~/.config/inkdock`. Some contain monitor serial numbers and audio device names. Do not post them.

As root (only if you run the commands yourself):

- A small helper program and a rule that says who may run it.
- Optionally, a rule for newly plugged-in cameras.

InkDock appears in the app grid and in Open With for PDFs. Your default PDF app stays the same.

## Install

### 1. Install the build tools

```
sudo dnf install git rust cargo gcc gcc-c++ clang-devel gtk4-devel libadwaita-devel poppler-glib-devel qpdf-devel pulseaudio-libs-devel
```

|                 |                                                                                                                                                                     |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| What it changes | Installs Fedora packages: the Rust and C compilers and the headers of the libraries InkDock uses                                                                    |
| Why root        | Installing system packages always needs it                                                                                                                          |
| If you skip it  | The build stops with an error, unless you already have them                                                                                                         |
| Undo            | Write down which packages dnf lists as new before you say yes. Later remove those with `sudo dnf remove --no-autoremove NAME`, and read dnf's list before you agree |

This list was enough on a new Fedora 45 Workstation in a virtual machine. If something is missing, please open an issue.

### 2. Get the code, build and install

```
git clone https://github.com/MechEng70/inkdock
cd inkdock
scripts/build.sh
./install.sh
```

The build downloads Rust libraries from the internet. `install.sh` installs for your user only and never uses sudo. Keep the folder: you need it to uninstall.

### 3. Run the root commands that install.sh prints

Without them the lower screen cannot be switched, the Camera button does not work, and the toolbar's brightness slider stays greyed out. Signing, sketching, the Mic button and the brightness keys still work.

The script prints the commands with the real path of your folder. Below, `/path/to/inkdock` stands for that path. The rest should match character for character. If it does not, stop and ask.

**The helper (two commands). Run both.**

```
sudo install -D -o root -g root -m 755 "/path/to/inkdock/target/release/inkdock-helper" /usr/local/libexec/inkdock/helper
sudo install -o root -g root -m 644 "/path/to/inkdock/data/org.inkdock.policy" /usr/share/polkit-1/actions/org.inkdock.policy
```

|                 | First command                                                                                 | Second command                                                                   |
| --------------- | --------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| What it changes | Copies the helper to `/usr/local/libexec/inkdock/helper`, owned by root, and makes the folder | Adds a polkit rule file, `org.inkdock.policy`                                    |
| Why root        | The helper must be a file that your own programs cannot change, because it runs as root       | Only root may say who can run a program as root                                  |
| If you skip it  | No screen or camera switching                                                                 | If you run only the first, InkDock can switch neither the cameras nor the screen |

What this allows: the helper takes exactly one of five words: `screen-check`, `screen-on`, `screen-off`, `camera-on`, `camera-off`. `screen-check` only asks whether the lower screen can be switched, and switches nothing. The person logged in at the computer can run these without a password. That also means **any program running as you can turn your camera on or off.**

To undo both, first turn the lower screen and the camera on. InkDock cannot do that afterwards. Then:

```
sudo rm /usr/share/polkit-1/actions/org.inkdock.policy /usr/local/libexec/inkdock/helper
sudo rmdir /usr/local/libexec/inkdock
```

The first deletes the two files. The second deletes the now empty folder. Root is needed because root owns them. If you skip it, the files stay, and programs running as you can still use the helper.

**The camera rule (optional).**

```
sudo install -o root -g root -m 644 "/path/to/inkdock/data/60-inkdock-camera.rules" /etc/udev/rules.d/60-inkdock-camera.rules && sudo udevadm control --reload
```

|                    |                                                                                                                                              |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| What it changes    | Adds one udev rule and tells udev to read its rules again                                                                                    |
| What the rule does | While InkDock has the cameras off, a newly plugged-in USB camera is switched off before your programs may open it. It does nothing otherwise |
| Why root           | System device rules belong to root                                                                                                           |
| If you skip it     | A camera plugged in while off can be used for about a quarter of a second                                                                    |

To undo it:

```
sudo rm /etc/udev/rules.d/60-inkdock-camera.rules && sudo udevadm control --reload
```

If you skip the undo, the rule stays and does nothing without InkDock.

### 4. Log out and back in

GNOME loads a new toolbar only at login.

## Get it back

Try these in order. You do not need the ones further down if an earlier one works.

### The lower screen is dark

**First run `uname -r`.** If it shows a version older than 7.3.4, the steps below may not work, because some of those versions switch the screen the wrong way round. Do this instead:

1. Turn InkDock off, or it will darken the screen again: `systemctl --user disable --now inkdock.service`
2. Write `4` to the screen's power switch. On those versions 4 means on:
   ```
   echo 4 | sudo tee /sys/class/backlight/asus_screenpad/bl_power
   ```
   Root is needed because the system owns this file. The change lasts until something else switches the screen. To undo it, write `0`.
3. Update Fedora, restart, and check `uname -r` again. Then turn InkDock on with `~/.local/bin/inkdock on`.

With 7.3.4 or newer (if your InkDock has no Screen button, go straight to step 7, because steps 1 to 6 leave the screen alone):

1. **Press Super+F8.** (Super is the Windows key.) It does not work on the lock screen, so unlock first.
2. **Use the menu:** the InkDock icon in the top bar, then **Turn lower screen on**.
3. **Use a terminal** on the main screen:
   ```
   ~/.local/bin/inkdock screen on
   ```
4. **Restart the computer.** While InkDock is on, it lights the lower screen at every login, if it can be sure how to. On the test laptop the screen also came on by itself at a restart with InkDock off. That was seen on this one laptop, and is no promise for yours.
5. **Use a text console** if the desktop does not respond. Press Ctrl+Alt+F3, type your user name and password, then run the command in step 3. Go back with Ctrl+Alt+F2 (on some computers F1).
6. **If InkDock is broken or already uninstalled**, but the helper is still there (this needs no sudo):
   ```
   pkexec /usr/local/libexec/inkdock/helper screen-on
   ```
7. **Last resort**, if the helper is gone too. These two commands write to the screen's power switch directly:
   ```
   echo 0 | sudo tee /sys/class/backlight/asus_screenpad/bl_power
   echo 128 | sudo tee /sys/class/backlight/asus_screenpad/brightness
   ```
   - The first sets the panel's power to 0, which means on (4 means off).
   - The second sets a middle brightness. It is needed: the driver only applies the power value again when the brightness is written.
   - Root is needed because the system owns these files. Nothing is saved: the change lasts until something else switches the screen.
   - To undo: write `4` in place of `0` to turn the screen off again.
   - If `/sys/class/backlight/asus_screenpad` does not exist, stop. Your system does not have the switch InkDock uses.

The screen does not light because of brightness alone? Press Super+F5 a few times.

### Why is there no Screen button?

In this beta, InkDock switches the lower screen only on the laptop it was tested on, and only when it is sure which way the switch works. Before each switch it asks the laptop's firmware whether the screen is really on, and compares that with what Linux says. If it isn't sure, it leaves the screen alone and hides the button. Otherwise it could turn the screen dark and not get it back. Everything else keeps working.

The reason is in the menu of the top bar icon, and in `~/.local/bin/inkdock status`. The usual ones:

- **Linux is older than 7.3.4.** Update Fedora and restart.
- **Secure Boot is on.** Linux is then expected not to let any program ask the firmware this question. With the same kernel lock on the test laptop, but without Secure Boot, it did not. Do not turn Secure Boot off just for this. A later beta may solve it with a test that you run yourself.
- **The laptop is not a UX8402VV.** Nobody has tested the switch there.
- **The firmware and Linux do not agree.** Please open an issue.

If the screen is already dark when this happens, use the last resort above.

### A pen draws on the wrong screen

Open InkDock Settings and click **Reset pen settings**. It asks first, then sets each pen to its own screen. Or run:

```
~/.local/bin/inkdock pens reset
```

InkDock never changes this by itself, because it could be your own choice.

### A camera stays off

While InkDock is on, it remembers that you turned the cameras off, also after a restart. So turn them on:

1. **Toolbar:** tap **Camera**.
2. **Terminal:**
   ```
   ~/.local/bin/inkdock camera on
   ```
   This also works while InkDock is turned off.
3. **If InkDock is broken or already uninstalled:** restart the computer. Cameras come back at a restart when InkDock is not there to turn them off. You can also run:
   ```
   pkexec /usr/local/libexec/inkdock/helper camera-on
   ```

If a call app still sees no camera, reload its page or restart the app.

### The desktop has trouble or will not start after login

1. Press Ctrl+Alt+F3 and log in with your user name and password.
2. Turn InkDock's extension off:
   ```
   gnome-extensions disable inkdock@inkdock.org
   ```
3. If that gives an error, move the extension away and restart:
   ```
   mv ~/.local/share/gnome-shell/extensions/inkdock@inkdock.org ~/inkdock-extension-off
   systemctl reboot
   ```
4. If it still does not start, turn InkDock's service off too:
   ```
   ~/.local/bin/inkdock off
   ```
5. Still broken? Turn off all GNOME extensions, not only InkDock:
   ```
   gsettings set org.gnome.shell disable-user-extensions true
   ```
   Undo it later with `gsettings set org.gnome.shell disable-user-extensions false`.

To put InkDock back after step 3, run `./install.sh` again and log out and in.

## What camera off does

Camera off disconnects the video part of every connected USB camera, also during a call. An app cannot see the camera at all until you turn it on. The button says "Off" only when InkDock has checked that your apps can use no camera. A camera's microphone is not part of this. Use the Mic button for that.

This covers every USB video device, so also HDMI capture sticks and microscopes. Camera on switches all of them on, also one that an administrator had switched off in the same way.

**InkDock is a convenient switch, not protection against harmful software.** Know these limits:

- **After you log in.** If you restart with the camera off, your cameras work again until InkDock has started and turned them off. That was about 3 seconds after login on the test computer. An app that starts at login could record in that time. The cameras also work before login. If it matters, unplug or cover the camera before a restart.
- **A camera you plug in while the camera is off.** With the rule that `install.sh` offers, it is switched off before your apps are allowed to open it. Without the rule it can be used for about a quarter of a second. Programs that run as root could open it for a few milliseconds even with the rule.
- **If InkDock crashes.** Cameras that were off stay off. One plugged in before InkDock has restarted, normally about 2 seconds later, works until then.
- **Other programs you run.** Any program running as you can turn the camera on, just as you can, without a password. It can also remove the small file that the rule looks for. A camera plugged in after that is turned off a moment later, as without the rule.
- **Cameras that are not USB cameras,** such as virtual cameras. InkDock cannot turn those off. It says "Can't turn off" and names them.
- **Photo cameras in picture transfer mode (PTP).** Linux does not treat those as video devices, so InkDock does not see them.
- **While InkDock is turned off or uninstalled,** new cameras work normally.

### What Mic off does

Mic off mutes every microphone in the sound server, also ones you plug in later. It is a switch, not a lock: a program running as you can unmute it or go around it.

### If more than one person uses the computer

The camera and lower screen are switched for the whole computer. If you turn them off and log out, they stay off for the next person until a restart. For the camera this is on purpose: off is the private choice. That person can turn them on without a password:

```
pkexec /usr/local/libexec/inkdock/helper camera-on
pkexec /usr/local/libexec/inkdock/helper screen-on
```

With the rule for new cameras, a camera that anyone plugs in stays off while a logged-in person has the camera off.

### Camera and call apps

If the camera is off before you open Teams in the browser, Teams finds no camera and greys out its button. Turn the camera on and reload the page. If the camera was on when the meeting started, turning it off and on during the meeting works.

## PDFs and sketches: good to know

- **PDFs are opened without a sandbox.** They are read by the Poppler and qpdf libraries, with the same rights as your other programs. Keep your system updated, and do not open PDFs from people you do not trust in InkDock.
- **One bad PDF can freeze or close every InkDock window.** Save an open sketch or signature first.
- **A saved copy keeps everything the original had,** such as author names, attachments and hidden content.
- **A sent sketch stays on the clipboard** until you copy something else, also after you close InkDock. Clipboard history tools may keep it longer.

## Turn InkDock off

Use the icon's menu, or `~/.local/bin/inkdock off` and `on`. Off stays off after a restart. A dark lower screen is turned on first.

If the camera is off you are asked what to do in the menu. Left off, it comes back when you restart the computer, because InkDock is no longer there to turn it off again. The command `inkdock off` does not ask.

## Get a hidden icon back

Right-click InkDock in the app grid and choose InkDock Settings. Or run:

```
gnome-extensions prefs inkdock@inkdock.org
```

## Update

```
git pull
scripts/build.sh
./install.sh
```

If the helper, the policy or the camera rule changed, `install.sh` prints the sudo commands again. Read what changed before you run them. Then log out and back in if it says so.

## Uninstall

```
./uninstall.sh
```

It turns the cameras and the lower screen on, puts your old shortcuts back, puts your old pen settings back and removes its files. Pen settings that you changed or reset after installing stay as they are. Muted microphones stay muted. A few small files stay, see [What stays](#what-stays).

It never uses sudo. It prints the commands for the files that belong to root:

```
sudo rm -f /usr/share/polkit-1/actions/org.inkdock.policy /usr/local/libexec/inkdock/helper
sudo rmdir /usr/local/libexec/inkdock
```

These delete the helper, its polkit rule and the empty folder. Root is needed because root owns them. If you skip them, programs running as you can still switch the screen and cameras with the helper. To undo, run `./install.sh` again and follow what it prints.

```
sudo rm /etc/udev/rules.d/60-inkdock-camera.rules && sudo udevadm control --reload
```

This deletes the camera rule. If you skip it, the rule stays and does nothing without InkDock.

### What stays

`uninstall.sh` leaves two folders and names them at the end:

- `~/.local/state/inkdock`: your settings from before InkDock (pens and the list of GNOME extensions), the monitor layouts **with the serial numbers of your monitors**, the names of your audio devices, and whether the camera and microphone were off.
- `~/.config/inkdock`: the size and place of the signing box and the sketch pad.

GNOME also remembers for InkDock which folder you last used in the file window. No signature or sketch is in any of these.

**If `uninstall.sh` said that something could not be put back, keep these folders.** They then hold the only copy of your old shortcuts or pen settings.

Otherwise, to remove all of it after uninstalling, run these as yourself, without sudo:

```
rm -rf ~/.local/state/inkdock ~/.config/inkdock
dconf reset -f /org/gnome/portal/filechooser/org.inkdock.Sign/
```

The first deletes only these two folders. The second deletes only GNOME's own entry for InkDock. **There is no undo.** Your old pen settings are then no longer saved anywhere, so check first that both pens work as you want. If you skip this, the files stay and do nothing, unless you install InkDock again. Then it uses them. If you use other folders than the usual ones (`XDG_STATE_HOME` or `XDG_CONFIG_HOME`), take the names that `uninstall.sh` prints.

## Roadmap

Plans, not promises. The order can change, and feedback from testers comes first. If you miss something, open an issue.

**Next**

- Fixes from beta reports
- A guided screen test, so the lower screen can be switched with Secure Boot on and on more laptops
- Toolbar themes, and custom colors in the sketch pad
- Drawing on top of slides or a shared screen, if the pen feels fast enough
- Buttons to move a window to the main screen, and to clear the lower one

**Later**

- Drag windows between the screens, or stretch one across both
- App groups and a touchpad mode
- Switches to turn off the laptop's own keyboard and touchpad while you draw

**Maybe**

- Shortcut keys, handwriting to text

**Not planned right now**

- KDE Plasma or COSMIC. InkDock is built on GNOME.

## Report a problem

Use the issue forms. They ask for your model, system and logs, with commands that leave out serial numbers. Never attach a signed document or a picture of your signature. For security problems, see [SECURITY.md](SECURITY.md), not a public issue.

## Develop

See [CONTRIBUTING.md](CONTRIBUTING.md). Design: [docs/design.md](docs/design.md).

## License

Copyright (C) 2026 MechEng70

InkDock is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It comes with no warranty. The full text is in [LICENSE](LICENSE).

This includes the icons in `data/icons`, which were made for this project. Libraries InkDock uses: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

ASUS, Zenbook and ScreenPad are trademarks of ASUSTeK Computer Inc. GNOME and GTK are trademarks of the GNOME Foundation. Fedora is a trademark of Red Hat, Inc. They are used here only to say what InkDock runs on. InkDock is not made, supported or endorsed by any of them. It was built with Claude Code.
