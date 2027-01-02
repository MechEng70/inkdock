#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests install.sh and uninstall.sh in a sandbox. The real home is hidden and
# settings go to a file, so the real desktop cannot change.
set -u
if [ "${INKDOCK_SANDBOX:-}" != 1 ]; then
  command -v bwrap >/dev/null || {
    echo "FAIL  bwrap is missing, refusing to run without a sandbox"
    exit 1
  }
  here=$(cd "$(dirname "$0")/.." && pwd)
  [ "${INKDOCK_LIMITED:-}" = 1 ] || exec "$here/scripts/limited.sh" "$here/tests/install.test.sh"
  # check.sh has built them already.
  programs=${INKDOCK_PROGRAMS:-$here/target/debug}
  [ -n "${INKDOCK_PROGRAMS:-}" ] ||
    (cd "$here" && cargo build --quiet --locked -p service -p helper -p sign-app) || exit 1
  system=$(mktemp -d)
  trap 'rm -rf "$system"' EXIT
  echo 7.3.11-300.fc45.x86_64 >"$system/linux"
  printf 'ID=fedora\nVERSION_ID=45\n' >"$system/fedora"
  bwrap --ro-bind / / --dev /dev --proc /proc \
    --bind "$system/linux" /proc/sys/kernel/osrelease \
    --bind "$system/fedora" /usr/lib/os-release \
    --tmpfs /home --tmpfs /tmp --tmpfs /run --dir /tmp/home --dir /tmp/repo \
    --ro-bind "$here/install.sh" /tmp/repo/install.sh \
    --ro-bind "$here/uninstall.sh" /tmp/repo/uninstall.sh \
    --ro-bind "$here/extension" /tmp/repo/extension \
    --ro-bind "$here/data" /tmp/repo/data \
    --ro-bind "$here/docs" /tmp/repo/docs \
    --ro-bind "$programs/inkdock" /tmp/repo/target/release/inkdock \
    --ro-bind "$programs/inkdock-sign" /tmp/repo/target/release/inkdock-sign \
    --ro-bind "$programs/inkdock-helper" /tmp/repo/target/release/inkdock-helper \
    --tmpfs /sys --tmpfs /usr/local --tmpfs /etc/udev/rules.d \
    --ro-bind "$here/tests/install.test.sh" /tmp/test.sh \
    --ro-bind "$here/tests/service/systemctl" /usr/bin/systemctl \
    --unshare-all --die-with-parent --clearenv \
    --setenv XDG_RUNTIME_DIR /tmp --setenv PATH /tmp/bin:/usr/bin --setenv HOME /tmp/home --setenv INKDOCK_SANDBOX 1 \
    --setenv GSETTINGS_BACKEND keyfile bash /tmp/test.sh
  exit
fi

failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
list() { gsettings get org.gnome.shell enabled-extensions; }
folder=$HOME/.local/share/gnome-shell/extensions/inkdock@inkdock.org
backup=$HOME/.local/state/inkdock/enabled-extensions.backup

