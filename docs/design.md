# Design: lower screen toolbar, PDF signing, sketch pad and number pad

Phase 1 is sections 1 to 13, phase 2 sections 14 to 17. The decisions are at the end of each. Numbers such as T14 and H6 are the project's own tasks and hand tests.
Project name: InkDock. License: GPL-3.0-or-later.

## 1. Purpose

Give the lower screen of an ASUS UX8402VV useful, touch-sized controls on GNOME, and make signing a PDF by hand quick: click a spot on the main screen, sign with the pen on the lower screen, save a copy.

Goals:
- Signing works on its own, with or without the toolbar.
- Toggles show the real state of the hardware, whoever changed it.
- The original PDF is never touched. Signatures exist only in memory and in the PDF the user saves.
- The pen keeps working on both screens. InkDock never changes a pen setting that could be the user's choice without asking.

Not in phase 1: certificate-based digital signatures, saved signatures, other laptop models, other desktops.

## 2. What the machine check found (2026-12-27)

"Read" means read from the running system. "Source" means read from the kernel v7.3 source, not tried on the hardware.

| Item | Finding | How known |
|---|---|---|
| OS | Fedora 45, kernel 7.3.11, GNOME Shell and Mutter 51.2, Wayland, SELinux disabled | Read |
| Monitors | SDC 0x4190 on eDP-1, BOE 0x0a8d on DP-1, plus two external monitors | Read |
| Lower screen size | 1920x576 logical at 1.5 scale, 310x90 mm, directly below the main screen | Read |
| GTK monitor identity | GTK 4.24 reports manufacturer BOE and model 0x0a8d, so ID matching works in the app | Read |
| Pen settings | Both match the brief | Read |
| Pens in GTK | Both appear as pens with IDs 04f3:2f29 and 04f3:2f2a. All touchscreens merge into one device with no ID | Read |
| Built-in camera | USB 3277:0015, port 3-8, marked fixed. Colour and infrared are two functions of this one device. It has no microphone | Read |
| External camera | An external USB webcam, on a hub. Interfaces 0 to 2 are video, 3 and 4 are its microphone | Read |
| Per-interface switch | Every USB interface has its own authorized flag. Clearing it detaches the driver even while in use. Turning it back on also needs a driver probe | Source and kernel docs |
| Audio inputs | Stereo Microphone, Digital Microphone (default) and virtual inputs | Read |
| Backlight | asus_screenpad, 0 to 255, now 203, bl_power 0. Files are writable by root only | Read |
| Brightness without root | systemd-logind offers SetBrightness for the active session | Read |
| GNOME brightness | Mutter controls only eDP-1, so it will not fight us over the lower screen | Read |
| Sleep | s2idle is the default | Read |
| Rust | rustc, cargo, clippy and rustfmt 1.100.1 from Fedora packages. cargo-audit 0.23.0 in ~/.cargo/bin. rustup is not used | Read |
| Libraries | GTK 4.24.2, libadwaita 1.10.0, Poppler 26.08.0, qpdf 12.4.2, mutter-devkit 51.2. See [dev-tools.md](dev-tools.md) | Read |

### Corrections to the brief

1. **bl_power follows the normal convention.** 0 means on, 4 means off, and other values are refused. Known from the 7.3.11 source, and from the machine code of the installed module. An earlier note here said it was reversed. That came from an older version of the driver. Every brightness write also applies the power value again. `bl_power` shows only what was asked for, so the test reads the real state from the firmware through debugfs. **Confirmed on this hardware on 2026-12-27 with `scripts/screen-power-test.sh` (T14):** writing 4 turned the panel off, writing 0 turned it on with the old brightness, and a brightness write while off did not wake it. While off, the panel also disconnects as a monitor (DP-1), so GNOME moves its windows away. What sleep does is hand test H6.
2. **Older ScreenPad tools do not work here.** They write to /sys/class/leds/asus::screenpad, which does not exist on this kernel. InkDock copies no code from them.
3. **The lower screen name is an ASUS product name**, which the brief says not to use. The project is called InkDock, and the name "ScreenPad" only describes the hardware.

## 3. Constraints that shape the design

- **A Wayland app cannot choose which monitor a normal window opens on.** It can only go fullscreen on a chosen one. The signing box therefore needs the extension to be placed exactly. "PDF opens on the main screen" is not: the extension moves the window there. Without the extension, GNOME decides.
- GNOME disables extensions on the lock screen, so the toolbar and its shortcut do not work while locked.
- Cutting panel power does not switch off its touch layer. The extension covers the dark screen with an invisible shield that swallows touches.
- Mutter keeps the screen in the layout when only the panel power changes. Windows stay put and the pen mapping is not disturbed. That is why we do not disable the monitor instead.

## 4. Approaches considered

### PDF drawing and writing

| Option | For | Against |
|---|---|---|
| **A. Poppler to draw, qpdf to write (chosen)** | Both packaged by Fedora and security-patched there. Poppler is the engine Papers uses. qpdf preserves structure and handles encryption | Two libraries. Poppler is GPL, so the app must be GPL-compatible. qpdf rewrites the file, which breaks existing digital signatures |
| B. Poppler to draw, lopdf to write | Pure Rust writer. Can append changes, leaving signed bytes intact | Less proven on damaged and encrypted files |
| C. MuPDF for both | One engine | AGPL, and the Rust crate bundles its own copy |
| D. PDFium for both | Permissive license | Not found in the enabled Fedora repositories, so we would ship and patch a binary |

T02 confirmed option A on 2026-12-27. The qpdf 0.4 bindings added a vector object to a plain and an AES-256 encrypted file, kept the encryption, gave a distinct error for a missing or wrong password, reported a repaired file through its warnings, and rejected a non-PDF. qpdf --check found no errors in the results.

### Camera off

| Option | Verdict |
|---|---|
| **Clear the authorized flag on each USB video interface (chosen)** | Works on every USB camera, even mid-call. Leaves a camera's microphone working. Resets at reboot or replug |
| Clear the flag on the whole USB device | Would also remove the camera's microphone |
| Unload uvcvideo | Fails while a camera is in use |
| Change /dev/video permissions | Does not stop an app that already has the camera open |

### Privileged helper

| Option | Verdict |
|---|---|
| **One-shot program run through pkexec (chosen)** | Nothing runs as root between taps. Each action has its own polkit entry |
| Root system service | Always running and larger to review |
| udev rule making files writable | Any program could then switch the camera on |

## 5. Structure

```
 GNOME Shell extension (JS)          Signing app (Rust, GTK4)
 toolbar, shortcut, notices          works on its own
 touch shield, window move                  ^
          |                                 | D-Bus activation
          | session D-Bus                   |
          v                                 |
 User service (Rust) -----------------------+
   | camera state: udev        | mic: PipeWire's PulseAudio interface
   | brightness: logind        | pen settings: GSettings
   v
 Root helper (Rust, via pkexec): camera on/off, panel power on/off
```

Cargo workspace:

| Crate | Contents | Notes |
|---|---|---|
| ink-core | Strokes, pressure to outline, placement, page coordinates | Pure Rust, no I/O or GTK |
| pdf-ink | Inspect a PDF, insert ink, save safely | qpdf |
| sign-app | Windows, pen input, page view | gtk4, libadwaita, poppler |
| service | D-Bus API, device state and the `inkdock` command | gio, libpulse. kernel device messages through rustix |
| helper | Five fixed actions | Standard library only |

The extension lives in extension/.

## 6. Signing app

### Flow
1. Open a PDF from the picker, Open With, or the command line. The button PDF of the toolbar shows the window used last as it is, or asks for a file if none is open. It sends the app action `add-signature`, a name from before, so that an older extension works too.
2. No tool is chosen, and the pen does nothing until one is. See "The bar" below.
3. Signature: a hint says "Click or drag where the signature goes". A click is an anchor for a default box 50 mm wide. A drag sets the box.
4. The signing box opens as a small window on the monitor with ID BOE 0x0a8d. If that screen is off or missing, it opens on the main screen. See "The signing box" below.
5. Accept places the ink. Clear empties the box. Cancel or Escape changes nothing. Accept is disabled while the box is empty.
6. The placed signature can be moved, resized in proportion or deleted until the window is closed.
7. Save a copy writes a new file. Saving again writes one more. Once the window is closed, the marks in the copy are part of its pages and can't be changed any more. The window says so after saving.

Closing with unsaved marks asks first. Logging out waits as well: GNOME shows the reason.

### The bar (T70)
- Below the pages, pictures only: Signature, Pen and Highlighter each with an arrow for color and width, Erase, Clear page, Undo, Redo, Save a copy. Open and the zoom are at the top. Each has its name when the mouse or the pen is over it, while a finger holds it, and for screen readers. Holding a button does nothing else.
- All of it fits a window of half the lower screen.
- A tap works also when it slides a little. Each button takes the press for itself, or the top bar would take it to move the window.
- Pen: six colors, those of Markup, and the custom colors. Three widths in millimetres on paper, following pressure. Highlighter: six light colors and the custom ones, two widths for small and large text, the same at every pressure. Each window remembers what its tools used last, until it is closed. The pen starts with the color and width from Settings, if the extension has them.
- The drop-down is a part of the window, not a window of its own. A press on the pages beside it closes it and does nothing else, so the pen leaves no mark there. The other buttons close it and do what they always do, except for the zoom. Choosing a color or a width turns the tool on, and the drop-down stays open for the other one.
- Erase takes whole lines and whole signatures. Clear page takes all marks of the page in view. Neither touches what the file had. Undo and Redo cover lines, signatures, moving, Erase and Clear page.
- Marks are kept as lines with a color and a width, not as pictures, until they are saved.

