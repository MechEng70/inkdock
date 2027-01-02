# What InkDock does

Back to the [README](../README.md).

- **Toolbar** on the lower screen, or on the main screen of a laptop that has only one: PDF, Sketch, Number pad, Camera, Mic, Brightness and Screen, and Markup if you choose it. In Settings, choose its theme (glass dark, which is the usual one, dark, light, either with raised buttons, outline, or one with your own colors and a background that can be see-through or not there at all), which of them it shows and where each one sits, its side, and whether it hides by itself. On the lower screen hiding is off until you turn it on. A hidden toolbar comes back with a tap on its tab, a swipe from the edge, or the mouse at the edge.
- **Icon** in the top bar, with a menu. It works even if InkDock is turned off or its service has stopped.
- **PDF window:** sign, redline and highlight a PDF with the pen, all in one window. It saves one new file and never changes the original. See [The PDF window](#the-pdf-window).
- **Sketch pad:** draw on the lower screen with the pen, then tap Copy and paste with Ctrl+V. Save writes a PNG or SVG where you choose. Nothing is saved unless you ask. Four colors are always there, and beside them is room for eight of your own: Add color opens a color picker, holding a color lets you change or delete it. Resizing never moves the drawing. Pan with two fingers or the Pan button, and zoom from 10 to 400 percent by pinching, with the buttons or with Ctrl and the mouse wheel. Show all fits the whole drawing into the window. A button moves it to the main screen and back. More has Check pen, which shows whether your pen's eraser and side button work, and Reset size. Without the toolbar, right-click InkDock in the app grid and choose Sketch.
- **Markup:** write with the pen over everything on the main screen, such as slides. The buttons are on the lower screen, or on the main screen if there is no lower one, as large as the keys of the number pad: six colors, your own colors, three widths, highlighter, eraser, Undo, Redo, Clear, Pause and Save picture. Start it from the menu of the top bar icon. The toolbar gets a button for it if you choose that in Settings. Escape ends it. See [Markup: good to know](markup.md).
- **Number pad:** types into the program you are using, without taking the keyboard from it. It has the toolbar's theme. Move it by its bar. A button puts it on the other screen. Settings can put 7 8 9 on top, make the numbers larger, and make the whole number pad 20 percent larger.
- **Keys:** Super+F8 turns the lower screen on or off, also while InkDock is turned off. Where InkDock can't switch the screen, it says why instead. Super+F4 and Super+F5 change its brightness, on the UX8402VV only. They do not work on the lock screen.
- **Microphone key,** often Fn+F9: it can mute all microphones at once, like the Mic button. Turn it on in Settings, Keys: it is off at first. On the lock screen, and while InkDock is not running, the key does what GNOME makes it do, and that can turn on the microphone in use. The light on the key only knows the built-in microphone: if another program mutes just that one, the light says muted while a USB microphone is live. InkDock's button is right then.

## The PDF window

Tap PDF on the toolbar and open a file, or use Open With. Then choose a tool at the bottom:

- **Signature:** click where it goes, and sign with the pen.
- **Pen:** six colors and your own, and three widths. Red and thin at first. Settings have the color and width it starts with.
- **Highlighter:** light colors and your own, and two widths, for small and for large text. It is see-through, and always below the pen. Black text below it gets lighter: under yellow it turns dark olive.
- **Erase** takes whole lines and whole signatures. **Clear page** takes all your marks from the page in view. **Undo** and **Redo** work for everything.
- **Save a copy** writes one new file beside the original: `name-signed.pdf` with a signature, `name-redline.pdf` without one.

Good to know:

- **After you save and close the window, the marks in the copy can't be changed any more.** Until then you can go on and save again. That makes one more file.
- Closing the window or logging out with marks that are not saved asks first.
- To write on the lower screen, move the window there.
- **Marks that another program added stay as they are,** such as clouds, lines and text on a drawing. Erase and Clear page never take them. A few programs save such a mark without its own look. Then every PDF program draws it in its own way: InkDock shows a cloud as a plain box, and Chrome may not show it at all. That is the same in the original.
- If your ink covers form fields, the app asks first. In the copy those fields can stop being fillable.
- Saving a copy of a digitally signed PDF breaks that digital signature, and the app warns you.

## On the main screen

- The toolbar hides by itself there, and leaves a small tab at the edge. Tap the tab, swipe from the edge, or stop the mouse there. Your windows never move. You can turn auto-hide off in Settings. Then windows keep clear of the toolbar.
- It fits between the top bar and a dock. With a dock on the same side it is beside the dock. A swipe then starts beside the dock too.
- Over a fullscreen window there is no tab, and swipes do nothing.
- With several monitors it is on the screen of the laptop. If that is off, it is on the primary one.
- Its buttons are at least 9 mm in size, if the screen says how large it is.
- While Markup shows a copy of another screen, the toolbar is under the copy, like the top bar. Pause brings it back. Escape and End always work. It is never in a picture that Markup saves, and neither is the number pad.
- On a laptop with the lower screen, choose it in Settings, Toolbar on. Screen then also turns the lower screen back on. Brightness stays the one of the lower screen.

## PDFs and sketches: good to know

- **PDFs are opened without a sandbox.** They are read by the Poppler and qpdf libraries, with the same rights as your other programs. Keep your system updated, and do not open PDFs from people you do not trust in InkDock.
- **One bad PDF can freeze or close every InkDock window.** Save an open sketch or signature first.
- **A saved copy keeps everything the original had,** such as author names, attachments and hidden content.
- **A copied sketch stays on the clipboard** until you copy something else, also after you close InkDock. Clipboard history tools may keep it longer.

## Turn InkDock off

Use the icon's menu, or `~/.local/bin/inkdock off` and `on`. Off stays off after a restart. A dark lower screen is turned on first.

If the camera is off you are asked what to do in the menu. Left off, it comes back when you restart the computer, because InkDock is no longer there to turn it off again. The command `inkdock off` does not ask.

## Pictures

Taken in a test session with made-up content. Where a picture shows more than one screen, each has its name above it. The toolbar is on the lower screen, except in the last picture. All pictures show the usual theme, Glass dark. The Markup button is there only if you choose it in Settings.

![Two screens. Main screen: InkDock's open menu at the top right. Lower screen: the toolbar at the left edge](images/toolbar-and-menu.png)

![Two screens. Main screen: a sample PDF with a red line and a highlighter. Lower screen: the toolbar at the left edge, and the signing box with a scribble](images/signing.png)

![Two screens. Main screen: a slide with thin red notes and a yellow highlighter line. Lower screen: the toolbar at the left edge, and the buttons of Markup](images/markup.png)

With a projector or another monitor, the main screen shows a live copy to write on:

![Three screens. External screen: a slide with thin red notes and a yellow highlighter line. Main screen: a copy of it in a blue frame, with the same notes. Lower screen: the toolbar and the buttons of Markup, with a column for the zoom](images/markup-screen.png)

![The sketch pad on the lower screen, with a drawing of a house and a tree in black, orange and teal. Above it Show all and the zoom buttons, at the right the colors and Copy](images/sketch-pad.png)

![The toolbar and the number pad on the lower screen](images/number-pad.png)

![The settings: the screen and side of the toolbar, its theme, auto-hide, and a small picture of the toolbar where you choose the place of each button](images/settings.png)

On a laptop without a lower screen, the toolbar is on the main screen. Here it has just come out of the left edge. The bar at the bottom stands for a dock.

![A main screen with InkDock's toolbar at the left edge, without the Screen button](images/main-screen.png)
