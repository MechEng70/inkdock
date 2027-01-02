# Uninstall

Back to the [README](../README.md).

```
./uninstall.sh
```

It turns the cameras and the lower screen on, puts your old shortcuts back, puts your old pen settings back and removes its files. Pen settings that you changed or reset after installing stay as they are. Muted microphones stay muted. Everything you set in InkDock Settings, such as your own theme and the sizes, goes back to its default. A few small files stay, see [What stays](#what-stays).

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

## What stays

`uninstall.sh` leaves two folders and names them at the end:

- `~/.local/state/inkdock`: your settings from before InkDock (pens and the list of GNOME extensions), the monitor layouts **with the serial numbers of your monitors**, the names of your audio devices, and whether the camera and microphone were off.
- `~/.config/inkdock`: the size and place of the signing box and the sketch pad, and your own colors for the PDF window, the sketch pad and Markup.

GNOME also remembers for InkDock which folder you last used in the file window. No signature or sketch is in any of these.

**If `uninstall.sh` said that something could not be put back, keep these folders.** They then hold the only copy of your old shortcuts or pen settings.

Otherwise, to remove all of it after uninstalling, run these as yourself, without sudo:

```
rm -rf ~/.local/state/inkdock ~/.config/inkdock
dconf reset -f /org/gnome/portal/filechooser/org.inkdock.Sign/
```

The first deletes only these two folders. The second deletes only GNOME's own entry for InkDock. **There is no undo.** Your old pen settings are then no longer saved anywhere, so check first that both pens work as you want. If you skip this, the files stay and do nothing, unless you install InkDock again. Then it uses them. If you use other folders than the usual ones (`XDG_STATE_HOME` or `XDG_CONFIG_HOME`), take the names that `uninstall.sh` prints.
