# Changelog

The middle number goes up for new features, the last one for fixes. A beta is a
version that still needs testing. 1.0.0 will be the first version that is not a
beta.

## 0.2.0-beta.2

New:

- The toolbar can be on the main screen, so InkDock works on laptops without a
  lower screen. There it is on the main screen by itself, and Brightness changes
  that screen. With a lower screen, choose it in Settings, Toolbar on. On the main
  screen the toolbar hides by itself at first and leaves a tab at the edge. Tried
  only on a private test desktop.
- `install.sh` no longer stops on a laptop without an ASUS lower screen. It gives a
  note. An ASUS with a lower screen that InkDock does not know still needs
  `--untested-hardware`.
- Markup: write with the pen over everything on the main screen, for slides and
  calls. It has six colors and your own, three widths, a highlighter, an eraser,
  Undo, Redo, Clear, Pause and Save picture. Start it in the menu of the top bar
  icon, or choose its button for the toolbar in Settings. Escape ends it. Then a
  small button, "Bring back", returns the ink for five seconds, or until you tap
  anywhere else. For GNOME 51 only.
- Markup on another screen, such as a projector: choose it in a small picture of
  your screens, and write on a live copy of it on the main screen. The ink shows
  on both. Zoom the copy with two fingers or the buttons.
- Zoom in the sketch pad, from 10 to 400 percent: pinch with two fingers, use the
  new buttons, Ctrl with the mouse wheel, or Ctrl with plus, minus and 0.
- Show all in the sketch pad, in place of Center: the whole drawing fits into the
  window. A second tap goes back to where you were.
- In the sketch pad, a tap on an arrow at the edge goes to the nearest ink there.
- Your own colors in the sketch pad, Markup and the PDF window, up to eight, the
  same in all. Each keeps its place. "Add color" adds one: the sketch pad has a color picker,
  Markup has 23 more colors to choose from. Hold a color to change or delete it.
  The right mouse button and the menu key do the same.
- Settings: the color and width that Markup, the sketch pad and the pen for PDFs
  start with.
- PDF window: a pen and a highlighter to write on drawings and other PDFs. The pen
  has six colors, your own, and three widths. The highlighter has light colors, your
  own, and two widths, and is always below the pen. Each keeps what you chose until the
  window closes.
- PDF window: Redo, and Clear page, which removes your marks from one page and
  never what the file had. Undo brings them back. Erase also takes a signature.
- A copy with only lines is called `name-redline.pdf`. With a signature it is
  `name-signed.pdf`, as before. Marks can't be changed any more after you save and
  close the window.
- Themes for the toolbar, the number pad and Markup: Glass dark, Dark, Light,
  Raised dark, Raised light, Outline with see-through buttons, and Custom. A
  change shows at once. With GNOME's high contrast setting they are plain, with
  clear borders.
- For Custom, choose the colors, the height, the roundness and how much shows
  through the background, up to no background at all. Then the background color
  has no use and is gray in Settings, but it is kept. The buttons are always
  solid. What stands among them, such as the brightness, has their color too. The
  words are black or white, whichever is easier to read.
- In Outline and Custom, what is open or chosen has the colors the other way
  round, so it stands out with every color. On and Off stay apart from the other
  buttons too, also if those are green or red.
- Settings shows a small picture of the toolbar. Drag a button to another place
  with a finger, the pen or the mouse, or tap it and use the arrows. A place can
  stay empty. "Reset to default" also resets the places.
- Number pad: larger numbers on the keys, and a number pad that is 20 percent
  larger if there is room.
- The microphone key, often Fn+F9, can mute all microphones, like the Mic button.
  Off at first: Settings, "Microphone key mutes all microphones". If InkDock is not
  running, and on the lock screen, the key does what GNOME makes it do.

Changed:

- The button and the menu entry for PDFs are called PDF, with a page and a small
  pen as the icon. Before, they were Sign and Add Visual Signature. The button
  keeps its place, and stays hidden if you hid it.
- The button for PDFs opens the PDF window with no tool chosen. Before, it started
  a signature at once. Choose Signature, Pen or Highlighter in the window.
- The buttons of the PDF window are pictures, and all fit a narrow window. The name
  shows when you point at one or hold it with a finger.
- "Lower screen" in the PDF window is gone. Move the window to the lower screen to
  write there.
- Logging out with marks in a PDF that are not saved asks first.
- InkDock changes the brightness of a lower screen only on the UX8402VV. On another
  ASUS with a lower screen there is no Brightness slider, and the menu says why.
- `scripts/screen-power-test.sh` stops on every laptop but the UX8402VV before it
  changes anything.
- The version has the commit it was built from beside it, in the menu, in Settings
  and in `inkdock --version`. The message that an update waits for a login also
  comes if only the commit is another one.
- The toolbar and the number pad have a new look, Glass dark: the wallpaper shows
  through their background, the buttons stay solid. To get the old look back,
  open Settings and set Theme to Dark. If you already chose a theme, you keep it.
- Brightness on the toolbar is one line, a small sun and the slider, so there is
  room for more buttons. If there are more, all of them get a little lower.
- Buttons that are working have brighter words, so that they are easier to read.
- Turning the microphone on always turns on the one in use, also if GNOME had muted
  it. Others that were muted before stay muted.
- Send in the sketch pad is now called Copy, because that is what it does. Ctrl+C
  does the same.
- Check pen and Reset size are behind the new button More in the sketch pad.
- The README is one page. The long help has pages of its own in `docs/`.
- `scripts/build.sh` compiles fewer parts at the same time if memory is short. A
  clean build needs about 3 GB of free memory.
- A picture of a very large sketch has less detail, so that it does not need too
  much memory. InkDock says so. SVG keeps everything.

Fixed:

- With ink only in far corners, the sketch pad could show an empty page and no way
  to the ink.
- After a mistake inside InkDock a button could stay dead until the next login. Now
  there is a notice, and the next tap works.
- On a PDF page whose content was cut off, a signature could be missing in the
  saved copy without a message.
- In the signing window, Draw, Erase and the other buttons at the bottom often
  needed two or three taps. A tap that slid a little moved the window instead, and
  with the pen or the mouse the next tap was lost too.
- The toolbar stayed away from the lower screen if that was turned on, or InkDock
  started, while a program filled the main screen, for example during slides.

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