mkdir /tmp/bin
printf '#!/bin/bash\necho "$*" >>/tmp/sudo.log\n' >/tmp/bin/sudo
# The tested laptop. In the sandbox root's files seem to belong to nobody.
board=/sys/class/dmi/id/board_name
mkdir -p "${board%/*}"
echo UX8402VV >"$board"
echo 'GNOME Shell 51.2' >/tmp/gnome
echo 1000 >/tmp/uid
: >/tmp/folders
echo 1000 >/tmp/gid
cat >/tmp/bin/gnome-shell <<'F'
#!/bin/bash
cat /tmp/gnome
F
cat >/tmp/bin/id <<'F'
#!/bin/bash
case "$*" in
-u) exec cat /tmp/uid ;;
-g) exec echo 1000 ;;
-un | -gn) exec echo me ;;
esac
exec /usr/bin/id "$@"
F
# Who is in which group, and which file has an access control list.
echo 'me:x:1000:' >/tmp/group
echo 'me:x:1000:1000::/tmp/home:/bin/bash' >/tmp/passwd
: >/tmp/acl
cat >/tmp/bin/getent <<'F'
#!/bin/bash
exec cat "/tmp/$1"
F
cat >/tmp/bin/ls <<'F'
#!/bin/bash
[ "$1 $2" = '-ld --' ] || exec /usr/bin/ls "$@"
[ -e /tmp/no-ls ] && exit 1
grep -qxF "$3" /tmp/acl && echo 'drwxrwxr-x+ 1 me me' || echo 'drwxrwxr-x. 1 me me'
F
cat >/tmp/bin/stat <<'F'
#!/bin/bash
# stat -c '%u %a' <folder>, or %g for its group.
[ "$2" = %g ] && exec cat /tmp/gid
sed -n "s#^$3 ##p" /tmp/folders | grep . || echo 0 755
F
chmod +x /tmp/bin/*
keys=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings
old=org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$keys/custom0/
gsettings set "$old" binding '<Super>F8'
gsettings set "$old" command '/usr/bin/screenpad toggle'
gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "['$keys/custom0/']"
program=$HOME/.local/bin/inkdock
unit=$HOME/.config/systemd/user/inkdock.service

share=$HOME/.local/share
entry=$share/applications/org.inkdock.Sign.desktop
icon=$share/icons/hicolor/scalable/apps/org.inkdock.Sign.svg
wants=$HOME/.config/systemd/user/graphical-session.target.wants/inkdock.service
pen=org.gnome.desktop.peripherals.tablet:/org/gnome/desktop/peripherals/tablets/04f3
app() { gio mime application/pdf; }
default() { app | sed -n '1s/.*: //p'; }
# The user's own PDF app, chosen as the default.
mkdir -p "$share/applications" "$HOME/.config"
printf '[Desktop Entry]\nType=Application\nName=Mine\nExec=true %%f\nMimeType=application/pdf;\n' \
  >"$share/applications/mine.desktop"
update-desktop-database "$share/applications"
without_choice=$(default)
printf '[Default Applications]\napplication/pdf=mine.desktop\n' >"$HOME/.config/mimeapps.list"
cp "$HOME/.config/mimeapps.list" /tmp/mimeapps.before

gsettings set org.gnome.shell enabled-extensions "['one@a', 'two@b']"
mv /tmp/repo/target/release /tmp/repo/target/good
mkdir /tmp/repo/target/release
cp /tmp/repo/target/good/* /tmp/repo/target/release/
echo "$HOME/src/main.rs" >>/tmp/repo/target/release/inkdock
bash /tmp/repo/install.sh >/tmp/out
check "refuses programs with a home folder in them" "1 0" "$? $(find "$HOME/.local/bin" 2>/dev/null | wc -l)"
rm -r /tmp/repo/target/release
mv /tmp/repo/target/good /tmp/repo/target/release
files() { find "$HOME" /usr/local /etc/udev/rules.d ! -type d | sort; }
files >/tmp/before

# Whatever stops it, nothing has changed. That comes before "Not built yet" too.
choice=$HOME/.config/inkdock/untested-hardware
now() {
  files
  cat "$HOME/.config/glib-2.0/settings/keyfile" /tmp/systemctl.log 2>/dev/null
}
stops() { # stops <what> <words in the message> [argument ...]
  local what=$1 words=$2 before code
  shift 2
  before=$(now)
  mv /tmp/repo/target /tmp/repo/not-built
  bash /tmp/repo/install.sh "$@" >/tmp/out 2>&1
  code=$?
  mv /tmp/repo/not-built /tmp/repo/target
  check "stops: $what" "1 1" "$code $(grep -cF "$words" /tmp/out)"
  check "and changes nothing" same "$([ "$before" = "$(now)" ] && echo same)"
}
allowed=--untested-hardware
stops "an unknown word" "Usage: ./install.sh" --force
stops "two words" "Usage: ./install.sh" $allowed $allowed
echo 0 >/tmp/uid
stops "as root" "Run this without sudo." $allowed
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "uninstall as root stops too" "1 1" "$? $(grep -c 'Run this without sudo' /tmp/out)"
echo 1000 >/tmp/uid
mkdir /tmp/few
ln -s /usr/bin/* /tmp/few/
rm /tmp/few/{gsettings,python3}
PATH=/tmp/bin:/tmp/few stops "missing programs" "missing: gsettings python3." $allowed
# Another desktop, as the terminal says it, or the login if the terminal does not.
for desktop in KDE COSMIC sway X-Cinnamon XGNOME Budgie:GNOME GNOME-Flashback:GNOME GNOME-Classic; do
  XDG_CURRENT_DESKTOP=$desktop stops "$desktop" "InkDock works only on GNOME, and you are logged in to $desktop." $allowed
  echo "XDG_CURRENT_DESKTOP=$desktop" >/tmp/user-environment
  stops "$desktop, from a text console" "InkDock works only on GNOME, and you are logged in to $desktop." $allowed
done
echo "XDG_CURRENT_DESKTOP=KDE" >/tmp/user-environment
echo another >"$board"
for desktop in GNOME ubuntu:GNOME GNOME-Classic:GNOME; do
  XDG_CURRENT_DESKTOP=$desktop stops "goes past $desktop, to the laptop" "To try anyway: ./install.sh --untested-hardware"
done
rm /tmp/user-environment
stops "goes past no desktop, to the laptop" "To try anyway: ./install.sh --untested-hardware"
echo UX8402VV >"$board"
# A link here, as developers make, would lead into other files.
for link in "$folder" "$folder/schemas" "$folder/icons" "$folder/metadata.json"; do
  mkdir -p "${link%/*}"
  ln -s /tmp/repo/extension "$link"
  stops "the link ${link#"$HOME/"}" "InkDock can't install its toolbar through a link: $link" $allowed
  rm "$link"
done
rm -r "$folder"
touch /run/ostree-booted
stops "an image-based Fedora" "does not work on Silverblue" $allowed
rm /run/ostree-booted
for v in 'GNOME Shell 50.4' 'GNOME Shell 52.0' 'GNOME Shell 510.1' ''; do
  echo "$v" >/tmp/gnome
  stops "'$v'" "InkDock needs GNOME 51." $allowed
done
echo 'GNOME Shell 51.2' >/tmp/gnome
linux=/proc/sys/kernel/osrelease
for v in 7.3.3-200.fc45.x86_64 7.2.40 6.12.117 7.3 7.4-rc1 nonsense ''; do
  echo "$v" >"$linux"
  stops "Linux '$v'" "InkDock needs Linux 7.3.4 or newer." $allowed
done
for v in 7.3.4 7.3.11-300.fc45.x86_64 7.4.0-0.rc1 7.10.0 8.0.0; do
  echo "$v" >"$linux"
  echo another >"$board"
  stops "goes past Linux $v, to the laptop" "To try anyway: ./install.sh --untested-hardware"
done
echo 7.3.11-300.fc45.x86_64 >"$linux"
rm "$board"
stops "an unknown laptop" "InkDock knows only the lower screen of the ASUS UX8402VV."

# Another computer may have a lower screen that must not be touched. Only where
# there surely is none is the option not needed.
dmi=${board%/*}
driver=/sys/bus/platform/devices/asus-nb-wmi
again="To try anyway: ./install.sh --untested-hardware"
echo another >"$board"
for vendor in '' ' ' '  - ' $'\n'; do
  echo "$vendor" >"$dmi/sys_vendor"
  stops "a maker without a name: $(printf %q "$vendor")" "$again"
done
rm "$dmi/sys_vendor"
echo LENOVO >"$dmi/board_vendor"
stops "a maker that can't be read" "$again"
mkdir "$dmi/sys_vendor"
stops "a maker that is no file" "$again"
rmdir "$dmi/sys_vendor"
for vendor in 'ASUSTeK COMPUTER INC.' asus 'System by Asus'; do
  echo "$vendor" >"$dmi/sys_vendor"
  stops "$vendor without its driver" "$again"
  echo 'System manufacturer' >"$dmi/sys_vendor"
  echo "$vendor" >"$dmi/board_vendor"
  stops "a board by $vendor without its driver" "$again"
  echo LENOVO >"$dmi/board_vendor"
done
mkdir -p "$driver"
for maker in 'ASUSTeK COMPUTER INC.' LENOVO; do
  echo "$maker" >"$dmi/sys_vendor"
  for device in backlight/asus_screenpad backlight/other_screenpad2 leds/asus::screenpad; do
    mkdir -p "/sys/class/$device"
    stops "$maker with $device" "$again"
    rmdir "/sys/class/$device"
    ln -s /nowhere "/sys/class/$device"
    stops "$maker with $device as a broken link" "$again"
    rm "/sys/class/$device"
  done
  mkdir -p /sys/class/backlight/intel_backlight
done
echo UX8402VV2 >"$board"
mkdir /sys/class/backlight/asus_screenpad
stops "a name that is only like the tested one" "$again"
rmdir /sys/class/backlight/asus_screenpad

# Everything else it checks still counts.
echo 7.3.3 >"$linux"
stops "an old Linux without a lower screen too" "InkDock needs Linux 7.3.4 or newer."
echo 7.3.11-300.fc45.x86_64 >"$linux"
rm "$board"

# Nothing to switch, so a note is enough, and no keys are taken for it.
hotkeys() { gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings; }
without() { # without <what>
  local keys
  keys=$(hotkeys)
  bash /tmp/repo/install.sh >/tmp/out
  check "$1: installs with a note" "0 1 0" \
    "$? $(grep -c 'Linux shows no ASUS lower screen on this computer, so the toolbar is on the main screen' /tmp/out) $(grep -c 'will not switch\|Switching the lower screen' /tmp/out)"
  check "$1: no choice is stored" no "$([ -e "$choice" ] && echo yes || echo no)"
  check "$1: the keys stay the user's" "$keys" "$(hotkeys)"
  check "$1: the cameras still need the helper" 1 "$(grep -c '^Switching the cameras needs root' /tmp/out)"
  bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
  check "$1: and uninstalls" "0 no $keys" "$? $([ -e "$program" ] && echo yes || echo no) $(hotkeys)"
  check "$1: without a word about a lower screen" 0 "$(grep -c 'lower screen could not' /tmp/out)"
  rm -r "$HOME/.local/state/inkdock"
}
echo LENOVO >"$dmi/sys_vendor"
rm -r "$driver"
without "another maker"
rm "$dmi/board_vendor"
stops "a board whose maker can't be read" "$again"
echo ' ' >"$dmi/board_vendor"
stops "a board whose maker has no name" "$again"
echo LENOVO >"$dmi/board_vendor"
echo 'ASUSTeK COMPUTER INC.' >"$dmi/sys_vendor"
mkdir -p "$driver"
without "an ASUS without a lower screen"
# Options of the shell that come from outside must not hide the device.
mkdir -p /sys/class/backlight/other_screenpad2
for option in SHELLOPTS=noglob BASHOPTS=failglob; do
  env "$option" bash /tmp/repo/install.sh >/tmp/out 2>&1
  check "stops: $option" "1 1 no" "$? $(grep -cF "$again" /tmp/out) $([ -e "$program" ] && echo yes || echo no)"
done
rmdir /sys/class/backlight/other_screenpad2
env BASHOPTS=failglob bash /tmp/repo/install.sh >/tmp/out 2>&1
check "installs with failglob" "0 1" "$? $(grep -c 'Linux shows no ASUS lower screen' /tmp/out)"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
rm -r "$HOME/.local/state/inkdock"
# It needed the option once, for example with an older InkDock.
were=$(hotkeys)
rm -r "$driver"
bash /tmp/repo/install.sh $allowed >/tmp/out
check "with the option the keys are taken" "yes changed" "$([ -e "$choice" ] && echo yes) $([ "$were" = "$(hotkeys)" ] || echo changed)"
mkdir -p "$driver"
bash /tmp/repo/install.sh >/tmp/out
check "and given back when it is no longer needed" "0 no $were" "$? $([ -e "$choice" ] && echo yes || echo no) $(hotkeys)"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
rm -r "$HOME/.local/state/inkdock"
rm -r "$driver" "$dmi/sys_vendor" /sys/class/backlight

# A folder name must not become a command in the lines that are pasted.
echo UX8402VV >"$board"
# shellcheck disable=SC2016 # The names must stay as they are.
for name in 'x$(touch ran)' 'x`touch ran`' 'x"y' 'x\y' 'x!y' $'x\ny'; do
  mkdir "/tmp/$name"
  cp /tmp/repo/install.sh "/tmp/$name/"
  bash "/tmp/$name/install.sh" >/tmp/out 2>&1
  code=$?
  check "stops: a folder called $(printf %q "$name")" "1 1" "$code $(grep -c 'Move InkDock to a folder with a simple name' /tmp/out)"
  rm -r "/tmp/$name"
done
# shellcheck disable=SC2016 # Here too.
for home in 'relative' '/tmp/a#b' '/tmp/a&b' '/tmp/a b' "/tmp/a'b" '/tmp/a$b'; do
  for name in HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME; do
    (cd /tmp && env "$name=$home" bash /tmp/repo/install.sh >/tmp/out 2>&1)
    check "stops: $name is $home" "1 1 no" "$? $(grep -c "^InkDock can't use this folder" /tmp/out) $([ -e "/tmp/${home#/tmp/}" ] && echo yes || echo no)"
  done
done
rm "$board"

# With the option it installs, and never offers to switch the screen.
bash /tmp/repo/install.sh $allowed >/tmp/out
check "another laptop with the option" "yes 1" \
  "$([ -x "$program" ] && echo yes) $(grep -c 'will not switch the lower screen or change its brightness on this computer' /tmp/out)"
check "status says so" 1 "$("$program" status 2>/dev/null | grep -c '^UntestedHardware: allowed$')"
bash /tmp/repo/install.sh >/tmp/out
check "an update does not need the option again" 0 $?
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "uninstall forgets the choice" gone "$([ -e "${choice%/*}" ] && echo there || echo gone)"
echo UX8402VV >"$board"
rm -r "$HOME/.local/state/inkdock"

# Tested only on Fedora 45, and with SELinux only in a virtual machine. Both are only worth a note.
printf 'ID=fedora\nVERSION_ID=46\n' >/usr/lib/os-release
mkdir -p /sys/fs/selinux
echo 1 >/sys/fs/selinux/enforce
# Others could put their own program in place of the helper.
for bad in '/usr/local 1000 755' '/usr/local 0 775' '/usr 0 757'; do
  echo "$bad" >/tmp/folders
  bash /tmp/repo/install.sh >/tmp/out
  check "$bad: installs, but gives no root commands" "0 0 1" \
    "$? $(grep -c 'sudo' /tmp/out) $(grep -cxF "  ${bad%% *}" /tmp/out)"
done
check "a note about Fedora and SELinux" "1 1" "$(grep -c 'tested on Fedora 45 only' /tmp/out) $(grep -c 'SELinux is on. InkDock was tried with it only in a virtual machine' /tmp/out)"
# The same for the files that root would copy. The group that only this user is
# in is fine.
sources() { # sources <what stat says> <group> <commands> <folder named>
  echo "$1" >/tmp/folders
  echo "$2" >/tmp/gid
  bash /tmp/repo/install.sh >/tmp/out
  check "$1, group $2: root commands" "0 $3 $4" \
    "$? $(grep -c '^  sudo install' /tmp/out) $(grep -cxF "  ${1%% *}" /tmp/out)"
}
sources '/tmp/repo/data 1001 755' 1000 0 1
sources '/tmp/repo/data 1000 777' 1000 0 1
sources '/tmp/repo/target/release/inkdock-helper 1000 775' 100 0 1
sources '/tmp 1000 775' 100 0 1
sources '/tmp/repo/data 1000 775' 1000 3 0
sources '/tmp 0 1777' 0 0 1 # Emptied at a restart. Then anybody can make the folder.
echo /tmp/repo/data >/tmp/acl
sources '/tmp/repo/data 1000 775' 1000 0 1
sources '/tmp/repo/data 1000 755' 1000 3 0 # A list that lets nobody write.
: >/tmp/acl
echo 'bob:x:1001:1000::/nonexistent:/bin/bash' >>/tmp/passwd
sources '/tmp/repo/data 1000 775' 1000 0 1
sed -i '$d' /tmp/passwd
# What can't be looked up is not trusted.
mv /tmp/passwd /tmp/no-passwd
sources '/tmp/repo/data 1000 775' 1000 0 1
mv /tmp/no-passwd /tmp/passwd
touch /tmp/no-ls
sources '/tmp/repo/data 1000 775' 1000 0 1
rm /tmp/no-ls
echo 'me:x:1000:me' >/tmp/group
sources '/tmp/repo/data 1000 775' 1000 3 0
echo 'me:x:1000:me,bob' >/tmp/group
sources '/tmp/repo/data 1000 775' 1000 0 1
echo 'me:x:1000:' >/tmp/group
# Root's files are already in place, so there is nothing to leave out.
mkdir /tmp/same
printf '#!/bin/bash\n' >/tmp/same/cmp
chmod +x /tmp/same/cmp
echo '/tmp/repo/data 1001 755' >/tmp/folders
PATH=/tmp/same:$PATH bash /tmp/repo/install.sh >/tmp/out
check "says nothing about root when all is in place" "0 0" "$? $(grep -c 'runs as root\|sudo' /tmp/out)"
echo 1000 >/tmp/gid
: >/tmp/folders
# A CDPATH must not lead to another folder, and a broken icon cache tool is no
# reason to stop halfway.
mkdir -p /tmp/other/repo "$share/icons/hicolor" /tmp/broken-icons
touch "$share/icons/hicolor/icon-theme.cache"
printf '#!/bin/bash\nexit 1\n' >/tmp/broken-icons/gtk-update-icon-cache
chmod +x /tmp/broken-icons/gtk-update-icon-cache
(cd /tmp && CDPATH=/tmp/other PATH=/tmp/broken-icons:$PATH bash repo/install.sh >/tmp/out 2>&1)
check "installs with CDPATH and without the icon cache" "0 1" "$? $(grep -c 'Installed for this user' /tmp/out)"
rm -r /tmp/other "$share/icons/hicolor/icon-theme.cache"
: >/tmp/folders
mkdir /tmp/elsewhere
ln -s /tmp/elsewhere /usr/local/libexec
bash /tmp/repo/install.sh >/tmp/out
check "a link in the way: no root commands" "0 1" "$(grep -c sudo /tmp/out) $(grep -cxF '  /usr/local/libexec' /tmp/out)"
rm /usr/local/libexec
rm -r /sys/fs/selinux
printf 'ID=fedora\nVERSION_ID=45\n' >/usr/lib/os-release
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
rm -r "$HOME/.local/state/inkdock" /tmp/systemctl.log
gsettings set org.gnome.shell enabled-extensions "['one@a', 'two@b']"

# The same links must not lead uninstall.sh to the files behind them.
mkdir /tmp/precious
cp -r /tmp/repo/extension/inkdock@inkdock.org/. /tmp/precious
mkdir /tmp/precious/icons
cp /tmp/repo/data/icons/* /tmp/precious/icons/
glib-compile-schemas /tmp/precious/schemas
cp -r /tmp/precious /tmp/precious.before
for link in "$folder" "$folder/schemas" "$folder/icons"; do
  mkdir -p "${link%/*}"
  target=/tmp/precious
  [ "$link" = "$folder" ] || target+=/${link##*/}
  ln -s "$target" "$link"
  bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
  check "uninstall removes the link ${link#"$HOME/"}, not the files behind it" "0 same gone" \
    "$? $(diff -r /tmp/precious /tmp/precious.before >/dev/null && echo same) $([ -L "$link" ] || [ -e "$folder" ] || echo gone)"
  rm -rf "$folder" /tmp/precious
  cp -r /tmp/precious.before /tmp/precious
