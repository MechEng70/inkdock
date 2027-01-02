#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Removes what install.sh added. First turns the cameras and the lower screen
# back on. Puts the pen settings back where InkDock repaired them, and leaves
# what you chose yourself. Never uses sudo.
set -euo pipefail
if [ "$(id -u)" = 0 ]; then
  echo "Run this without sudo." >&2
  exit 1
fi
if [ -z "${HOME:-}" ]; then
  echo "HOME is not set, so InkDock's files can't be found." >&2
  exit 1
fi
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P) || here=
[ -n "$here" ] || echo "The folder of this script was not found, so the files of the toolbar stay."
uuid=inkdock@inkdock.org
share=${XDG_DATA_HOME:-$HOME/.local/share}
extension=$share/gnome-shell/extensions/$uuid
state=${XDG_STATE_HOME:-$HOME/.local/state}/inkdock
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
program=$HOME/.local/bin/inkdock
sign=$HOME/.local/bin/inkdock-sign
starter=$share/dbus-1/services/org.inkdock.Sign.service
entry=$share/applications/org.inkdock.Sign.desktop
icons=$share/icons/hicolor

if [ -x "$program" ]; then
  # Never leave a dark screen behind, or shortcuts that do nothing. All of this
  # also works while InkDock is turned off.
  "$program" camera on || echo "If a camera was off, unplug it or restart the computer to get it back."
  # Another computer has none, so there is nothing to say about it.
  if [ "$(cat /sys/class/dmi/id/board_name 2>/dev/null)" = UX8402VV ] || [ -e /sys/class/backlight/asus_screenpad ]; then
    "$program" screen on ||
      echo "The lower screen could not be switched on. If it is dark, see \"Lower screen dark?\" in the README."
  fi
  # Waits until the monitors are in place, then stops the service.
  "$program" off || true
  "$program" shortcuts remove ||
    echo "The old shortcuts could not be put back. Set them in Settings, Keyboard, Custom Shortcuts."
  "$program" pens restore || echo "The pen settings could not be put back."
else
  echo "InkDock's program is already gone, so the cameras, the lower screen, the shortcuts and the pens stay as they are."
  echo "To put them back, run install.sh, then uninstall.sh again. Old settings are in $state"
fi
systemctl --user disable --now --quiet inkdock.service 2>/dev/null || true
rm -f -- "$units/inkdock.service" "$units/graphical-session.target.wants/inkdock.service" "$program" "$sign" "$starter" \
  "$entry" "$icons/scalable/apps/org.inkdock.Sign.svg" \
  "${XDG_CONFIG_HOME:-$HOME/.config}/inkdock/untested-hardware" ||
  echo "Some of InkDock's files could not be removed. See the lines above."
rmdir -- "${XDG_CONFIG_HOME:-$HOME/.config}/inkdock" 2>/dev/null || true
systemctl --user daemon-reload || true
if [ -d "$(dirname "$entry")" ]; then
  update-desktop-database -q "$(dirname "$entry")" || true
fi
if [ -e "$icons/icon-theme.cache" ]; then
  gtk-update-icon-cache -q -t -f "$icons" || true
fi

# Only takes InkDock out of the list, so changes made since installing stay.
new=$(python3 -I - "$uuid" "$(gsettings get org.gnome.shell enabled-extensions)" 2>/dev/null <<'P'
import ast, sys
names = ast.literal_eval(sys.argv[2].removeprefix("@as "))
print([n for n in names if n != sys.argv[1]] or "@as []")
P
) || new=
if [ -z "$new" ] || ! gsettings set org.gnome.shell enabled-extensions "$new"; then
  echo "InkDock could not be taken out of GNOME's list of extensions. That does no harm."
fi
if [ -e "$extension/schemas/gschemas.compiled" ]; then
  gsettings --schemadir "$extension/schemas" reset-recursively org.gnome.shell.extensions.inkdock || true
fi
# A link is removed, not followed. The files behind it are not InkDock's to delete.
link=
for folder in "$extension" "$extension/schemas" "$extension/icons"; do
  [ ! -L "$folder" ] || rm -f -- "$folder" || {
    link=$folder
    break
  }
done
if [ -n "$link" ]; then
  echo "This link could not be removed: $link"
else
  # The same patterns as in install.sh, so nothing is forgotten. Files that are not
  # from InkDock stay.
  for f in "$here/extension/$uuid"/*.*; do
    rm -f -- "$extension/${f##*/}" || true
  done
  for f in "$here/extension/$uuid"/schemas/*.xml; do
    rm -f -- "$extension/schemas/${f##*/}" || true
  done
  for f in "$here"/data/icons/*-symbolic.svg; do
    rm -f -- "$extension/icons/${f##*/}" || true
  done
  rm -f -- "$extension/schemas/gschemas.compiled" || true
  rmdir -- "$extension/schemas" "$extension/icons" 2>/dev/null || true
fi
if [ -d "$extension" ] && [ ! -L "$extension" ]; then
  rmdir -- "$extension" 2>/dev/null || echo "Left in place, it holds other files: $extension"
fi

echo "InkDock is removed. If microphones are muted, they stay muted."
stays=()
for folder in "$state" "${XDG_CONFIG_HOME:-$HOME/.config}/inkdock"; do
  [ ! -d "$folder" ] || stays+=("$folder")
done
if [ "${#stays[@]}" != 0 ]; then
  echo "These folders stay. They hold your old settings, monitor serial numbers, where InkDock's windows were and your own colors for the sketch pad and Markup:"
  printf '  %s\n' "${stays[@]}"
  echo "To remove them too, see \"What stays\" in docs/uninstall.md."
fi
helper=/usr/local/libexec/inkdock/helper
policy=/usr/share/polkit-1/actions/org.inkdock.policy
rule=/etc/udev/rules.d/60-inkdock-camera.rules
if [ -e "$helper" ] || [ -e "$policy" ]; then
  cat <<T

Two files belong to root. Remove them yourself:

  sudo rm -f $policy $helper
  sudo rmdir /usr/local/libexec/inkdock
T
fi
if [ -e "$rule" ]; then
  cat <<T

The rule for new cameras also belongs to root. It does nothing without InkDock.
Remove it yourself:

  sudo rm $rule && sudo udevadm control --reload
T
fi
