#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the imitated pen of the private test desktop: build-pen.sh <folder>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
cd "$1"
mutter=/usr/lib64/mutter-51
read -ra flags < <(pkg-config --cflags --libs gobject-2.0 graphene-1.0)
gcc -Wall -Wextra -Werror -O2 -shared -fPIC -o libfakepen.so "$here/pen.c" \
  "${flags[@]}" -Wl,-rpath,"$mutter" \
  "$mutter/libmutter-clutter-51.so.0" "$mutter/libmutter-cogl-51.so.0"
LD_LIBRARY_PATH=$mutter g-ir-scanner --quiet --warn-error --namespace=Fake \
  --nsversion=1 --identifier-prefix=Fake --symbol-prefix=fake \
  --include=GObject-2.0 --pkg=gobject-2.0 --pkg=graphene-1.0 \
  --library=fakepen --library-path="$PWD" -L"$PWD" --output=Fake-1.gir \
  "$here/pen.h" "$here/pen.c"
g-ir-compiler --shared-library="$PWD/libfakepen.so" Fake-1.gir -o Fake-1.typelib