done
# Also if the link can't be removed.
mkdir -p "${folder%/*}"
ln -s /tmp/precious "$folder"
chmod 555 "${folder%/*}"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "a link that stays does not lead to the files either" "0 same 1" \
  "$? $(diff -r /tmp/precious /tmp/precious.before >/dev/null && echo same) $(grep -c 'could not be removed: ' /tmp/out)"
chmod 755 "${folder%/*}"
rm "$folder"
rm -rf /tmp/precious /tmp/precious.before "$HOME/.local/state/inkdock" /tmp/systemctl.log
gsettings set org.gnome.shell enabled-extensions "['one@a', 'two@b']"

bash /tmp/repo/install.sh >/tmp/out
check "Super+F8 runs InkDock" 1 "$(gsettings get "$old" command | grep -c "$program. screen toggle")"
check "installs the program and the service" yes "$([ -x "$program" ] && [ -f "$unit" ] && echo yes)"
check "starts the service" 1 "$(grep -c 'restart inkdock.service' /tmp/systemctl.log)"
check "prints the root commands" 3 "$(grep -c '^  sudo install' /tmp/out)"
check "and to turn things on before undoing them" 2 "$(grep -c 'first turn the .*cameras on' /tmp/out)"
check "no notes on the tested computer" 0 "$(grep -ci 'note:\|will not switch' /tmp/out)"
grep '^  sudo' /tmp/out >/tmp/commands
rule=/etc/udev/rules.d/60-inkdock-camera.rules
check "prints the camera rule's command, and how to undo it" "1 1" \
  "$(grep -c "^  sudo install.*$rule && sudo udevadm control --reload" /tmp/out) $(grep -c "^  sudo rm $rule && sudo udevadm" /tmp/out)"
