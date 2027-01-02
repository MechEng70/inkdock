# Get it back

Back to the [README](../README.md).

What to do about a dark lower screen, a camera that stays off, a pen on the wrong screen, or a desktop that will not start. Keep this page on your phone.

Try these in order. You do not need the ones further down if an earlier one works.

## The lower screen is dark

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
7. **Last resort**, if the helper is gone too. This is meant for the UX8402VV. Nobody has tried it on another laptop, so restart first there. These two commands write to the screen's power switch directly:
   ```
   echo 0 | sudo tee /sys/class/backlight/asus_screenpad/bl_power
   echo 128 | sudo tee /sys/class/backlight/asus_screenpad/brightness
   ```
   - The first sets the panel's power to 0, which means on (4 means off).
   - The second sets a middle brightness. It is needed: the driver only applies the power value again when the brightness is written.
   - Root is needed because the system owns these files. Nothing is saved: the change lasts until something else switches the screen.
   - To undo: write `4` in place of `0` to turn the screen off again.
   - If `/sys/class/backlight/asus_screenpad` does not exist, stop. Your system does not have the switch InkDock uses.

The screen does not light because of brightness alone? On the UX8402VV, press Super+F5 a few times.

## Why is there no Screen button?

In this beta, InkDock switches the lower screen only on the laptop it was tested on, and only when it is sure which way the switch works. Before each switch it asks the laptop's firmware whether the screen is really on, and compares that with what Linux says. If it isn't sure, it leaves the screen alone and hides the button. Otherwise it could turn the screen dark and not get it back. Everything else keeps working.

The reason is in the menu of the top bar icon, and in `~/.local/bin/inkdock status`. The usual ones:

- **Linux is older than 7.3.4.** Update Fedora and restart.
- **Secure Boot is on.** Linux is then expected not to let any program ask the firmware this question. With the same kernel lock on the test laptop, but without Secure Boot, it did not. Do not turn Secure Boot off just for this. A later beta may solve it with a test that you run yourself.
- **The laptop is not a UX8402VV.** Nobody has tested the switch there. For the same reason there is no Brightness slider.
- **The firmware and Linux do not agree.** Please open an issue.

If the screen is already dark when this happens, use the last resort above.

## A pen draws on the wrong screen

Open InkDock Settings and click **Reset pen settings**. It asks first, then sets each pen to its own screen. Or run:

```
~/.local/bin/inkdock pens reset
```

InkDock never changes this by itself, because it could be your own choice.

## A camera stays off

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

## The desktop has trouble or will not start after login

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

## Get a hidden icon back

Right-click InkDock in the app grid and choose InkDock Settings. Or run:

```
gnome-extensions prefs inkdock@inkdock.org
```
