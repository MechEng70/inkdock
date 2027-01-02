// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Compares versions as they are written in metadata.json: "0.2.0 beta 1", or
// "0.2.0 beta 2 dev" for what is built on the way to beta 2. No GNOME here, so it
// can be tested alone.

function parts(version) {
  const found = /^(\d+)\.(\d+)\.(\d+)(?: beta (\d+)( dev)?)?$/.exec(
    version ?? "",
  );
  if (!found) return null;
  const [, major, minor, fix, beta, dev] = found;
  // The finished version comes after its betas, and a beta after what was built on
  // the way to it.
  return [major, minor, fix, beta ?? Infinity, dev ? 0 : 1].map(Number);
}

export function isNewer(version, than) {
  const [a, b] = [parts(version), parts(than)];
  if (!a || !b) return false;
  const i = a.findIndex((n, at) => n !== b[at]);
  return i >= 0 && a[i] > b[i];
}

export const UPDATED = "Update installed. Log out and back in to finish.";

// With the commit it was built from. Only an installed InkDock knows that.
export function shown({ "version-name": version, commit }) {
  return commit ? `${version} (${commit})` : version;
}

// `text` is the metadata.json on the disk, `loaded` the metadata GNOME uses until
// the next login. Two builds of the same version differ only in the commit.
export function isWaiting(text, loaded) {
  try {
    const found = JSON.parse(text);
    const [version, now] = [found["version-name"], loaded["version-name"]];
    if (version !== now) return isNewer(version, now);
    return Boolean(
      found.commit && loaded.commit && found.commit !== loaded.commit,
    );
  } catch {
    return false;
  }
}
