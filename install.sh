#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs InkDock for this user only. Never uses sudo: the few steps that need
# root are printed at the end. Undo with ./uninstall.sh
#
# --untested-hardware installs on another laptop than the ASUS UX8402VV. InkDock
# never switches the lower screen there. The other features can be tried.
set -euo pipefail

# Every check comes before the first change, so nothing is left half done.
stop() {
  printf '%s\n' "$@" >&2
  exit 1
}
is_untested_wanted=0
case "$#:${1:-}" in
0:) ;;
1:--untested-hardware) is_untested_wanted=1 ;;
*) stop "Usage: ./install.sh [--untested-hardware]" ;;
esac
[ "$(id -u)" != 0 ] || stop "Run this without sudo."
[ -n "${HOME:-}" ] || stop "HOME is not set, so InkDock can't find your folders. Nothing was installed."
# GNOME can be installed without being the desktop in use. A text console does not
# say which one is, so the login is asked.
desktop=${XDG_CURRENT_DESKTOP:-$(systemctl --user show-environment 2>/dev/null |
  sed -n 's/^XDG_CURRENT_DESKTOP=//p')} || desktop=
# Budgie and GNOME Flashback add GNOME to their own name, but have no GNOME Shell.
own=:$desktop:
for name in GNOME-Classic ubuntu; do own=${own/:$name:/:}; done
[ -z "$desktop" ] || [ "$own" = :GNOME: ] ||
  stop "InkDock works only on GNOME, and you are logged in to $(printf %q "$desktop")." \
    "Log in to GNOME and run this again. Nothing was installed."
missing=()
for tool in cmp diff find getent glib-compile-schemas gnome-shell gsettings install \
  python3 sed stat systemctl update-desktop-database; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
[ "${#missing[@]}" = 0 ] || stop "These programs are missing: ${missing[*]}. Nothing was installed."
[ ! -e /run/ostree-booted ] ||
  stop "InkDock does not work on Silverblue and other image-based versions of Fedora yet. Nothing was installed."
