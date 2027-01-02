# What camera off and mic off do

Back to the [README](../README.md).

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

## What Mic off does

Mic off mutes every microphone in the sound server, also ones you plug in later. It is a switch, not a lock: a program running as you can unmute it or go around it.

The microphone key, often Fn+F9, can do the same as the button. Turn it on in Settings, Keys. See [What InkDock does](features.md) for the lock screen and the light on the key.

## If more than one person uses the computer

The camera and lower screen are switched for the whole computer. If you turn them off and log out, they stay off for the next person until a restart. For the camera this is on purpose: off is the private choice. That person can turn them on without a password:

```
pkexec /usr/local/libexec/inkdock/helper camera-on
pkexec /usr/local/libexec/inkdock/helper screen-on
```

With the rule for new cameras, a camera that anyone plugs in stays off while a logged-in person has the camera off.

## Camera and call apps

If the camera is off before you open Teams in the browser, Teams finds no camera and greys out its button. Turn the camera on and reload the page. If the camera was on when the meeting started, turning it off and on during the meeting works.
