# What works where, and what was tested

Back to the [README](../README.md).

InkDock was tested on one laptop only: an ASUS Zenbook Pro 14 Duo OLED UX8402VV with Fedora 45, GNOME 51 and Wayland. A part of it was also tried in a virtual machine, without the ASUS hardware. **Laptops with one screen were only tested on a simulated one.** Anything else is untested.

|                                         | UX8402VV, Secure Boot off                                     | UX8402VV, Secure Boot on     | A laptop without a lower screen            | Another ASUS with a lower screen   |
| --------------------------------------- | ------------------------------------------------------------- | ---------------------------- | ------------------------------------------ | ---------------------------------- |
|                                         | **Tested**                                                    | Expected, **not tested**     | **Only on a private test desktop**         | **Not tested,** at your own risk   |
| Toolbar                                 | On the lower screen, or on the main screen if you choose that | The same                     | On the main screen                         | On the main screen                 |
| Auto-hide                               | Yours to turn on. On the main screen it is on at first        | The same                     | On at first                                | On at first                        |
| PDF window and sketch pad               | Yes                                                           | Yes                          | On the main screen                         | On the main screen                 |
| Number pad                              | Yes                                                           | Yes                          | On the main screen                         | On the main screen                 |
| Markup                                  | By hand only in part                                          | Yes                          | Its buttons are on the main screen         | Expected, as on the left           |
| Camera and microphone                   | Yes                                                           | Yes                          | Expected                                   | Expected                           |
| Brightness                              | Of the lower screen                                           | Of the lower screen          | Of the main screen, if GNOME can change it | No. Use GNOME's own menu           |
| Each pen on its own screen              | Yes                                                           | Yes                          | Left to GNOME                              | Left to GNOME                      |
| Screen button and Super+F8              | Yes                                                           | No button. Super+F8 says why | No, there is nothing to switch             | No button. Super+F8 says why       |
| **Turning the lower screen off and on** | **Yes**                                                       | **No**                       | -                                          | **No**                             |
| Installing                              | `./install.sh`                                                | `./install.sh`               | `./install.sh`                             | `./install.sh --untested-hardware` |

- **Only on a private test desktop** means a GNOME without a real screen, made for tests. No real laptop without a lower screen has run InkDock yet. A finger, a pen, the camera, GNOME's brightness and a real dock were only imitated. If you try it, please send a laptop report, also if everything works.
- The toolbar on the main screen of the UX8402VV was tried on that test desktop only as well.
- If another ASUS has exactly the same lower panel as the UX8402VV, the toolbar is on that one, as on the UX8402VV. There is still no Screen button and no Brightness.
- On another ASUS with a lower screen that Linux shows as a ScreenPad, or with the same panel, InkDock never changes the brightness of any screen. Super+F4 and Super+F5 say why, and so does the menu. GNOME can take the light of the lower screen for that of the main one, so InkDock leaves both alone. The brightness in GNOME's own menu is not InkDock's and works as before.
- The table is for Fedora 45 with GNOME 51 and Linux 7.3.4 or newer.
- Where turning the lower screen off and on says No, InkDock never touches the screen's power. See [Why is there no Screen button?](get-it-back.md#why-is-there-no-screen-button)
- Secure Boot is on in many laptops. Check with `mokutil --sb-state`. Do not turn it off just for InkDock.

## Not tested

- **Any laptop but the UX8402VV.** On another one InkDock never switches an ASUS lower screen or changes its brightness, and the toolbar is on the main screen, unless the lower panel is the same. That was tried only on a private test desktop. See the table.
- **Secure Boot itself.** The table says what is expected. One start of the test laptop with the kernel locked down in the way that Secure Boot does it (`lockdown=integrity`) went as the table says: no Screen button, the reason in the menu, and Super+F8 only explained. Camera, microphone, brightness, both pens, signing, sketch pad and number pad worked. That was this one laptop, and Secure Boot was off.
- **A UX8402VV with Secure Boot and SELinux on.** Fedora normally comes with both on. The test laptop has both off. If you try it, please send a laptop report, also if everything works.
- **The camera switch and the microphone switch with SELinux on.** The virtual machine below had no camera and no sound card.
- **Other Linux systems, and other versions of Fedora or GNOME.** `install.sh` stops on any GNOME but 51. On another Linux or another version of Fedora it only gives a note.
- **Adobe Acrobat.** Saved PDFs were not opened in it. What you draw looks the same in the programs that were tested: Poppler, which GNOME's PDF viewer uses, Ghostscript, Firefox and Chrome.

**What was tried in a virtual machine:** a new Fedora 45 with Secure Boot and SELinux on, but without the ASUS hardware. Building, installing with `--untested-hardware`, the menu, signing, the sketch pad, the number pad and uninstalling worked. SELinux blocked nothing of InkDock's. The helper refused to switch the screen there, and refused a login over SSH. This says nothing about the toolbar, the lower screen or the pens.

## Known gaps in this beta

Small things you may notice. Corrections are planned for a later beta.

- **The toolbar does not say why the Screen button is missing.** The reason is in the menu of the top bar icon, and in `~/.local/bin/inkdock status`. On a UX8402VV, Settings may still list a switch for the Screen button. It has no effect there.
- **The menu and "Copy version info" do not show that you installed with `--untested-hardware`.** Please say so in your report. `inkdock status` does show it.
- **`install.sh` asks about crossed pens again at every update,** also if you said no before.
- **Installing or updating replaces a changed Super+F8 command.** If you edited the command of InkDock's own shortcut, note it down first.
- **After a crash of the PDF window, the system journal can hold the name and folder of the open PDF.** It stays on your computer. Read logs before you share them.
- **The PDF window does not react while it draws a heavy page again,** such as a large scan after you zoom. On the test laptop that took most of a second.
- **In some network folders a copy without a signature is called `-signed`,** not `-redline`. The message after saving has the real name.
- **A password window can stay open** after InkDock has given up waiting for it. This should be rare. Choose Cancel.
- **Now and then, the question when you close a sketch may miss a click.** Click again. Your sketch stays until you choose Close.
- **No Brightness on another ASUS with a lower screen,** not for the main screen either. InkDock changes the brightness of a lower screen only on the UX8402VV. Use GNOME's own menu for the main screen.
- **InkDock does not notice a replaced ASUS driver.** It was tested only with the `asus_wmi` driver that comes with the kernel. If you installed another one, do not use the Screen button.