check "systemd removes the marker with the service" "RuntimeDirectory=inkdock" "$(grep '^RuntimeDirectory' "$unit")"
check "adds itself" "['one@a', 'two@b', 'inkdock@inkdock.org']" "$(list)"
check "copies the whole extension" \
  "Only in $folder: icons Only in $folder/schemas: gschemas.compiled" \
  "$(diff -rq -x metadata.json /tmp/repo/extension/inkdock@inkdock.org "$folder" | xargs)"
check "adds only the commit to its description" '>   "commit": "unknown",' \
  "$(diff /tmp/repo/extension/inkdock@inkdock.org/metadata.json "$folder/metadata.json" | tail -n +2)"
check "and its icons" "Only in /tmp/repo/data/icons: org.inkdock.Sign.svg" \
  "$(diff -rq /tmp/repo/data/icons "$folder/icons")"
check "starts at login" yes "$([ -L "$wants" ] && echo yes)"
check "the app entry is valid" "" "$(desktop-file-validate "$entry" 2>&1)"
check "the app has its icon" yes "$([ -s "$icon" ] && grep -q '^Icon=org.inkdock.Sign$' "$entry" && echo yes)"
check "the app grid shows it" "InkDock" \
  "$(python3 -I -c 'from gi.repository import GioUnix
