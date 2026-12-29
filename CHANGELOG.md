# Changelog

The middle number goes up for new features, the last one for fixes. A beta is a
version that still needs testing. 1.0.0 will be the first version that is not a
beta.

## 0.2.0-beta.1

New:

- Sketch pad. Draw with the pen on the lower or the main screen, and paste the
  drawing into another program at the size you drew it. Resize it, pan, undo,
  and erase whole lines.
- Number pad. Types into the program you are using, without taking the keyboard
  from it. Move it anywhere on either screen, or put 7 8 9 on top in Settings.
- Toolbar: Sign, Sketch and Number pad are together. Screen looks like Camera
  and Mic and stays at the bottom, apart from the others.
- Auto-hide toolbar, off until you turn it on in Settings. A tab, a swipe from
  the edge or the mouse at the edge brings it back.
- Choose which buttons the toolbar shows.
- The menu in the top bar has switches for the camera, the microphone and the
  lower screen, and the brightness.
- Reset pen settings, in Settings: sets each pen to its own screen, after asking.
- `./install.sh --untested-hardware` installs on another laptop, to try the rest.
  InkDock never switches the lower screen there.
- Version numbers: in the menu, in Settings under About, and with
  `inkdock --version`.

Changed:

- InkDock switches the lower screen only on the UX8402VV, and only when the
  laptop's firmware confirms that the screen does what Linux says. Otherwise it
  leaves the screen alone, hides the Screen button and says why in the menu.
- `install.sh` makes every check before the first change. It stops on another
  laptop, on other desktops than GNOME, on another GNOME than 51 and on Linux
  older than 7.3.4.
- A pen setting you chose yourself is left alone. `install.sh` asks before it
  changes a pen that works on the other screen.
- The signing box can move to the other screen with one button.

Fixed:

- Uninstall always gets to its end, also when one step fails, and turns the
  cameras and the lower screen on first.
- A saved copy can no longer be read by more people than the original, when the
  original has an access list or belongs to another group.
- `install.sh` and `uninstall.sh` no longer write or delete through a link in
  place of the toolbar's folder.
- `uninstall.sh` names both folders that stay, not only the backups. The README
  says how to remove them.
- If a PDF turns out to be damaged while saving, the app says so.
- The programs no longer contain the path of the folder they were built in.
- `inkdock on` and `inkdock restart` no longer show a message from systemd that
  looks like an error when nothing is wrong.

## 0.1.1

- A camera you plug in while the camera is off stays off.
- Tests can no longer use up the memory of the computer.

## 0.1.0

The first version:

- A toolbar on the lower screen, and an icon with a menu in the top bar.
- Add your signature to a PDF with the pen.
- Turn the camera, the microphone and the lower screen on and off. Set the
  brightness of the lower screen.
- The layout of your monitors stays the same when the lower screen goes off and
  on, and both pens stay on their own screen.
