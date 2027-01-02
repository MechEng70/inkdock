# Install and update

Back to the [README](../README.md).

## What you need

- Fedora 45 with GNOME 51 and Wayland. `install.sh` checks first, before it changes anything. It stops on another GNOME version, and gives a note on another Linux or Fedora version.
- The ASUS Zenbook Pro 14 Duo OLED UX8402VV, or one without an ASUS lower screen. There `install.sh` only gives a note, because there is nothing dangerous to switch. It stops on an ASUS with a lower screen that InkDock does not know, and wherever it can't tell. Testers can go on there with `./install.sh --untested-hardware`. InkDock then never switches the lower screen or changes its brightness, but the other features can be tried.
- GNOME 51 as the desktop you are logged in to. Having it installed next to KDE Plasma or COSMIC is not enough.
- Not an image-based Fedora such as Silverblue. `install.sh` refuses those for now.
- **Linux 7.3.4 or newer.** Check with `uname -r`. Some older versions, including 7.2.11 on the disc of Fedora 45, switch this lower screen the wrong way round. If yours is older, update Fedora and restart before you install. InkDock also checks for itself how your computer switches the screen. If it can't be sure, it leaves the screen alone, hides the Screen button and says why.
- A build from source. There is no package yet.
- The pen, for signing and sketching by pen. A mouse can draw too, at one width.

## What InkDock changes on your computer

As your user (no password):

- Adds programs to `~/.local/bin`, a GNOME Shell extension, a user service, and an app grid entry.
- Takes over the shortcuts Super+F8, Super+F4 and Super+F5, but not on a laptop without a lower screen. What they did before is saved, and put back by uninstall.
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

The build downloads Rust libraries from the internet. A clean build held 2.1 GB of memory at most, or 2.8 GB with files that Linux keeps in memory, and took about a minute on the test laptop. With less than 10 GB free, `scripts/build.sh` compiles only 4 parts at the same time. `install.sh` installs for your user only and never uses sudo. Keep the folder: you need it to uninstall.

### 3. Run the root commands that install.sh prints

Without them InkDock cannot switch the lower screen or the camera. The Screen button is missing, Camera says "Not available", and the menu gives the reasons. Everything else works: signing, sketching, the Mic button, and the brightness of the lower screen, with the slider and with the keys.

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

## Update

```
git pull
scripts/build.sh
./install.sh
```

If the helper, the policy or the camera rule changed, `install.sh` prints the sudo commands again. Read what changed before you run them. Then log out and back in if it says so.