a = GioUnix.DesktopAppInfo.new("org.inkdock.Sign.desktop")
print(a.get_name() if a.should_show() else "hidden")')"
check "it is in Open With for PDFs" yes "$(app | grep -q org.inkdock.Sign.desktop && echo yes)"
check "the default PDF app stays" mine.desktop "$(default)"
check "the user's choices are not edited" same "$(cmp "$HOME/.config/mimeapps.list" /tmp/mimeapps.before && echo same)"
mv "$HOME/.config/mimeapps.list" /tmp/choice
check "not the default without a choice either" "$without_choice" "$(default)"
mv /tmp/choice "$HOME/.config/mimeapps.list"
check "asks for a new login" 1 "$(grep -c 'Log out' /tmp/out)"
sign=$HOME/.local/bin/inkdock-sign
starter=$HOME/.local/share/dbus-1/services/org.inkdock.Sign.service
check "installs the signing app" yes "$([ -x "$sign" ] && echo yes)"
check "the toolbar can start it" "Exec=$sign --gapplication-service" "$(grep Exec "$starter")"
chosen="^\(side\|theme\|custom-button\|number-size\|pad-size\)="
for choice in "side right" "theme custom" "custom-button #7a3e9d" "number-size large" "pad-size large"; do
  read -r key value <<<"$choice"
  gsettings --schemadir "$folder/schemas" set org.gnome.shell.extensions.inkdock "$key" "$value"