### Placement
- Ink is cropped to its own bounds, then scaled evenly.
- Click: ink is centred on the point, at most 50 mm wide and 20 mm high, then nudged to stay on the page.
- Drag: the largest even scale that fits, centred in the box. Drags under 3 mm count as clicks.
- Sizes are physical, so they do not depend on zoom.

### Pen input
- GTK's stylus gesture supplies position, pressure and nearness.
- Each stroke becomes one filled vector outline whose width follows pressure. Range 0.4 to 1.6 mm at signing size, lightly smoothed.
- Only a pen draws. Touch never draws, so a palm cannot leave marks. The buttons of the signing box ignore touch while the pen is near the screen and for 500 ms after, so a palm cannot press Accept or Cancel. The buttons of the PDF window ignore a touch only if the pen wrote while it lasted, because a finger often taps there right after the pen.
- A mouse can draw in the fallback window at a constant width.
- Pen and highlighter use the same strokes directly on the page view. Touch scrolls the page only when the pen is not near. To draw on the lower screen, move the window there.

### Writing into the PDF
- Ink is a Form XObject with filled paths. No page is ever turned into an image.
- Existing page content is wrapped in q/Q first, so a leftover transform cannot move the ink.
- Coordinates account for CropBox (falling back to MediaBox), Rotate including inherited values, and UserUnit.
- Normally the ink goes into the page content. PDF viewers paint form fields above page content, so ink over a field could be hidden. In that case the same XObject is attached as a locked, printable stamp annotation placed last. The same is done when the page's own content is unbalanced, was cut off, or has a fault at which some programs stop reading.
- Each mark has its color. The highlighter is at the bottom, then the pen, then the signature. All highlighter lines of one color on a page are filled at once, so they get no darker where they cross.
- The highlighter is only see-through: it covers 40 percent of what is below. Every PDF program draws that alike. Black text gets a little lighter below it. There is no blend mode: with Multiply black text would stay black, but not every program draws it the same way. `HIGHLIGHTER_STRENGTH` and `HIGHLIGHTER_MULTIPLIES` in `pdf-ink` are the only places for this. Files before PDF 1.4 get that version.
- Before a new file is saved, it is opened again in memory. Every page must have its old shape, and all of the ink must be there, in the right place, and a highlighter must still be see-through. Otherwise there is an error and no file. The same check is used for signatures and for redlines.
- Firefox and Chrome draw fillable fields above everything else, whatever the order in the file, so ink on a field would be hidden. When ink touches a field, only that field is flattened in the copy: what it shows becomes page content, the field is removed, and the ink goes on top. All other fields stay fillable.
  - Before saving, the app names each field that will stop being fillable. Cancel is the default.
  - A field is one unit. A choice shown in several places, such as a set of radio buttons, is flattened in all of them, and the question says how many.
  - A field that holds a digital signature is never flattened.
  - For an empty digital signature field the user chooses to keep or remove it. If kept, the ink is attached as a stamp, which Poppler, Firefox and Chrome show above it.
  - Not flattened, with the reason shown: forms with XFA data, forms with calculations or scripts that may use other fields, a field whose stored look does not match its value or is redrawn by viewers, list boxes, filled password fields, hidden or layered fields, damaged or unusual form structure, and page content that does not clean up after itself. The user can cancel, or save with the field as it is.
  - The text of a flattened field is no longer marked as a form field for screen readers.
- Fields the ink does not touch are never changed.