gnome=$(gnome-shell --version 2>/dev/null) || gnome=
[[ $gnome =~ ^GNOME\ Shell\ 51(\.|$) ]] || stop "InkDock needs GNOME 51. Nothing was installed."
# The same rule as in crates/helper/src/facts.rs. What can't be read is too old.
is_linux_new_enough() {
  local text
  text=$(cat /proc/sys/kernel/osrelease 2>/dev/null) || return 1
  [[ $text =~ ^([0-9]{1,6})\.([0-9]{1,6})\.([0-9]{1,6})([^0-9]|$) ]] || return 1
  local a=$((10#${BASH_REMATCH[1]})) b=$((10#${BASH_REMATCH[2]})) c=$((10#${BASH_REMATCH[3]}))
  ((a > 7 || (a == 7 && (b > 3 || (b == 3 && c >= 4)))))
}
is_linux_new_enough ||
  stop "InkDock needs Linux 7.3.4 or newer. Update Fedora and restart. Nothing was installed."
choice=${XDG_CONFIG_HOME:-$HOME/.config}/inkdock/untested-hardware
is_untested=0
if [ "$(cat /sys/class/dmi/id/board_name 2>/dev/null)" != UX8402VV ]; then
  is_untested=1
  [ "$is_untested_wanted" = 1 ] || [ -e "$choice" ] ||
    stop "InkDock is made for the ASUS UX8402VV. This computer is not recognized, so nothing was installed." \
      "To try anyway: ./install.sh --untested-hardware"
fi
# These names end up in commands for root and in other files.
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
odd='["$`\\![:cntrl:]]'
# shellcheck disable=SC2053 # $odd is a pattern here, so it has no quotes.
[[ $here != *$odd* ]] ||
  stop "InkDock can't be installed from a folder with this name: $(printf %q "$here")" \
    "Move InkDock to a folder with a simple name. Nothing was installed."
odd='["$`\\!#&%[:space:][:cntrl:]'"'"']'
for folder in "$HOME" "${XDG_CONFIG_HOME:-$HOME}" "${XDG_DATA_HOME:-$HOME}" "${XDG_STATE_HOME:-$HOME}"; do
  # shellcheck disable=SC2053 # $odd is a pattern here, so it has no quotes.
  [[ $folder = /* && $folder != *$odd* ]] ||
    stop "InkDock can't use this folder for your files: $(printf %q "$folder")" "Nothing was installed."
done
uuid=inkdock@inkdock.org
share=${XDG_DATA_HOME:-$HOME/.local/share}
extension=$share/gnome-shell/extensions/$uuid
if [ -e "$extension" ] || [ -L "$extension" ]; then
  link=$(find "$extension" -type l -print -quit)
  [ -z "$link" ] ||
    stop "InkDock can't install its toolbar through a link: $link" \
      "Remove the link and run this again. Nothing was installed."
fi
fedora=$(sed -n 's/^VERSION_ID="\{0,1\}\([0-9]*\).*/\1/p' /etc/os-release 2>/dev/null) || fedora=
grep -qx 'ID="\{0,1\}fedora"\{0,1\}' /etc/os-release 2>/dev/null || fedora=
[ "$fedora" = 45 ] || echo "Note: InkDock was tested on Fedora 45 only."
if [ -e /sys/fs/selinux/enforce ]; then
  echo "Note: SELinux is on. InkDock was tried with it only in a virtual machine."
fi
# Whoever can write here could replace a program that runs as root.
unsafe=
for folder in / /usr /usr/local /usr/local/libexec /usr/local/libexec/inkdock; do
  [ -e "$folder" ] || [ -L "$folder" ] || break
  owner_and_mode=$(stat -c '%u %a' "$folder")
  if [ -L "$folder" ] || [ "${owner_and_mode% *}" != 0 ] || ((8#${owner_and_mode#* } & 8#022)); then
    unsafe=$folder
    break
  fi
done

state=${XDG_STATE_HOME:-$HOME/.local/state}/inkdock
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
program=$HOME/.local/bin/inkdock
sign=$HOME/.local/bin/inkdock-sign
starter=$share/dbus-1/services/org.inkdock.Sign.service
entry=$share/applications/org.inkdock.Sign.desktop
icons=$share/icons/hicolor
wants=$units/graphical-session.target.wants/inkdock.service
backup=$state/enabled-extensions.backup
built=$here/target/release

for f in inkdock inkdock-sign inkdock-helper; do
  if [ ! -x "$built/$f" ]; then
    echo "Not built yet. Run this first, then install again:"
    echo "  scripts/build.sh"
    exit 1
  fi
  if grep -qaF "$HOME/" "$built/$f"; then
    echo "$f has the path of your home folder in it, and so your name."
    echo "Build it with this, then install again:"
    echo "  scripts/build.sh"
    exit 1
  fi
done

# Root will copy these files later. Nobody but root and this user may be able to
# change them until then. A group with only this user in it is fine. A folder such
# as /tmp is not: it is emptied at a restart, and then anybody can make this one.
own_group=none
user=$(id -un)
group=$(id -g)
members=$(getent group "$group" | cut -d: -f4) || members=unknown
# Users who have it as their main group are not listed as members.
everyone=$(getent passwd | cut -d: -f1,4) || everyone="unknown:$group"
others=$(grep ":$group$" <<<"$everyone" | grep -cvxF "$user:$group") || true
if [ "$(id -gn)" = "$user" ] && [ "$others" = 0 ] && { [ -z "$members" ] || [ "$members" = "$user" ]; }; then
  own_group=$group
fi
is_ours() {
  local owner mode listing
  [ ! -L "$1" ] || return 1
  mode=$(stat -c '%u %a' "$1") || return 1
  owner=${mode% *}
  mode=$((8#${mode#* }))
  [ "$owner" = 0 ] || [ "$owner" = "$(id -u)" ] || return 1
  if ((mode & 8#002)); then return 1; fi
  if ((mode & 8#020)); then
    # A plus means an access control list, which can let others write.
    listing=$(ls -ld -- "$1") || return 1
    [ "$(stat -c %g "$1")" = "$own_group" ] && [[ $listing != ??????????+* ]]
  fi
}
open=
for f in "$built/inkdock-helper" "$here/data/org.inkdock.policy" "$here/data/60-inkdock-camera.rules"; do
  while [ -z "$open" ]; do
    is_ours "$f" || open=$f
    [ "$f" != / ] || break
    f=$(dirname "$f")
  done
done

# These can fail, so they come before the first change.
old=$(gsettings get org.gnome.shell enabled-extensions)
commit=$("$built/inkdock" --version | sed -n 's/.*(\(.*\))$/\1/p')

if [ "$is_untested" = 1 ]; then
  mkdir -p "$(dirname "$choice")"
  echo "Made by install.sh --untested-hardware. uninstall.sh removes it." >"$choice"
fi

# The toolbar and the icon in the top bar. Nothing else is changed before the old list is saved.
mkdir -p "$state" "$extension"
if [ ! -s "$backup" ]; then
  printf '%s\n' "$old" >"$backup"
fi
is_changed=0
copy() { # copy <from> <name in the extension folder>
  if ! cmp -s "$1" "$extension/$2"; then
    install -D -m 644 "$1" "$extension/$2"
    is_changed=1
  fi
}
for f in "$here/extension/$uuid"/*.*; do
  [ "${f##*/}" = metadata.json ] || copy "$f" "${f##*/}"
done
# About shows which commit was built. A new one alone needs no new login.
description=$(sed "s/^  \"version-name\": .*/&\n  \"commit\": \"$commit\",/" "$here/extension/$uuid/metadata.json")
if ! diff -q <(printf '%s\n' "$description" | grep -v '"commit"') \
  <(grep -v '"commit"' "$extension/metadata.json" 2>/dev/null) >/dev/null; then
  is_changed=1
fi
printf '%s\n' "$description" >"$extension/metadata.json"
for f in "$here/extension/$uuid"/schemas/*.xml; do
  copy "$f" "schemas/${f##*/}"
done
for f in "$here"/data/icons/*-symbolic.svg; do
  copy "$f" "icons/${f##*/}"
done
glib-compile-schemas --strict "$extension/schemas"
new=$(python3 -I - "$uuid" "$old" <<'P'
import ast, sys
uuid, old = sys.argv[1], sys.argv[2].removeprefix("@as ")
names = ast.literal_eval(old)
print(names if uuid in names else names + [uuid])
P
)
[ "$new" = "$old" ] || gsettings set org.gnome.shell enabled-extensions "$new"

# The signing app, and how the toolbar's button starts it.
install -D -m 755 "$built/inkdock-sign" "$sign"
mkdir -p "$(dirname "$starter")"
sed "s#@PROGRAM@#$sign#" "$here/data/org.inkdock.Sign.service" >"$starter"

# In the app grid, and in Open With for PDFs. The default PDF app stays as it is.
mkdir -p "$(dirname "$entry")"
sed "s#@PROGRAM@#$sign#" "$here/data/org.inkdock.Sign.desktop" >"$entry"
install -D -m 644 "$here/data/icons/org.inkdock.Sign.svg" "$icons/scalable/apps/org.inkdock.Sign.svg"
update-desktop-database -q "$(dirname "$entry")" || true
if [ -e "$icons/icon-theme.cache" ]; then
  gtk-update-icon-cache -q -t -f "$icons" || true
fi

# The service and the command line tool. If InkDock was turned off, it stays off.
is_off=0
if [ -e "$units/inkdock.service" ] && [ ! -L "$wants" ]; then
  is_off=1
fi
is_update=0
[ ! -e "$program" ] || is_update=1
install -D -m 755 "$built/inkdock" "$program"
# Before the service can repair anything. Kept from the first installation.
saved=$("$program" pens backup) || echo "The pen settings could not be saved."
if [ "$saved" = saved ] && [ "$is_update" = 1 ]; then
  echo "Your present pen settings are saved now. The older InkDock had not saved them all."
fi
install -D -m 644 "$here/data/inkdock.service" "$units/inkdock.service"
systemctl --user daemon-reload
if [ "$is_off" = 0 ]; then
  systemctl --user enable --quiet inkdock.service
  systemctl --user restart inkdock.service
fi

# Super+F8, Super+F4 and Super+F5. The old ones are saved first.
"$program" shortcuts add

# Only a yes changes a pen that works on the other screen. It may be on purpose.
crossed=$("$program" pens crossed) || crossed=
if [ -n "$crossed" ] && [ -t 0 ]; then
  read -r -p "$crossed Fix it? [y/N] " answer || answer=
  case $answer in
  [yY] | [yY][eE][sS]) "$program" pens uncross || echo "The pen settings were not changed." ;;
  esac
elif [ -n "$crossed" ]; then
  echo "$crossed To fix it, run this:"
  echo "  $program pens reset"
  echo "Or use Reset pen settings in InkDock Settings. Either one sets both pens."
fi

echo "Installed for this user."
echo "  Programs:  $program and $sign"
echo "  Service:   $units/inkdock.service"
echo "  Extension: $extension"
echo "  App entry: $entry"
echo "  Backups:   $state"
if [ "$is_off" = 1 ]; then
  echo "InkDock was turned off, so it stays off. To turn it on: $program on"
fi
if [ "$is_changed" = 1 ]; then
  echo "Log out and back in once. GNOME loads a new toolbar only at login."
fi

if [ "$is_untested" = 1 ]; then
  echo "InkDock will not switch the lower screen on this computer. The other features can be tried."
fi

if [ -n "$unsafe" ]; then
  cat <<T

Switching the lower screen and the cameras needs a program that runs as root.
Other users could replace it here, so the commands to install it are left out:
  $unsafe
That folder must belong to root, be no link, and be writable by nobody else.
T
  exit 0
fi

helper=/usr/local/libexec/inkdock/helper
policy=/usr/share/polkit-1/actions/org.inkdock.policy
rule=/etc/udev/rules.d/60-inkdock-camera.rules
is_helper_there=0
if cmp -s "$built/inkdock-helper" "$helper" && cmp -s "$here/data/org.inkdock.policy" "$policy"; then
  is_helper_there=1
fi
is_rule_there=0
if cmp -s "$here/data/60-inkdock-camera.rules" "$rule"; then is_rule_there=1; fi

if [ -n "$open" ] && [ "$is_helper_there$is_rule_there" != 11 ]; then
  cat <<T

Switching the lower screen and the cameras needs a program that runs as root.
Other users could change InkDock's files here, so the commands are left out:
  $open
Move InkDock to a folder that only you can write to. Then run install.sh again.
T
  exit 0
fi

if [ "$is_helper_there" = 0 ]; then
  cat <<T

Switching the lower screen and the cameras needs root. Run these two commands
yourself:

  sudo install -D -o root -g root -m 755 "$built/inkdock-helper" $helper
  sudo install -o root -g root -m 644 "$here/data/org.inkdock.policy" $policy

The first adds a small program that can only switch the lower screen and the
cameras. The second lets the person logged in at this computer use it without a password.
To undo both, first turn the lower screen and the cameras on. Then:

  sudo rm $policy $helper
  sudo rmdir /usr/local/libexec/inkdock
T
fi

if [ "$is_rule_there" = 0 ]; then
  cat <<T

While the camera is off, a camera you plug in can be used for a moment until
InkDock turns it off. To close that gap, run this yourself:

  sudo install -o root -g root -m 644 "$here/data/60-inkdock-camera.rules" $rule && sudo udevadm control --reload

It adds one rule for new USB cameras. It does nothing unless InkDock is running
with the camera off. To undo it, first turn the cameras on. Then:

  sudo rm $rule && sudo udevadm control --reload
T
fi