done
check "the side, a theme and the sizes can be set" 5 "$(grep -c "$chosen" "$HOME/.config/glib-2.0/settings/keyfile")"
check "saves the old list" "['one@a', 'two@b']" "$(cat "$backup")"
cp /tmp/repo/data/60-inkdock-camera.rules "$rule"
bash /tmp/repo/install.sh >/tmp/out
check "says nothing about a rule that is in place" 0 "$(grep -c "$rule" /tmp/out)"
check "no login needed if the toolbar is the same" 0 "$(grep -c 'Log out' /tmp/out)"
check "can run twice" "['one@a', 'two@b', 'inkdock@inkdock.org']" "$(list)"
check "keeps the first backup" "['one@a', 'two@b']" "$(cat "$backup")"

"$program" off
: >/tmp/systemctl.log
bash /tmp/repo/install.sh >/tmp/out
check "an update does not turn InkDock on" "no 1 0" \
  "$([ -L "$wants" ] && echo yes || echo no) $(grep -c 'stays off' /tmp/out) $(grep -c restart /tmp/systemctl.log)"

gsettings set "$pen:2f2a/" output "['SDC', '0x4190', '0x00000000', 'eDP-1']"
gsettings set org.gnome.shell enabled-extensions "['two@b', 'inkdock@inkdock.org', 'three@c']"
# The pens of the tested laptop. Its lower pen is on the main screen.
crossed="['SDC', '0x4190', '0x00000000', 'eDP-1']"
right="['BOE', '0x0a8d', '0x00000000', 'DP-1']"
outside="['SAM', '0x7058', '0x01000e00', 'DP-5']"
question="The pen for the lower screen is assigned to the main screen."
for id in 4:2f29 6:2f2a; do
  mkdir -p "/sys/class/input/event${id%:*}/device/id"
  echo 04f3 >"/sys/class/input/event${id%:*}/device/id/vendor"
  echo "${id#*:}" >"/sys/class/input/event${id%:*}/device/id/product"