### Saving
- report.pdf becomes report-signed.pdf with a signature, and report-redline.pdf with only lines. (The last one is renamed after saving. In a folder that can't do that without a risk to other files, it keeps -signed.) If that exists: report-signed-2.pdf or report-redline-2.pdf, and so on.
- Write to an unnamed temporary file in the target folder, sync, reopen to verify, then link into place. Linking fails if the name exists, so nothing can be overwritten, even in a race. On filesystems without unnamed files (some cloud mounts), create the final name with exclusive-create instead and remove only our own partial file on failure.
- The original is opened read-only. If it changed on disk since it was opened, stop and tell the user.
- If the folder is read-only, show a save dialog that still refuses to overwrite.

### Special files

| Case | Behaviour |
|---|---|
| Needs a password | Ask for it, keep it in memory only, save the copy with the same protection |
| Editing restricted by the owner | Say so and ask before saving |
| Has a digital signature | Warn before saving: "This file has a digital signature. The saved copy will no longer verify. The original is not changed." Default button is Cancel |
| XFA form | Say that it may not display fully |
| Damaged | Say it cannot be opened. If qpdf had to repair it, warn before saving |

### Privacy
- No signature is written anywhere except the PDF the user saves. No recent-signature list, no autosave.
- Logs hold event names and error types only: no strokes, file names, passwords or document text.
- Stroke buffers are cleared on Accept, Clear and Cancel. This is best effort, since GTK and the graphics driver keep their own copies. Core dumps are disabled for the app.

### The signing box

- Opens at 150 by 55 mm, centered. Never smaller than 105 by 40 mm.
- A 7 mm frame resizes it, the Move bar moves it. These are separate from the writing area, so they cannot leave ink. A touch on them is ignored while the pen is in use.
- Size and place are kept in millimetres, per screen, in `~/.config/inkdock/signing-box.ini`. Nothing about the signature is stored.
- Resizing never changes the ink. If ink would be cut off, it is shifted on screen, and the box cannot get smaller than the ink.
- The signature is trimmed to its ink before it is placed. The box size has no effect on the page.
- Without the extension the box still opens on the right screen, by going fullscreen there for a moment. It can be moved and resized, but other windows can cover it and only its size is remembered.
- The ScreenPad counts as off at brightness 0, or at any `bl_power` other than 0. The second part is an assumption until the power test.

Tried first and dropped: a transparent fullscreen window with the box drawn inside. In GNOME 51 a fullscreen window gets a black background, so everything around the box disappears. The same window without fullscreen does show its surroundings, but one click beside the box puts another window on top of it, and an app cannot prevent that.

## 7. User service

A systemd user service, started with the graphical session and restarted if it fails. One D-Bus interface on the session bus:

| Member | Kind | Notes |
|---|---|---|
| Camera | property | on, off, blocked, absent or unavailable |
| CameraProblems | property | Names of cameras that could not be turned off |
| Microphone | property | on, off or absent |
| ScreenBrightness | property | 0 to 100 |
| ScreenPower | property | on, off, absent or unknown. Whether it can be switched is a separate question |
| ScreenReason | property | Why the lower screen can't be switched, as a sentence. Empty if it can |
| SetCamera, SetMicrophone, SetBrightness, SetScreenPower | methods | Reply only after reading the result back |
| TurnedOff | property | Which of camera and microphone InkDock itself turned off |

Changes arrive as standard PropertiesChanged signals. If the helper is missing, camera and power report "unavailable" and the rest still works.

**Microphone.** Off mutes every input, hardware and virtual, but not output monitors. It records which were already muted and leaves those muted when turned back on, except the one in use (the default source of the sound server): that is always turned on, also if GNOME had muted it (T57). Otherwise "on" could mean that only an input nobody uses is live. An input that appears while off is muted at once. The button shows off only when every input is muted, so one live input means on.

**Camera.** Covers every connected camera, built-in and external. The states are:

| State | Meaning |
|---|---|
| on | At least one camera can be used, and the user has not asked for off |
| off | Every camera was checked after switching, and none can be used |
| blocked | The user asked for off, but at least one camera is still usable. The button says "Can't turn off", and a notice names it |
| switching | Being switched now. The button says "Wait" |
| failed | Allowed again, but no picture device came back. The button says "Not working" |
| absent | No camera is connected |

- "Off" is shown only when every USB video interface reads back as unauthorized **and** no video capture device is left in the system. The second check catches cameras that are not standard USB video devices, such as virtual cameras.
- A camera plugged in while off is turned off as soon as the kernel reports it. Without the udev rule below it can be used for about 0.22 seconds, mostly the time pkexec needs. During that time the button does not say "off". If that is refused, for example while another user has the screen, it is tried again every 10 seconds.
- Anything not on gets turned on by the next tap, also from "Can't turn off".
- **Call apps in a browser.** In browser call apps such as Teams: if the camera is off before the page opens, the app sees no camera and greys out its button. If it was on first, off and on during the meeting works. This is accepted, because off really disconnects the camera, and that must not be weakened. The notice after turning it on says: "Camera on. If your call app doesn't see it, reload the app." It stays for about 4.5 seconds instead of GNOME's 1.5.
- The kernel's device messages are only a reason to look. Their content is never used.
- Without the camera part of the polkit policy the state is unavailable, so an old installation never brings up a password window.
- The same check runs after waking from sleep.
- If the user turned cameras off, the service does so again after login. Until then they are available: between boot and login, and about 3 seconds after login. Not closed, see [SECURITY.md](../SECURITY.md).
- "Usable" means that the user's programs can open it. Between the kernel's message and udev giving the user access, a new camera belongs to root. In that time the state stays "off", which stops the icon from flashing. InkDock checks this by asking for access to the `/dev/video` file. As soon as one can be opened, the state is no longer "off". A new camera that nobody can open is left out for 1 second at most.
- A camera's microphone is a separate interface. It stays connected and belongs to the Microphone button.

**New cameras: the udev rule and its marker.** `data/60-inkdock-camera.rules` clears the authorized flag of a new USB video interface while the marker `/run/user/<id>/inkdock/camera-off` exists. udev finishes the rule for the interface before it handles the `/dev/video` device below it, which is when the user gets access (read in the source of systemd 262). So the camera is gone before the user's programs may open it. Programs running as root can still open it for a few milliseconds, because the driver starts first.

- Order for off: marker, then switching. For on: marker away, wait until udev has finished what it began, then allow the cameras. So a camera plugged in at that moment is not left blocked.
- The folder is the unit's RuntimeDirectory. systemd removes it when the service stops or crashes, checked with systemd 262. The service never makes the folder, so a marker cannot outlive it.
- The rule is optional. InkDock itself still turns every new camera off, as before.

The marker is in the user's own folder, so any program running as that user can add or remove it:

| | What happens |
|---|---|
| It adds the marker | A USB camera plugged in from then on stays off until "camera on", a replug without the marker, or a restart. Cameras already connected are not affected. The button then says "Not working" if no other camera works |
| It removes the marker | A camera plugged in while off can be used for about 0.22 seconds, as without the rule. InkDock then turns it off |
| It writes something into it, or makes it a link or folder | Nothing more. The rule only asks whether the name exists. It never reads or runs it |

It never gives root rights, never turns a camera on, and never touches another kind of device. The same program could already turn the cameras on and off through the helper, see section 8. With several users logged in, the marker of any of them blocks new cameras for all.

**Brightness.** Set through logind, no root. The slider stops at a visible minimum, so it can never make the screen black. The service never writes brightness while the panel is off.

**Only on the UX8402VV (T54).** `may_dim` in `screen.rs` asks for the model first, with the same function as the helper (`facts::is_tested_model`). `set_brightness` is the only place in the service and the command that writes it, so this covers the slider, the menu, Super+F4, Super+F5, and any other program that asks over D-Bus. Nothing writes it at login or when the service starts. The helper writes the present value again when it switches the screen, after its own check of the model. Reading is allowed everywhere.

The extension shows no slider on another computer with a ScreenPad or with the panel of the UX8402VV (`mayDim` in `screens.js`), and the menu says why. That also takes away the brightness of the main screen there. The reason is in mutter: for a built-in screen without a backlight of its own it takes the first one of the type raw (`meta_udev_backlight_find`), and that can be `asus_screenpad`. GNOME's slider and keys do the same without InkDock, which it can't prevent. A change of the monitors makes GNOME set its saved brightness again, whoever made it.

The extension's variable `INKDOCK_TEST_COMPUTER` could go around `mayDim`, if someone sets it for their whole GNOME session. The service does not know it. A second built-in screen that Linux shows neither as a ScreenPad nor as the known panel is not noticed here, the same as in the installer (section 11).

**Screen power.** At login the service makes sure the panel is on, so a reboot always recovers it. This happens once per login, not when the service restarts. Logins are told apart by their logind session, because files in the runtime folder can outlive a quick logout and login. Super+F8 is an ordinary GNOME shortcut that runs `inkdock screen toggle`. That command calls the root helper itself, so it works without the service and without the extension. It turns the screen off only when the screen is certainly on, so any doubt turns it on. GNOME ignores such shortcuts on the lock screen.

**Monitor layout.** GNOME saves one layout for each exact set of connected monitors, connector names included. A dark lower screen is a disconnected one, so GNOME looks for a layout without it. If there is none it puts all monitors in a row, and if there is an older one the others jump to that. A dock also gives monitors new connector names, which makes yet another set.

- The service remembers the layout once it has not changed for 2 seconds, by maker, model and serial number, in `~/.local/state/inkdock/monitor-layouts.txt`.
- When only the lower screen goes, the others get back their position, scale, rotation, mode, primary and colour settings. When it returns, so does the whole layout.
- The same happens after sleep, after login, and when a dock is connected while the lower screen is off.
- On a computer without a lower screen that InkDock knows, it never changes the layout.
- A lower screen that InkDock does not know, in a UX8402VV, is not switched, and the menu says so. A dark panel cannot say what it is. If the firmware confirms that it is off, login and "off" light it.
- Layouts are applied as temporary. `monitors.xml` is never written by InkDock, and GNOME asks no question.
- A layout that the user sets in Settings wins, also while the lower screen is off. The lower screen then returns to the same place next to the main screen.
- GNOME shows its own choice for a moment before it is corrected. An app cannot prevent that.
- Every change makes all monitors flicker. Measured on 2026-12-28: turning off gives two changes, GNOME's own when the panel disconnects (3.4 to 4.0 seconds after the power is cut) and one correction by InkDock 0.09 seconds later. Turning on gives one, all GNOME's. InkDock's is not needed when GNOME has the right layout saved for the monitors without the lower screen. Taking the lower screen out of the layout first would add a change, not save one.
- If something else keeps changing the layout, InkDock gives up after 4 corrections.
- GNOME itself moves windows back to the lower screen, if the user had put them there.

**Pen settings.** A pen that is set to another screen may be the user's choice, so InkDock never changes that without asking.

- At login the service repairs only what cannot be a choice: a setting that is missing or damaged, and a connector that got another name. It does so only if the pen is there and its screen is connected.
- `~/.local/state/inkdock/pens.ini` holds what was set before InkDock, saved once at install, and what InkDock wrote by itself since. Uninstalling puts the old value back only where the present one is still InkDock's own. `pens-backup.txt` lists every value that was ever replaced.
- `install.sh` asks about a pen that is assigned to the other built-in screen. Only a yes changes it.
- `inkdock pens reset`, or "Reset pen settings" in Settings, sets both pens to their own screens and to "absolute". Other settings, such as left-handed, stay. `inkdock pens` only reports.

**Without the service.** The `inkdock` command does these itself, so they work while InkDock is off or after a crash: screen on and off, brightness, camera on, microphone on, status and the pen commands. When it switches the screen without the service, it also keeps the monitor layout, with the same code. Turning the camera or microphone off needs the service, because only that covers what is plugged in later.

**On and off.** `inkdock off` lights a dark screen, waits for the monitors to settle, then disables and stops the systemd unit. If the screen cannot be lit, InkDock stays on and says why. `inkdock on` enables and starts it. Whether InkDock is on is systemd's own setting and is stored nowhere else.

- A camera left off comes back at the next restart of the computer, and one plugged in later works. The question before turning off says so.
- The wish is remembered. When InkDock is turned on again, the camera is turned off again.

## 8. Root helper

- Accepts exactly one argument out of camera-on, camera-off, screen-check, screen-on, screen-off. No paths, no numbers, no environment, no config. For the lower screen it also reads the Linux version and the laptop model, and asks the firmware one fixed question.
- Camera: goes through every USB interface of the video class (0e) and sets its authorized flag. It never touches an interface of another class, so microphones keep working. Camera-on then asks the kernel to attach the driver again.
- It carries on if one camera fails, then exits with a distinct code, so a partial result is never reported as success.
- It takes no device names. The set comes only from what the kernel lists.
- Screen: writes one constant to one fixed path. The constants come from T14. Some kernels use them the other way round, so it first checks all of this, as root and before every switch:
  1. The main board is a `UX8402VV`. Nothing can override that.
  2. Linux is 7.3.4 or newer.
  3. The firmware says "on" and `bl_power` is 0, or the firmware says "off" and `bl_power` is 4. To ask, it writes the fixed number `0x50031` to `dev_id` in `/sys/kernel/debug/asus-nb-wmi` and reads `dsts`. That number only chooses what to read. Afterwards it writes 0 there (unless it is killed at that moment; the next question repairs it), because reading `devs` with the number still in place would switch the screen off. Only one helper asks at a time. The file `devs` beside them, which can change devices, is never used.
- If anything is missing, refused or does not agree, it writes nothing to the screen, not even the same value. With Secure Boot on, Linux is expected to refuse the question. With `lockdown=integrity` and Secure Boot off, it did on the test laptop.
- After switching it asks the firmware again. If the screen did not follow, that is a failure. It never tries another value.
- screen-check does only the check. Its exit code says why the screen can't be switched: 7 Linux is too old, 8 not the tested model, 9 the firmware can't be asked, 10 not sure.
- Reads back the value and returns a clear exit code.
- Installed root-owned in /usr/local/libexec/inkdock/. A polkit policy ties each action to that path and argument. The policy allows the active local session without a password, and denies inactive and remote sessions.

Known limit: polkit treats a user's background services as part of that user's active desktop session. Our own service depends on this. It means that any program running as you, while you are logged in at the machine, could also ask for these five actions. A login over SSH is refused directly, but could ask your user service to do it. In a virtual machine with SELinux on, a login over SSH got "Not authorized" (2026-12-29).

## 9. Toolbar extension

Files: `screens.js` finds the screens, `service.js` talks to the service and the signing app, `toolbar.js` draws, `windows.js` places the signing box, `extension.js` connects them.

A column on the left edge of the lower screen, with a setting to move it to the right. It is a column because height (576) is scarcer than width (1920). It is 208 wide, leaving 1712 for windows.

```
+----------+-----------+------------------------------+
| PDF      | Sketch    |                              |
+----------+-----------+                              |
| Number pad           |                              |
+----------+-----------+        your windows          |
| Camera   | Mic       |                              |
| On       | Off       |                              |
+----------+-----------+                              |
| Brightness           |                              |
| ----------o--------- |                              |
+----------------------+                              |
|                      |                              |
|      | Screen |      |                              |
|      | On     |      |                              |
+----------------------+------------------------------+
```

- Main buttons are 96 high, about 15 mm.
- Finds its monitor by vendor and product through Mutter's monitor list, after every change of monitors. If the lower screen is gone the toolbar is destroyed together with its reserved space. When the screen returns it is built again at the saved edge. No state is kept in the toolbar itself.
- **It never covers the signing box.** The box is placed beside it, a box as wide as the screen is made narrower, and a box dragged over it goes back beside it when let go. While the box is over it, the buttons are hidden, so nothing of the box is ever covered.
- The side is the setting `side` in `org.gnome.shell.extensions.inkdock`, also on the extension's settings page.
- PDF sends the `add-signature` action over D-Bus, which starts the app if needed. The app gets an activation token, so its window may take the focus.
- Taps on a button that is still working are ignored. Sliding sends one value at a time, always the newest.
- Space is reserved, so maximized windows do not go under it. Fullscreen windows cover it.
- State is shown by icon, label and colour together. The camera button never shows "off" while the state is blocked.
- Notices use GNOME's own on-screen display on the main screen, for example "Microphone off", whoever made the change. Failures are shown there too.
- If the service is not running, buttons are greyed out with "Service not running".
- Icons are GNOME symbolic icons or drawn for this project.
- If InkDock can't switch the lower screen, the Screen button is left out as if the user had hidden it. The toolbar gives no reason. The menu shows it in place of the "Lower screen" switch. The top bar icon stays the usual one, because on most computers this is normal.
- Contains no device logic.

**Icon in the top bar.** `indicator.js` draws the icon and menu, `health.js` decides what they say, `program.js` runs the `inkdock` command, `question.js` asks about the camera and microphone.

| Icon | When |
|---|---|
| running | The service answers and nothing is wrong. Also during the first 6 seconds after a start |
| turned off | The unit is not enabled |
| problem | The service is gone for more than 6 seconds, a camera cannot be turned off or does not work, or the helper is missing. The first line of the menu gives the reason |

- GNOME's own camera and microphone icons are shown beside it, only when InkDock turned them off.
- Restart and Turn off use the command and not the service, so they work after a crash. The lower screen does so only while the service is not there.
- **One click does one thing (T39).** The switches in the menu are `switch.js`. GNOME's own line with a switch lets the round part be dragged, and that part keeps the clicks that land on it: the switch moves, but the program gets no "activate" and the menu then shows something that is not so. Ours is only a picture, and the whole line takes the click.
- The menu and the toolbar both use `_switch()` in `extension.js`, which asks the service for a definite on or off. While that runs the menu says "Turning on..." or "Turning off..." and more clicks do nothing. After 10 seconds without an answer it says so and shows the real state.
- The menu stays open after a click on a switch, to show the result. A second click within 0.4 seconds is a double click and does not count.
- Whether the lower screen is on comes from the service, never from GNOME's list of monitors, which is 3 to 4 seconds late. The service watches `bl_power`, so it also hears of Super+F8 and the command at once.
- Opening the menu asks the service for everything again.
- "Show number pad" and "Hide number pad" work like the line for the toolbar. No line has a check mark, because that indents it.
- The service writes one line to the log for each request to switch something, with the result.
- Restart InkDock restarts the service and builds the toolbar again. New extension code still needs a new login, which is a limit of GNOME.
- The menu says "lower screen", as everywhere in InkDock, because ScreenPad is a product name of ASUS.
- Settings: `show-toolbar`, `show-icon` and `side`. A hidden icon comes back through InkDock Settings in the app grid's right-click menu.
- The question is placed on the main screen with a private field of GNOME's dialog. GNOME would use the screen with the mouse, and a finger does not move the mouse.

## 10. Testing

| Layer | Method |
|---|---|
| ink-core, pdf-ink | Unit, property and regression tests on PDFs generated by our own test code |
| Saved PDFs | Poppler renders the result and tests compare ink position with the expected spot. Headless Firefox and Chrome check that ink is visible and the right way round, on plain pages and on flattened fields. Chrome was already installed. SHA-256 of the original before and after |
| Service | Tests with fake devices, on a private D-Bus |
| Helper | Tests against a fake /sys tree. That path override exists only in test builds |
| Extension | Headless GNOME Shell 51 with virtual monitors, then mutter-devkit |
| Pen feel, palm, live call, sleep, reboot | By hand on this machine |

Virtual monitors have different IDs, so nested tests use a test-only ID setting.

Gate after each task: scripts/check.sh, also available as `npm run check`. It runs Prettier, ESLint, cargo fmt, clippy with warnings as errors, cargo test, cargo audit, Semgrep and Snyk. `INKDOCK_SNYK_ORG` names the Snyk organization, if it is not the usual one.

What each scanner covers, measured with planted faults on 2026-12-27:

| Scanner | Rust packages | Rust code | JavaScript packages | JavaScript code |
|---|---|---|---|---|
| Snyk Open Source | No. It does not recognise Cargo files | - | Yes | - |
| Snyk Code | - | No findings for a planted command injection. Treat Rust as not covered | - | Yes |
| cargo audit | Yes | - | - | - |
| Semgrep | - | Partly. It found unsafe code, but not the command injection | - | Yes |
| Clippy | - | Yes, for correctness, not security | - | - |

No scanner checks the C and C++ libraries (Poppler, qpdf, GTK). Those get security fixes through Fedora updates. Shell scripts have our own tests, and ShellCheck if it is installed. Every finding is fixed, or has a comment that says why it stays.

An unresolved high or critical finding needs a written reason.

## 11. Install and uninstall

- install.sh makes every check before the first change. It stops, with nothing installed, if it runs as root, a tool is missing, Fedora is image-based, GNOME is not 51, Linux is older than 7.3.4, or the laptop may have a lower screen that InkDock does not know (T53). Another Fedora than 45, or SELinux, gives a note only.
- It also stops on any other desktop than GNOME. `XDG_CURRENT_DESKTOP` says which one it is. In a text console that is not set, so install.sh asks the user's systemd, which got it from the desktop. If neither knows, it goes on.
- **Which laptops (T53).** The danger is a lower screen that goes dark and can't be brought back, so only laptops that may have one stop the installer. On a UX8402VV it goes on. On any other it goes on with a note only if all of these are sure:
  - No backlight and no light in `/sys` has "screenpad" in its name, not even as a broken link.
  - The makers in `sys_vendor` and `board_vendor` can both be read and are not empty. Some computers name the real one only for the board.
  - If the maker of the computer or of its board is ASUS, the driver `asus-nb-wmi` is there. Without it Linux could not show the lower screen, so its absence says nothing.

  A second screen that Linux does not show as a ScreenPad passes. InkDock could not switch that one either, it has no such device.

  Everything else stays as strict as before: stop, or `--untested-hardware`. The rule decides only whether files are installed for the user. The helper has its own check, which this does not change: it switches the screen of a UX8402VV and no other, and asks the firmware first. So even a wrong answer here can't switch a screen off. The brightness of the lower screen is as strict (T54, section 7). The shortcuts Super+F8, Super+F4 and Super+F5 are not added where there is nothing to switch, and are given back if an earlier installation with the option took them.
- `--untested-hardware` skips only the check of the laptop model. It is kept in `~/.config/inkdock/untested-hardware`, shown by `inkdock status` and removed by uninstall.sh. The lower screen is never switched there.
- The root commands are left out if `/usr/local/libexec/inkdock` or a folder above it is a link, does not belong to root, or can be written by others. Whoever can write there could replace the helper. The same goes for the files that root would copy: nobody but root and the user may be able to change them.
- install.sh stops if the name of its own folder could turn into a command in the printed lines, or if HOME or an XDG folder is not a plain absolute path.
- install.sh and uninstall.sh run as the user and never call sudo. install.sh prints the root commands, what each changes and how to undo it, only if the helper or policy differs.
- Before a change, the old value is saved in ~/.local/state/inkdock/: shortcuts, the list of extensions, and the settings of both pens.
- The app entry is `org.inkdock.Sign.desktop`, with the same ID as the app. It gives the app grid and Open With for PDFs. `mimeapps.list` is never written, so the default PDF app stays.
- If InkDock was turned off, installing again leaves it off.
- uninstall.sh first turns the cameras and the lower screen on, waits for the monitors to settle, and stops the service. Then it restores the shortcuts, puts back the pen settings that InkDock repaired by itself, and removes only its own files. It names the two folders that stay. It works while InkDock is off or its service has crashed.
- The udev rule goes to `/etc/udev/rules.d/`, with a printed command. Left behind after uninstalling it does nothing, as there is no marker.

## 12. Main risks

| Risk | Response |
|---|---|
| Panel power works differently from the source | T14 on hardware first, with a recovery command ready |
| A call app does not pick the camera up again by itself | Test in the user's real call app. Some apps may need the camera chosen again |
| pkexec refuses a request from a user service | Prove it early in T15 |
| GNOME 52 breaks the extension | App and service do not depend on it. It declares GNOME 51 only |
| A camera cannot be turned off this way | Show "Can't turn off" with its name, never "off" |
| The connector or USB port changes | Everything matches on IDs |

## 13. Decisions (user, 2026-12-27)

1. Name: InkDock. The repository folder keeps its name.
2. License: GPL-3.0-or-later.
3. Shortcuts: Super+F8 for screen on/off, Super+F4 and Super+F5 for brightness. Old bindings are backed up and restored on uninstall.
4. No password for camera on, for the active local login session only.
5. Toolbar on the left by default, with a setting for the right.
6. The Camera button covers every connected camera, video part only. This replaces the brief's "leave external webcams alone".
7. The signing app is built first. Work then stops until the user has tried it.

## 14. Phase 2: purpose and findings

Two more tools for the lower screen: a sketch pad, whose drawing is pasted into any app, and a number pad that types into the app in use. Phase 1 keeps working as it does.

Not in phase 2: keeping sketches, opening a saved sketch again, text or shapes, handwriting recognition, a full keyboard.

Checked on 2026-12-28. Nothing here was tried yet, only read.

| Item | Finding | How known |
|---|---|---|
| Pens | The kernel lists an eraser and one side button for both pens. Whether the user's pen really sends them needs a hand test (H8) | Read |
| Side button | GNOME turns it into a right click by default | Read |
| Virtual keyboard | GNOME 51 offers extensions `create_virtual_device` with `notify_keyval`. GNOME's own on-screen keyboard uses the same. No root needed | Read in GNOME's code |
| Pasting after closing | Mutter has a list of formats it can take over when an app closes, and PNG is in it. That it does so is proven by a test in T26 | Read in the library |
| Test apps | LibreOffice, Chrome, Firefox, GNOME Terminal and Xwayland are installed. No new packages are expected | Read |
| Toolbar height | The buttons are 104 high, not 96 as section 9 says. One more row of that size does not fit in 576, but does at about 96 | Read, estimated |

## 15. Sketch pad

Part of the signing app's program, started with a new app action `sketch`, the same way as `add-signature`. It needs no PDF and opens no PDF window. One sketch at a time: pressing Sketch again brings the open one to the front.

```
+-----------------------------------------------------------------------+
|  ==      |  Move  | Main screen | Pan | Show all | - | 100% | + | More
+--------------------------------------------------+--------------------+
|                                                  | black blue red green
|                                                  | 3 widths    Eraser |
|                    view                          | Undo  Redo  Clear  |
|              of a larger canvas                  | Save PNG  Save SVG |
|                                                  | Transparent  High resolution
|                                                  | Close       Copy   |
+--------------------------------------------------+--------------------+
```

### Shared with the signing box

The window parts of `signing_box.rs` move into a module of their own that both use: finding the screen, placing through the extension, the frame for moving and resizing, the palm rule for buttons, and remembering the place. Pen input (`pen.rs`), the palm rule (`palm.rs`) and strokes (`ink-core`) are used as they are, apart from the side button below. The move is a task of its own that changes no behaviour, with the signing tests as proof.

### Window
- First size 270 by 85 mm, beside the toolbar. Kept in millimetres, per screen, in `~/.config/inkdock/sketch-pad.ini`. Only the size and place are stored there.
- If the lower screen is off or missing, it opens on the main screen.
- It is an ordinary window and does not stay on top. So the signing box, which does, can never end up behind it.
- It opens above a dock, and not under one that covers the lower screen. The extension knows where Dash to Dock is and answers `Room`. Until the new extension is loaded, the app leaves 72 pixels free at the bottom if a dock extension is turned on. The dock's own settings are never touched.

### View and canvas (T34)
- The window is a view of a canvas of 900 by 600 mm. **Resizing never moves the ink on the screen**, whichever edge or corner is dragged. The window may be smaller than the ink. Ink out of view is kept.
- Pan button: pen, mouse or one finger moves the view. Two fingers do so at any time. Panning stops at the edge of the canvas.
- Two fingers count only if both came down within 0.4 s and both moved 3 mm in about the same direction. A third touch ends it. While the pen is near nothing pans, and if the pen comes during a pan, the pan is taken back. The eraser end still erases while Pan is on.
- A small arrow at an edge shows that there is ink behind it. In the sketch pad a tap on it goes to the nearest ink on that side: to the whole line if it fits, or else to its nearest part. A finger may be 4 mm beside it, a pen or the mouse must be on it, because they draw. The signing box has the arrows too, but no panning.
- Copy and Save always use the whole sketch. Undo is about lines only.
- A resize that ends under the toolbar or a dock is cut off there, so the ink stays in place. Moving the window there still moves it back.

### Zoom (T46)
- **Show all** replaces Center, which showed an empty page if there was ink only in two far corners. It fits all ink with 3 mm around it, and is marked while it does. A second tap goes back to 100 percent and to the place from before. A small sketch is centered and never larger than 100 percent.
- 10 to 400 percent: minus, the percent, plus. A tap on the percent goes to 100. Ctrl with the wheel zooms around the pointer, Ctrl with plus, minus and 0 like the buttons. Only Show all may go below 10.
- **Pinch.** Both fingers must move 3 mm, in opposite directions, so a resting palm and one finger never zoom. Once started, two fingers pan and zoom together, around the point between them. A slide begins to zoom only when the distance has changed by 6 mm, because fingers never keep it exactly. The other rules for fingers above hold for both, and the pen takes a zoom back as well.
- Ink belongs to the paper. New lines have the chosen width on the paper, so they look thinner on the screen when zoomed out. The eraser is 1.5 mm on the screen at every zoom.
- Where a line would be less than 0.8 pixels wide it gets a core of that width, only on the screen. Otherwise Show all could show an almost empty page again.
- What is beside the canvas is gray, and takes no ink. The middle of the view is always on the canvas.
- While Show all is on, a new window size or the other screen fits it again. Otherwise the middle of the view stays in the middle on the other screen. If Undo or Redo leaves ink, but none of it in view, all of it is shown. Clear goes to 100 percent. A line in the making ends when the view changes, or it would jump.
- **Speed.** `picture.rs` keeps the finished lines as a picture. When a line goes away only its place is painted again. The picture for a new view is made in slices of at most 8 ms per frame. Until it is finished, the last one is stretched, so the pen never waits for it.
- `view.rs` in ink-core knows only a sheet, a window and their sizes, no ink and no GTK, so that a page of a PDF can use it too. The two ends of a line have 64 corners and not 16, or they would look like nuts at 400 percent.
- Room in the top bar: Check pen and Reset size are now behind **More**. No button got smaller.

### Two screens (T35)
- A button moves the window between the lower screen and the laptop's own main screen, and says which. The signing box has it too. It is hidden while the other screen is off, missing or behind the closed lid.
- Ink keeps its real size, and undo, tool, color, width and the part of the canvas in view stay. Size and place are remembered per screen, and the last screen per tool. If that screen is off, the other one is used.
- A signing box with ink does not get smaller on the other screen, because it cannot pan.
- Dragging the window across does the same as the button.

### Custom colors
- The four quick colors stay as they are. Beside the tools is a block with eight places for the person's own colors, "+ Add color" and the line "Hold a color to change it". So using one takes one tap, and the rows of tools have no more buttons than before. An empty place is a dashed circle. The block takes about 20 mm of the paper's width at every size of the window, so nothing moves when a color comes or goes.
- **Fixed places.** A color keeps its place until the person changes or deletes one. Until 2026-12-30 it was a list of the last four used: the newest went to the front and the oldest dropped out without a word. That was wrong, nobody could find a color again.
- Add color only adds, at the end. A color that is there already, or is a quick one, is chosen instead. If all eight places are used, a message says so and the picker stays closed.
- Holding a color for 0.7 seconds opens Change, Delete and Cancel, with a finger, the pen or the mouse. So do the right button, the menu key and Shift+F10. The release after it is no tap, moving away ends it, and a resting palm holds nothing.
- Change puts the new color in the same place. If it is there already, that one is chosen and the list stays. Delete does not ask, "Undo" in the message brings the color back to its place for a few seconds.
- After Change the pen has the new color. If the color in use is deleted, here or in Markup, the pen goes back to the one from Settings. Ink that is drawn keeps its color.
- The picker lies over the tools, inside the same window. So it covers no ink, needs no place of its own, and moves to the other screen with the window. GTK's own color window was not used: it is a second window, which GNOME puts wherever it likes, and its parts are small for a finger.
- It has a field for saturation and brightness, a strip for the hue, the new color, Cancel, and Add or Change. Finger, pen and mouse work. A finger is ignored while the pen is near, as with all buttons. Cancel, Escape and a pen or mouse on the paper close it without a change. That touch leaves no ink.
- **One list for the sketch pad, Markup and the PDF window,** in `~/.config/inkdock/sketch-colors.ini`, each color as `#rrggbb`. The key is still called `recent`, so that the colors from before stay, in the order they had. An older InkDock can read the file, but keeps only four. Each program reads it again before it changes it, and when the other one has written it. Colors are named by themselves and not by their place. An empty list counts, a file without a list does not. Anything in it that is no color is ignored. If the file cannot be written, the colors stay until the program ends.
- PNG, SVG and Copy have exactly the chosen color. Choosing or changing a color is not an undo step.

### Drawing
- Colors: black, blue, red, green, or a custom one. Widths from light to full pressure: thin 0.2 to 0.8 mm, medium 0.4 to 1.6 mm (as for signing), thick 1.0 to 4.0 mm. Each line keeps its own color and width.
- The eraser removes whole lines, as in "Draw on the page". The eraser end and the side button erase for as long as they are used, whichever tool is chosen.
- A quick pen check shows whether the pen sends its eraser and side button, and what each one does. If the pen sends neither, the Eraser button is enough.
- One sweep of the eraser is one undo step. Clear can be undone. 200 steps are kept, in memory.
- Finished lines are kept as a picture for display, so a full sketch does not slow the pen down. Exports always use the lines themselves.
- Only a pen or mouse draws. Buttons ignore touch while the pen is near, and for 500 ms after.
- Buttons are at least 9 mm in both directions.

### Copy
- Called Send until T47, which sounded as if it went to somebody. Ctrl+C does the same, unless the keyboard is in a text field.
- Copies a PNG, trimmed to the ink plus 3 mm, with the resolution of the screen it is on. Every app then shows it about as large as it was drawn. "High resolution" copies 300 dots per inch instead. It is off each time the sketch pad opens. Save always uses 300.
- A drawing so large that it would need more than 50 million pixels gets a lower resolution, and the message says so. It is never cut off. The whole canvas at 300 dots per inch would be 75 million. Making 50 million takes 200 MB of memory for a moment. SVG has no such limit. The picture never depends on the zoom.
- Measured on 2026-12-28 with `tests/manual/paste-size.sh`, with pictures copied in the test session (lower screen 6 pixels per mm, main screen 5):

  | App | From the lower screen, 57.0 x 7.0 mm, 342 px | From the main screen, 57.0 x 7.0 mm, 285 px | High resolution, 68.6 x 8.6 mm, 810 px |
  |---|---|---|---|
  | LibreOffice Writer | 57.0 x 7.0 mm | 57.0 x 7.0 mm | 68.6 x 8.6 mm |
  | LibreOffice Impress | 57.0 x 7.0 mm | 57.0 x 7.0 mm | 68.6 x 8.5 mm |
  | Firefox | 342 px, as drawn | 285 px, as drawn | 411 px, as drawn |
  | Chrome 159 | 342 px, as drawn | 285 px, as drawn | 810 px, about twice as large |

  Chrome ignores the size in the file. Other apps built on Chrome may do the same.
- White background. Transparent is a switch in the window, off each time the sketch pad opens.
- Only PNG is offered, so what GNOME keeps after closing is certain to be the sharp version.
- The sketch pad stays open and shows "Copied. Paste it with Ctrl+V." Copy is disabled while there is no ink.

### Save
- PNG or SVG, chosen in the file dialog. The background follows the switch. SVG holds filled shapes, not a picture.
- The file dialog asks before replacing a file. If InkDock has to add `.png` or `.svg` to the name, the dialog has not seen that name, so InkDock uses the no-overwrite save of section 6 and asks itself if the name is taken.
- A replaced file is written beside the old one first, so a failure leaves the old one whole.

### Privacy and closing
- As in section 6: nothing on disk except what the user saves, no contents or file names in logs, no memory dumps.
- Closing asks first if there is ink that changed since the last Copy or Save: "Close without keeping this sketch?" Cancel is the default. The same holds for Escape and Ctrl+W. Logging out is held back by GNOME's own warning.

## 16. Number pad

```
+---------------------------+
|  Move  | Main screen | X  |
+------+------+------+------+
|  1   |  2   |  3   |  -   |
+------+------+------+------+
|  4   |  5   |  6   | Tab  |
+------+------+------+------+
|  7   |  8   |  9   |      |
+------+------+------+ Enter|
|  .   |  0   |  <-  |      |
+------+------+------+------+
```

### Approaches

| Option | Verdict |
|---|---|
| **GNOME Shell's virtual keyboard, drawn by the extension (chosen)** | No root. A part of the shell is not a window, so tapping it cannot take the focus |
| App window plus the RemoteDesktop portal | GNOME asks for permission, and a window takes the focus |
| uinput or ydotool | Needs root or access to all input. Not without the user's decision |

T29 proves the first option before the pad is built, in a Wayland app, in an app through XWayland and in LibreOffice Calc. **If it fails, work stops and the user decides.**

Result, 2026-12-28: it works, without root, with Num Lock on and off, in Calc through XWayland, Chrome on Wayland and X11, Firefox and a terminal. `tests/manual/type-numbers.sh` repeats that by tapping the pad itself. A keyboard made just before its first key loses that key, so it is made when the extension starts.

### Typing
- Sends the keys of the main keyboard (1, period, minus), not of a keypad. Num Lock only changes keypad keys, so it makes no difference. The point is always a point, also where Calc would use a comma for the keypad.
- **No key is ever held down.** Each tap sends press and release together. Holding backspace sends such pairs from a timer, with the user's own delay and speed from GNOME's settings. So no app can be left with a stuck key.
- The timer stops on release, on a cancelled touch, when the finger leaves the key, and when the pad is hidden, closed or destroyed.
- Works with finger, pen and mouse. The keys cannot take keyboard focus.
- Nothing typed is logged, stored or shown. Only the place of the pad and the layout setting are kept.

### Place
- Drawn by the extension on the lower screen, above windows. Keys about 14 mm. The bar at the top moves it, X closes it.
- Its place is remembered in the extension's settings. It is closed after login.
- It cannot be moved over the toolbar. If it touches the signing box, it goes to the nearest free place. If there is none, it hides until the box is closed.
- If the lower screen is off, it opens on the main screen near the bottom edge, where it is less likely to cover the text field in use. It can be moved from there. If the screen it is on goes away, it closes.
- GNOME turns extensions off on the lock screen, which closes the pad and removes the virtual keyboard.
- Setting: "7 8 9 on top", off by default.

## 17. Phase 2: toolbar, tests, risks, decisions

### Toolbar and menu
- Sketch and Number pad are on the toolbar, see "Toolbar layout" below. Number pad is coloured while open. All buttons are about 96 high (15 mm).
- The same two entries in the menu of the top bar icon. The number pad does not need the service.
- The app grid's right-click menu gets "Sketch". With that the user can try the sketch pad without logging out.
- `org.inkdock.Windows` gets one new method for windows that do not stay on top. The old one stays as it is, so the signing box works with either version of the extension. With the old extension the sketch pad stays on top until the next login.

- On the side that touches the edge of the screen, the toolbar leaves 16 pixels free instead of 8. Measured on the right edge with one font and dock: nothing reaches past the screen. The buttons ended 8 pixels, 1.3 mm, before it.

### Toolbar layout (T36)
- All buttons have one size. "PDF" is "PDF, sign it or write on it" for screen readers. Screen shows its state like Camera and Mic, and stays alone at the bottom.
- `buttons.js` lists what the toolbar can show. A new button is one line there and its actor in `toolbar.js`. The toolbar and Settings both read the list.
- PDF was called Sign until beta 1 and still has the id `sign`. So an update keeps its place, and whether it is shown.
- As long as nobody has moved a button: those of a group share rows of two. One that is alone keeps its size and is in the left column, with the place next to it empty. Only the brightness spans both columns. Hidden buttons leave no empty rows.

### Room for more buttons (T50)
- The toolbar has six rows of two places, so 12 buttons are the most. `layout.js` decides where each one is and how high the rows are. It has no GNOME in it. The toolbar and the picture in Settings both use it.
- Brightness is one line, a sun and the slider, without a word or a percent. Screen readers still call it Brightness. The field is 90 real pixels high, and the slider takes a finger on 84 of them, 9 mm.
- A button is 144 real pixels high as long as the rows fit. After that all of them get equally lower, never below 130 of the 864, about 14 mm:

| Buttons | Brightness | Rows | A button |
|---|---|---|---|
| 7, all of today | yes | 5 | 144 |
| 8 to 10 | yes | 6 | 138 |
| 12 | no | 6 | 130 |

- With 8 there are six rows already, because Screen has one of its own, away from the others. With 10 or more it can share its row, but only with a button without a state, such as Clear or PDF. Camera and Mic are always side by side. So a finger that misses Mic never turns the screen off. `hasState` in `buttons.js` says which ones have a state. Places that somebody chose are never changed.
- Lower buttons have smaller signs and words, in two steps. The second one is only for a lower screen with larger scaling.
- "Service not running" is in the largest gap. Without one it takes the place of the brightness, which is of no use then. With 12 buttons it is not shown, only the menu says it.
- **Places.** The setting `button-places` has a place for each name, and is empty until somebody moves something. From then on nothing moves by itself: a hidden button leaves its place empty and comes back to it, unless something else was put there. What has no place gets the first free one. Damaged values and names of other versions do no harm.
- Empty rows share the height that is left, also those at the bottom once a row above is empty. If Screen can't be switched, its place stays empty and no other button moves there, so a finger that wants Screen never turns off the camera.
- Two buttons change places. If the brightness is one of them, the two whole rows do.
- In Settings a finger is taken at once when it is on a button, so the page does not scroll with it. On an empty place it scrolls. This is not the desktop's own drag and drop, which a finger does not always start. The arrow keys and four large arrows do the same as dragging.
- If all places are taken, Settings says so and the other switches can't be turned on. The brightness needs two places.
- **Every later button** gets `isNew` in `buttons.js`, so it is off until it is chosen, and a line in the menu. Tests fail without them.
- The tests use five made-up buttons. They are put into the copy that is tested (`tests/toolbar/later-buttons.txt`), and are never installed.

### On the main screen (T51, T52)
- Setting `toolbar-screen`: lower (the usual one) or main. It counts only where there is a lower screen, which is on a UX8402VV, also while that is off, and wherever the panel is connected (`hasLower` in `screens.js`). Everywhere else the toolbar is on the main screen and Settings does not show the choice. An ASUS with an unknown lower screen counts as one without, but the menu says why it is not switched.
- The main screen is the known panel, or else the one that is built in. Without any, for example with the lid closed, it is the primary one.
- `auto-hide-main` is a setting of its own, and on at first. On the main screen a toolbar that is always there takes room from every window.
- **Place.** It gets what the top bar and docks leave free: `leftOver` in `geometry.js` for reserved space, and the known docks also while they reserve none. Its own space does not count, or it would push itself away. GNOME reserves space only for what begins at the edge of the screen. So with a dock on the same side the toolbar, if it is always there, also has the strip below the dock, but shows nothing in it.
- A dock that hides by itself comes and goes. While a finger or the mouse is on the toolbar it stays where it is, and moves afterwards. A toolbar that is always there keeps the place beside the dock at its largest, so windows don't change their size each time.
- **Fullscreen.** GNOME hides the toolbar with its tab, and a swipe is ignored while that is so. When a toolbar is made, GNOME asks for its screen before it has a place and takes the corner of the main one. So `_show` decides this once by itself. Otherwise a full-screen window there would also hide the toolbar on the lower screen.
- **Size.** `measure.js` works out the points in a millimetre from GNOME's size of the screen and the real one. Mutter does not give extensions the real one, so it is read from the EDID in `/sys/class/drm`. Unknown is 6 points in a millimetre. A button, the slider and the tab are never smaller than on the lower screen in points, and never less than 9 mm. If the buttons do not fit in the height, rows get lower as in T50.
- **Brightness** without a lower screen is GNOME's own, `Main.brightnessManager`: the scale of the built-in screen, or the one for all (`mainlight.js`). Without one there is no slider, on the toolbar, in the menu and in Settings. On a UX8402VV it stays that of the lower screen, wherever the toolbar is. On another laptop with a lower screen there is none, see section 7 (T54).
- **Screen** on the main screen can also light the lower screen again. On the lower screen that would make no sense, because the toolbar goes with it. Without a lower screen there is no such button.
- **Markup (T66).** On the same screen the ink, the pen and Markup's panel are above the toolbar, and the panel keeps away from it. A copy of another screen covers the toolbar like the top bar and docks. It comes back with Pause, and until then neither a swipe nor the mouse at the edge brings it (`isCovered` in `autohide.js`), because nobody would see it. Without a lower screen InkDock's messages are in Markup's panel meanwhile. Save picture hides the toolbar and the number pad for a moment, as it does with the panel. Widths in millimetres go by the size of the screen, as with the toolbar. On the UX8402VV they are as before.
- `computer.js` finds out which computer it is. It decides what is shown, and with `mayDim` whether GNOME's brightness is used. The lower screen itself is guarded by the helper and the service, which do not depend on it. Tests set `INKDOCK_TEST_COMPUTER` and `INKDOCK_TEST_MAIN_SIZE`, because they run on any computer.

### Microphone key (T57)

Off at first, in Settings, "Keys". On, the key with the crossed-out microphone does what the Mic button does.

- **GNOME keeps the key.** GNOME's program for media keys takes it in every mode, and GNOME Shell tells that program about each press with `_emitAcceleratorActivated` in `js/ui/shellDBus.js`. `mickey.js` stands in front of this one function. It answers the press or passes it on unchanged. No setting of GNOME is read or written, so there is nothing to repair after a crash. Emptying GNOME's setting for the key was not chosen: after a crash the key would be dead.
- **Which press it is:** `global.display.get_keybinding_action(256, 0)`, the number of KEY_MICMUTE (248) and 8. It does not depend on F9. Your own shortcut for the microphone is another action and stays GNOME's.
- **At every press** InkDock answers only if the service runs, there is a microphone and the last request has its answer. Otherwise GNOME gets it. Only for the first 2.5 seconds of a request a second press is ignored, as on the button: GNOME would change one microphone in the middle of InkDock's work on all of them. The service itself answers within 2 seconds. `SetMicrophone` has no time limit on the bus, so "has its answer" is exact: the service answered, or it is gone. If the service hangs, one press is lost and the next ones are GNOME's.
- A mistake in our step passes the press on. After one in the request there is a notice, and the next press works.
- If GNOME muted only the microphone in use and another input is live, the button says on. So the first press turns all of them off, and the second brings back the one in use as well.
- If another extension stands in front of ours, ours stays there after the switch is off, and only passes on. Otherwise GNOME's own function is back.
- If GNOME gives the function another name, the key stays GNOME's, and a notice says so when the switch is turned on.
- **Lock screen:** InkDock is off there, so the key is GNOME's and can turn on the microphone in use while InkDock had all of them off. Decided by the user on 2026-12-31: running InkDock on the lock screen would be the larger risk.
- **The light on the key** is set by Linux. It follows the switch of the built-in microphone in the sound driver, whoever changes that, so InkDock's off lights it too (tried by the user with the Mic button). It knows no other microphone: if a program mutes only the built-in one, it says muted while a USB microphone is live. InkDock never writes the light, because that would cut it off from the sound driver.

Tests: `mic-key` in `tests/toolbar.sh` with a stand-in for GNOME's program and the number of the key, `mic.rs`, and `tests/service.sh` with a private sound server.

### Themes
- Setting `theme`: glass dark (the usual one, T49), dark, light, raised dark, raised light, outline, custom. The usual one is for everybody who never chose, so also after an update from beta 1. A theme that was chosen is stored and stays. The first entry of `THEMES` in `themes.js` and the default in the schema are the same, a test compares them. All but Custom are in the stylesheet. Glass dark and Outline are there twice, more solid for what can lie over windows. `wardrobe.js` puts one style class on the toolbar and on the number pad, so a change shows at once and both always match.
- All colors are in `extension/themes.css`, each with a name, once for each theme. GNOME Shell has no `var()`, so `scripts/stylesheet.py` writes `stylesheet.css` from it. A test fails if that is out of date, if a theme lacks a name, or if a rule has a color without a name.
- Raised: a lighter line at the top edge, and a small, dark shadow close below it. While a button is down the line is dark, the shadow goes and the words move down. No gradients. GNOME 51 draws a border with two colors wrong: only the corners get the second one. So there is a border only at the top, and the shadow is the darker edge.
- What a border does not take, the space inside the button does. So sizes and places are the same in all themes.
- On, Off and warnings have the same colors in all themes, with white words. The words stay, so color is never the only sign.
- GNOME's high contrast setting comes first: black, white borders, no shadow, whatever theme is chosen. GNOME says when it changes. A hidden button gets the present look when it comes back.
- Contrast of words and icons is at least 4.5 to 1 in every state. `tests/themes.test.sh` checks every combination in the stylesheet, `tests/toolbar.sh themes` the colors that GNOME really uses.

### Custom (T42, T48)
- Custom has six settings: what it started from, two colors, height, roundness, background transparency. It can start from every theme but Outline, because its buttons are always solid. If Outline was in use when Custom is chosen for the first time, it starts from Glass dark. There is no setting for the color of the words, so nobody can make a toolbar that can't be read.
- `paint.js` works out all names of `themes.css` from these values. It has no GNOME in it, so tests can go through the whole range of colors.
  - Words are black or white, whichever has more contrast on the button. That is always more than 4.5 to 1. Other shades (pressed, working, not available) are changed until they have it as well.
  - A button with less than 1.25 to 1 to the background gets a border by itself. For a raised one on a bright background it is 1.1 to 1, because its shadow shows it too.
  - The frame of the keyboard focus lies between the button and the background. It takes the first color that is seen on both, and that is not like any button or edge, also not like the white or black button of what is open. On a see-through background only the button counts, because the rest is not known.
  - The background color is for the background only. The fields among the buttons (brightness, the top lines of the number pad and of Markup's panel, the tab, and "Service not running" on a see-through background) have the color, words, edge and height of the buttons. So has a button that is not available, a little flatter. Only edges, shadows and the frame of the focus depend on the background, so that they are seen. Until 2026-12-30 these fields were shades of the background: dark buttons on a white background had a white slider among them.
  - Their names in `themes.css` are `--panel-*`, `--tab-*` and `--track`. The ready-made themes keep their own shades there. In all of them the background and the buttons are both dark or both light, so none had that fault.
  - The shadow never reaches further than 6 pixels, the gap between two keys. High has a hard edge below, like a key cap.
- `style.js` finds the rules for one part, as GNOME does, and `wardrobe.js` sets them on that part. The rules are the ones of `themes.css`: `scripts/stylesheet.py` writes them to `rules.js` as well. A stylesheet loaded at run time was not used, because GNOME then works out the style of the whole desktop again.
- A color counts only if it is a # and six digits. Every value that is damaged or not known is the one of Dark, the others stay. So nothing but known values gets into a style.
- The button of what is open is the other way round than the others: filled with the color of the words, with words in the color of the button. So it differs by at least 3 to 1 in brightness on buttons of any color. A pressed button is between the two. Dark, Light, the raised ones and Glass dark keep their blue, because their buttons are gray.
- On and Off stay green and red. If the buttons have a color like that, these get a white border. How different two colors look is measured in Oklab.
- Several changes within 60 milliseconds are one.
- `wardrobe.js` never looks inside an icon or a label. GNOME replaces what is in an icon, and holding on to it from JavaScript made GNOME Shell crash in the tests.

See-through (T48):
- Only the background of the toolbar and the number pad is see-through. The buttons are the solid ones, so their words never depend on what is behind them. In the first version the buttons were see-through too. On the real screen that was hard to read.
- How solid the background is, chosen by looking at pictures:

| | Toolbar | Over windows |
|---|---|---|
| Slightly, Glass dark | 60 percent | 80 percent |
| Very | 30 percent | 60 percent |
| Completely (T65) | 0 percent | 0 percent |

- "Over windows" is the number pad, and a toolbar that hides by itself. Clearer than that, pieces of letters between the keys make the pad restless. The user wants the clearest one all the same (2026-12-30), so it is a choice of its own and not the usual one.
- **Completely** is no background at all: no tint, frame, line or shadow of it. Its color then changes nothing, `paint.js` does not even look at it. Settings grays that color out and says "Not used, because there is no background" (T56). It stays stored, and comes back with the other three choices. The number pad, the panel of Markup and the toolbar are still there for a finger: a tap between two buttons does not reach the window below.
- What has no button of its own then has a solid field in the color of the buttons: all of T64, and the line below the colors in Markup.
- The frame of the keyboard focus has a second one around it, black or white, whichever is the opposite. On a wallpaper that has the color of the one, the other is seen.
- Nothing stands on the background itself. Brightness has a solid field, and "Service not running" gets one, in Custom with the color of the buttons.
- A see-through background can look like any button, on some wallpaper. So every button has an edge all around, a shade of its own color with 1.7 to 1 to it. A raised button keeps its shadow, but not the light line at the top. Then the button or its edge always differs from the background, by about 1.3 to 1 at least. It is not a colored frame: On is a filled green button with a slightly lighter green edge.
- Glass dark is Dark with this background and these edges. `extension/themes.css` says it that way: it takes all of Dark and changes the rest.
- "outline" was once a third kind of transparency in Custom. The setting still allows it, and it counts as "very". GNOME would otherwise take the default, which is solid. In the same way "Start from" Outline is kept as Glass dark.
- No blur.

Outline:
- Its buttons are clear, that is what makes it. So its words and signs have a soft edge in the opposite brightness, and Camera, Mic and Screen have a green or red border and sign, brighter than the usual ones because lines are thin.
- Its background is 60 percent solid, over windows 84, enough for 4.5 to 1 on black and on white. Over the wallpaper words can come down to 3.8 to 1 on the worst color without their soft edge.
- No shadow and no raised edge. A pressed button is filled gray. The line around a button that is not available can be lost on a middle gray, its words are still there.

### Size of the number pad (T43)
- Number size changes only what is on the keys. A digit grows until it is as high as the key allows, a word until it is as wide.
- Number pad size: Large is 20 percent more for keys, gaps, words and the bar. Each size is worked out again, no picture is scaled, so everything stays sharp. If there is no free place for it, it is made smaller in steps of 2 percent, down to the usual size. The size that was found is kept until the free space changes, so a key that is held goes on.
- The place that is remembered is the top left corner. A larger pad is moved only if it would not be free there, and that is not remembered.

### Choose what shows (T38)
- `hidden-buttons` holds the names of those that are turned off. This is for the buttons of beta 1, which are on at first.
- The menu of the top bar icon switches the camera, the microphone, the lower screen and the brightness, and opens all tools. The top bar icon does not depend on the toolbar.

- Every button that came later has `isNew` in `buttons.js` and stays off until it is chosen. So an update never changes what somebody sees. Markup is the first. Those that were chosen are in a second setting, `chosen-buttons`.

### Markup (T60)
- Writing over the main screen. How it is made, why, and what can go wrong: [draw-on-screen.md](draw-on-screen.md).
- The panel looks like the number pad and follows the theme. Its buttons are at least as large as the keys of the number pad in its normal size, about 13 mm. Labels are short, screen readers get the full name.
- Custom colors are those of the sketch pad, in the same file `sketch-colors.ini`. The rules are the same, see section 15, "Custom colors". Add color shows 23 colors in place of the buttons. Six buttons fit in a row, so with six colors or more there is a second row for them.
- Holding a color opens Change, Delete and Cancel in place of the buttons. After Delete, the button "Undo delete" is there for six seconds, in the place that became free, so the panel does not change its size under the finger. Messages are in the line below the colors. GNOME has no tooltips for its own buttons, so with the mouse on a color that line says more.
- The panel never takes the keyboard, so nobody reaches its colors with the menu key, except with a tool for screen readers.
- If a tool's color is deleted, the pen goes back to the one from Settings and the highlighter to yellow. It has no setting of its own.
- A color's dot has a light and a dark ring, so that it is seen on a button of any color.
- What is chosen in the panel looks like what is open on the toolbar, in every theme. Undo, Redo and Clear without a use look like a toolbar button that is not available, and stay solid.
- With the sketch pad open on the lower screen there is no free place, so the panel lies over it. It can be moved or folded up.
- On another screen (T61) the pen writes on a live copy of it. With other screens connected the panel first shows them as a small picture: two taps in all, one if `markup-ask` is off. `markup-screen` holds the last one: "main", or plug, maker, model and serial number. A screen behind another plug is found again, unless there are two of its kind.
- The zoom of the copy has its own column at the right of the panel, so all other buttons stay where they are.
- What Markup, the sketch pad and the pen for PDFs start with is in Settings, under Pens: `markup-color`, `markup-width`, `sketch-color`, `sketch-width`, `pdf-color`, `pdf-width`. They hold names, not colors. The list is `PROGRAMS` in `inks.js`. The sketch pad reads its two when it opens. Without them it starts with black and medium, as before.

### Auto-hide (T37)
- While it is on, the toolbar reserves no space and lies on top of the windows. So showing and hiding never moves a window. A window of InkDock that opens keeps clear of the tab, and is not moved later. The number pad keeps clear of the whole toolbar.
- It goes after 4 seconds without use. It stays while something on it is touched, while the slider moves, while a request runs and while the mouse is on it.
- Back with: a short tap on the tab (56 x 56), a swipe of 40 pixels that starts within 20 pixels of the edge, or the mouse stopping at the edge for a quarter of a second.
- **Pen and palm.** GNOME says which device was used last. While that is the pen, and half a second after it, no finger brings the toolbar. The signing box and the sketch pad also report while something is drawn. A touch longer than 0.7 seconds, or one that slides, is a palm. The pen itself has to be held still on the tab for 0.4 seconds.
- Without a pen nearby, a palm that slides in from the very edge can still look like a swipe.
- GNOME 51 facts, measured: `EdgeDragGesture` gives up after 200 ms, too soon for a calm swipe. A touch that begins on an actor and leaves it loses its gesture, so there is no strip for the mouse along the edge. GNOME's own swipes end all others at 16 pixels, so ours claims the touch at 10, and at once on the outermost pixel.

### Version numbers (T33)
- `Cargo.toml` has the version. `scripts/version.sh`, run by `scripts/build.sh`, writes it to the extension's `metadata.json`. GNOME allows only letters, digits, points and spaces there (gjs.guide, checked 2026-12-28), so 0.2.0-beta.1 is written "0.2.0 beta 1". `crates/version.rs` does the same for `--version`.
- What is built after beta 1 is 0.2.0-beta.1.dev in `Cargo.toml`, and "0.2.0 beta 2 dev" for people. By the rules of version numbers that is newer than beta 1 and older than beta 2. 0.2.0-beta.2-dev or 0.2.0-beta.2.1 would be newer than beta 2, so `version.sh` refuses them. "0.2.0 beta 2 test" has 17 characters, and GNOME allows 16. For beta 2 itself, set 0.2.0-beta.2.
- The field `version` belongs to GNOME's website and is left out. `tests/version.test.sh` fails if anything differs.
- `scripts/build.sh` gives the commit to the programs, and `install.sh` adds it to the installed `metadata.json`. It is shown beside the version in the menu, in Settings and by `--version`.
- The menu and Settings compare the file on the disk with what GNOME has loaded: the version, and if that is the same, the commit. Nothing contacts the internet.
- The author is shown as MechEng70. The compiler writes source paths into programs, and with them the name of the home folder. `scripts/build.sh` leaves it out, `install.sh` refuses programs that have it.

### Tests

| Part | Method |
|---|---|
| Toolbar layout, hidden buttons, auto-hide on both edges, palms while drawing, About | Private GNOME session with a virtual finger and mouse. The rules for pen, palm, rows, places and versions are also tested alone, with gjs |
| Lines, colors, eraser, undo, redo | Unit tests in ink-core |
| PNG and SVG | Size, margin, resolution, both backgrounds, and the ink compared between the two |
| Sketch window, copying, saving, closing | Private GNOME session. Another program pastes after the sketch pad has closed |
| Number pad | Private GNOME session with text fields on Wayland and XWayland, and LibreOffice Calc with a profile of its own. Num Lock on and off, stuck keys, focus, places |
| Phase 1 | All existing tests, plus the signing box with a sketch pad and the number pad open |

Private sessions still run one at a time, inside the existing memory limits.

### Risks

| Risk | Response |
|---|---|
| The pen does not send its eraser or side button | The Eraser button does the same |
| XWayland apps do not get the virtual keys | T29 finds out first, then stop |
| The new row makes the toolbar cramped | Pictures from the test session before the user logs out |
| The program has a new kind of window, and phase 1 code takes it for a PDF window | Regression tests for Open With, Add Visual Signature and starting InkDock while a sketch is open |
| LibreOffice in a test session needs too much memory | It runs alone, under the same 8 GB limit |

### Decisions (user, 2026-12-28)

1. The eraser removes whole lines.
2. Side keys from the top: minus, Tab, tall Enter.
3. While the lower screen is off, the number pad opens on the main screen, near the bottom edge.
4. "Sketch" is in the app grid's right-click menu, and there is one logout at the end for both tools.
5. A pasted sketch appears at about the size it was drawn. If an app ignores the size in the file, tell the user and suggest a default.
6. The sketch pad comes with a quick check of the pen's eraser and side button.
7. Copy uses the resolution of the screen. 300 dots per inch is a switch.
8. Resizing never moves ink. The canvas is larger than the window and can be panned.
9. The sketch pad, the signing box and the number pad have a button for the other own screen.
10. Auto-hide is off by default. All buttons are shown by default.
11. The app shows "Copyright (C) 2026 MechEng70" and no other name.
