// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Rectangles as { x, y, width, height }. No GNOME here, so it can be tested alone.

export const overlap = (a, b) =>
  a.x < b.x + b.width &&
  b.x < a.x + a.width &&
  a.y < b.y + b.height &&
  b.y < a.y + a.height;

const clamp = (value, least, most) =>
  Math.max(least, Math.min(value, Math.max(least, most)));

// Moved into the room, if it fits.
export function inside(rect, room) {
  return {
    ...rect,
    x: clamp(rect.x, room.x, room.x + room.width - rect.width),
    y: clamp(rect.y, room.y, room.y + room.height - rect.height),
  };
}

// The place nearest to the wanted one that touches none of the taken ones, or
// null if there is none.
export function nearestFree(wanted, room, taken) {
  const start = inside(wanted, room);
  const { width, height } = wanted;
  if (width > room.width || height > room.height) return null;
  const xs = [start.x];
  const ys = [start.y];
  for (const t of taken) {
    xs.push(t.x - width, t.x + t.width);
    ys.push(t.y - height, t.y + t.height);
  }
  let best = null;
  let least = Infinity;
  for (const x of xs) {
    for (const y of ys) {
      const rect = { x, y, width, height };
      const at = inside(rect, room);
      if (at.x !== x || at.y !== y) continue;
      if (taken.some((t) => overlap(rect, t))) continue;
      const far = Math.hypot(x - start.x, y - start.y);
      if (far < least) [best, least] = [rect, far];
    }
  }
  return best;
}