done
screen() { # screen <folder> <maker and model>
  mkdir -p "/sys/class/drm/$1"
  { printf '\0\0\0\0\0\0\0\0' && printf '%b' "$2" && head -c 116 /dev/zero; } >"/sys/class/drm/$1/edid"
}
screen card1-DP-1 '\x09\xe5\x8d\x0a'
screen card1-eDP-1 '\x4c\x83\x90\x41'
# Answers the question in a terminal.
answer() { printf '%s\n' "$1" | python3 -Ic 'import pty; pty.spawn(["bash", "/tmp/repo/install.sh"])' >/tmp/out 2>&1; }
lower() { gsettings get "$pen:2f2a/" output; }
gsettings set "$pen:2f29/" output "$outside"
for word in "" n; do
  answer "$word"
  check "a crossed pen is asked about, '$word' changes nothing" "1 $crossed" "$(grep -cF "$question Fix it? [y/N]" /tmp/out) $(lower)"
done
bash /tmp/repo/install.sh >/tmp/out </dev/null
check "and that it is for both pens" 1 "$(grep -c 'sets both pens' /tmp/out)"
check "without a terminal it says how" "1 1 $crossed" "$(grep -cF "$question" /tmp/out) $(grep -c "$program pens reset" /tmp/out) $(lower)"
rm "$HOME/.local/state/inkdock/pens.ini"
bash /tmp/repo/install.sh >/tmp/out </dev/null
check "an update from an older InkDock saves the pens and says so" "1 yes" \
  "$(grep -c 'pen settings are saved now' /tmp/out) $([ -s "$HOME/.local/state/inkdock/pens.ini" ] && echo yes)"
answer y
check "a yes fixes it, and not the pen on another monitor" "$right $outside" "$(lower) $(gsettings get "$pen:2f29/" output)"
check "and says only that" "1 0" "$(grep -c "Fixed" /tmp/out) $(grep -c "Each pen" /tmp/out)"
bash /tmp/repo/install.sh >/tmp/out </dev/null
check "no question about the pen on another monitor" 0 "$(grep -c 'The pen\|pens reset' /tmp/out)"
rm -r /sys/class/input /sys/class/drm

bash /tmp/repo/uninstall.sh >/tmp/out
check "tries to turn the cameras on again" 1 "$(grep -c 'If a camera was off' /tmp/out)"
check "says how to remove the camera rule" 1 "$(grep -c "^  sudo rm $rule && sudo udevadm control --reload" /tmp/out)"
check "gives Super+F8 back" "'/usr/bin/screenpad toggle'" "$(gsettings get "$old" command)"
check "removes the other shortcuts" "['$keys/custom0/']" "$(gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings)"
check "removes the program and the service" gone "$([ -e "$program" ] || [ -e "$unit" ] && echo there || echo gone)"
check "leaves the pens as the user had them, also after a yes" "$right $outside" \
  "$(gsettings get "$pen:2f2a/" output) $(gsettings get "$pen:2f29/" output)"
check "removes the app entry and icon" gone "$([ -e "$entry" ] || [ -e "$icon" ] && echo there || echo gone)"
check "leaves Open With" no "$(app | grep -q inkdock -i && echo yes || echo no)"
check "keeps the default PDF app" mine.desktop "$(default)"
check "keeps other apps" yes "$([ -e "$share/applications/mine.desktop" ] && echo yes)"
check "keeps later changes" "['two@b', 'three@c']" "$(list)"
check "removes the signing app" gone "$([ -e "$sign" ] || [ -e "$starter" ] && echo there || echo gone)"
check "forgets the toolbar side, the theme and the sizes" 0 "$(grep -c "$chosen" "$HOME/.config/glib-2.0/settings/keyfile")"
check "removes its folder" "gone" "$([ -e "$folder" ] && echo there || echo gone)"
# Everything install.sh adds, also what is added to it later. Only the backups,
# GNOME's own list of apps, and the rule this test put there itself may stay.
check "leaves no file behind" "" "$(files | comm -13 /tmp/before - |
  grep -vxF -e "$rule" -e "$share/applications/mimeinfo.cache" -e "$HOME/.config/glib-2.0/settings/keyfile" |
  grep -v "^$HOME/.local/state/inkdock/")"

