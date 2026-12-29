// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Compares versions as they are written in metadata.json: "0.2.0 beta 1". No
// GNOME here, so it can be tested alone.

function parts(version) {
  const found = /^(\d+)\.(\d+)\.(\d+)(?: beta (\d+))?$/.exec(version ?? "");
  if (!found) return null;
  // The finished version comes after its betas.
  return found.slice(1).map((n) => (n === undefined ? Infinity : Number(n)));
}

export function isNewer(version, than) {
  const [a, b] = [parts(version), parts(than)];
  if (!a || !b) return false;
  const i = a.findIndex((n, at) => n !== b[at]);
  return i >= 0 && a[i] > b[i];
}

export const UPDATED = "Update installed. Log out and back in to finish.";

// `text` is the metadata.json on the disk, `loaded` what GNOME uses until the
// next login.
export function isWaiting(text, loaded) {
  try {
    return isNewer(JSON.parse(text)["version-name"], loaded);
  } catch {
    return false;
  }
}
