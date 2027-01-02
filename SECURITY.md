# Security

InkDock is a beta made and maintained by one person. It has a small program that runs as root, it switches cameras and it reads PDF files. Please report problems.

## Supported versions

Only the newest beta gets fixes. The first public beta is 0.2.0 beta 1.

| Version        | Fixed              |
| -------------- | ------------------ |
| Newest beta    | Yes, when possible |
| Anything older | No. Update first   |

Tested only on one ASUS UX8402VV with Fedora 45 and GNOME 51, and in part in a virtual machine.

## Report a problem in private

**Do not open a public issue for a security problem.**

1. Open the repository's **Security** tab, then **Advisories**.
2. Choose **Report a vulnerability**.

This needs a GitHub account. It is the only way to report in private.

Say which version (`~/.local/bin/inkdock --version`), what an attacker needs, what they get, and the steps.

## What to expect

This is a spare-time project. There is no promised reply time, fix time or reward. I will try to answer, fix what I can, and say in the release notes what was fixed. If you plan to publish your finding, please tell me first and give me a fair chance to fix it.

## In scope

- The root helper, its polkit policy and the udev rule, for example any way to make them do more than switch the lower screen and USB cameras.
- `install.sh` and `uninstall.sh`, including the root commands they print.
- "Off" shown while a camera or microphone can still be used by your programs, beyond the limits below.
- The PDF window: a crafted PDF that runs code, writes where it should not, or changes or replaces the original file.
- Signature or sketch data ending up in a file, log, clipboard history or memory dump without you asking.
- The D-Bus service and the GNOME extension, for example another user or a sandboxed app controlling them.

Bugs in GNOME, Poppler, qpdf or the kernel should go to those projects. Tell us too if InkDock makes them worse.

## Known limits, accepted for the beta

You do not need to report these.

- If you log out with the camera off, it stays off for the next person until a restart. This is on purpose.
- Cameras work from boot until InkDock has turned them off again after login (about 3 seconds after login on the test laptop), even if you left them off.
- Any program running as you can turn the cameras and the lower screen on or off without a password, and can add or remove the file the camera rule looks for.
- A program running as root can open a newly plugged-in camera for a few milliseconds, even with the camera rule.
- Without the camera rule, a camera plugged in while off can be used for about a quarter of a second.
- A camera plugged in after a crash works until InkDock has restarted.
- Cameras that are not USB cameras, such as virtual ones, cannot be switched off. InkDock says so.
- Cameras that are not USB video devices keep working too, even if a program can take pictures with them. An example is a photo camera connected by USB in picture transfer mode (PTP).
- Mic off mutes every microphone in the sound server. A program running as you can unmute it or go around it.
- Before you run the sudo commands that `install.sh` prints, a harmful program running as you could swap the files they copy. Root would then own the swapped file.
- InkDock is a convenient switch, not protection against harmful software. A program running as you can also stop InkDock and show a false "Off".
- PDFs are opened without a sandbox, with the rights of the user. A bad PDF can freeze or close the app.
- A copied sketch stays on the clipboard.
- The helper does not check whether the ASUS screen driver is the one that comes with the kernel.
- After a crash, the system journal can hold the path of the open PDF. Check crash reports before you share them.

## Not yet checked

- A UX8402VV with SELinux or Secure Boot on has not been tested. With Secure Boot on, Linux is expected not to let the helper ask the firmware for the screen's state. The helper then refuses to switch the lower screen. One start of the test laptop with the kernel locked down in the way that Secure Boot does it (`lockdown=integrity`) behaved like that, and the camera switch worked.
- A new Fedora 45 in a virtual machine, with SELinux and Secure Boot on but without the ASUS hardware, was tried once. SELinux blocked nothing of InkDock's, and the helper refused a login over SSH. The machine had no camera, so the camera switch and the camera rule have not been tested with SELinux on.
- No independent person has reviewed the code. The scanners say little about the Rust code: Semgrep covers it only partly, and Snyk Code did not notice a planted mistake. `cargo audit` only looks for known problems in the Rust libraries. No scanner here checks the C and C++ libraries from Fedora.

## Reviews are welcome

**No independent person has reviewed InkDock's security.** It was reviewed with AI tools and scanners. That does not count as an independent review.

The best place to start is the program that runs as root. It is small and uses only Rust's standard library:

- `crates/helper`: the program
- `data/org.inkdock.policy`: who may run it
- `data/60-inkdock-camera.rules`: the optional rule for new cameras
- `crates/service/src/camera.rs` and `screen.rs`: what calls it

Send what you find through the private form. If you looked and found nothing, an ordinary issue that says what you checked is just as useful.

## What to leave out of a report

- **Never attach a signed document, a picture of your signature, or a sketch with personal content.** Make a test PDF with made-up content.
- No passwords, serial numbers, or personal file or folder names. Replace your home folder with `~`.
- Do not attach files from `~/.local/state/inkdock`. They can contain monitor serial numbers and audio device names.