# What stays, and how docs/uninstall.md says to remove it.
kept=$HOME/.local/state/inkdock
places=$HOME/.config/inkdock
names() { for f in "$kept" "$places"; do grep -cxF "  $f" /tmp/out; done | xargs; }
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "names the folder with the old settings, and not one that is gone" "1 0 1" \
  "$(names) $(grep -c 'monitor serial numbers' /tmp/out)"
mkdir -p "$places"
touch "$places/signing-box.ini" "$places/sketch-pad.ini" "$places/sketch-colors.ini"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "names both folders, and the colors" "1 1 1" "$(names) $(grep -c 'your own colors for the sketch pad and Markup' /tmp/out)"
check "the page has one command for both" 1 "$(grep -c '^rm -rf ' /tmp/repo/docs/uninstall.md)"
files >/tmp/before-rest
bash -c "$(grep '^rm -rf ' /tmp/repo/docs/uninstall.md)"
check "it removes both folders, and nothing else" "gone 0" \
  "$([ -e "$kept" ] || [ -e "$places" ] && echo there || echo gone) $(files | comm -3 /tmp/before-rest - | grep -vc "^$kept/\|^$places/")"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "then names no folder" "0 0 0" "$(names) $(grep -c 'folders stay' /tmp/out)"

gsettings set org.gnome.shell enabled-extensions "@as []"
bash /tmp/repo/install.sh >/dev/null
check "works with an empty list" "['inkdock@inkdock.org']" "$(list)"
touch "$folder/mine.txt"
bash /tmp/repo/uninstall.sh >/dev/null
check "back to an empty list" "@as []" "$(list)"
check "keeps files it did not add" "mine.txt" "$(ls "$folder")"
# Everything goes wrong. It still gets to the end, where the root commands are.
bash /tmp/repo/install.sh >/dev/null
printf '#!/bin/bash\nexit 1\n' >"$program"
mkdir -p /usr/local/libexec/inkdock /tmp/broken
touch /usr/local/libexec/inkdock/helper
for tool in gsettings systemctl update-desktop-database gtk-update-icon-cache; do
  cp "$program" "/tmp/broken/$tool"
done
touch "$share/icons/hicolor/icon-theme.cache"
rm "$unit"
mkdir "$unit" # rm fails on a folder.
PATH=/tmp/broken:$PATH bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "uninstall finishes when nothing works" "0 1" "$? $(grep -c '^  sudo rm -f .*/usr/local/libexec/inkdock/helper$' /tmp/out)"
check "and says what it could not do" 6 "$(grep -c 'could not be\|If a camera was off' /tmp/out)"
check "without a promise about restarting" 0 "$(grep -ci 'restarting the computer does it' /tmp/out)"
check "the programs are gone all the same" gone "$([ -e "$program" ] || [ -e "$sign" ] || [ -L "$wants" ] && echo there || echo gone)"
(unset HOME && bash /tmp/repo/uninstall.sh >/tmp/out 2>&1)
check "uninstall without HOME says so" "1 1" "$? $(grep -c '^HOME is not set' /tmp/out)"
(unset HOME && bash /tmp/repo/install.sh >/tmp/out 2>&1)
check "so does install" "1 1" "$? $(grep -c '^HOME is not set' /tmp/out)"
bash /tmp/repo/uninstall.sh >/tmp/out 2>&1
check "without the program it says what was not put back" "0 1" "$? $(grep -c 'program is already gone' /tmp/out)"
# docs/install.md tells people to compare the commands. So none may differ from it.
touch "$rule"
mkdir -p /usr/local/libexec/inkdock
touch /usr/local/libexec/inkdock/helper
bash /tmp/repo/uninstall.sh 2>&1 | grep '^  sudo' >>/tmp/commands
sed -i 's/^  //; s#/tmp/repo#/path/to/inkdock#g' /tmp/commands
sort -u -o /tmp/commands /tmp/commands
# A dnf command there is not from the scripts.
grep -hE '^ *sudo (install|rm|rmdir|udevadm|cp|mv) ' /tmp/repo/docs/install.md /tmp/repo/docs/uninstall.md | sort -u >/tmp/explained
check "there are root commands to compare" 7 "$(wc -l </tmp/commands)"
check "the two pages have every root command, letter for letter, and no other" "" "$(diff /tmp/commands /tmp/explained)"
check "never runs sudo" no "$([ -e /tmp/sudo.log ] && echo yes || echo no)"
exit "$failures"
