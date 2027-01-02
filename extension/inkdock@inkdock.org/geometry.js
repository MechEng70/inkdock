// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Rectangles as { x, y, width, height }. No GNOME here, so it can be tested alone.

export const overlap = (a, b) =>
  a.x < b.x + b.width &&
  b.x < a.x + a.width &&
  a.y < b.y + b.height &&
  b.y < a.y + a.height;

// What is left of a screen beside the parts that others keep for themselves. Such
// a part counts for the edge that GNOME thinks it belongs to.
export function leftOver(screen, parts) {
  let [left, top] = [screen.x, screen.y];
  let [right, bottom] = [screen.x + screen.width, screen.y + screen.height];
  const ends = { right, bottom };
  for (const part of parts.filter((p) => overlap(p, screen))) {
    const [x, y] = [part.x + part.width, part.y + part.height];
    const at = {
      left: part.x <= screen.x,
      top: part.y <= screen.y,
      right: x >= ends.right,
      bottom: y >= ends.bottom,
    };
    const isAcross = at.left && at.right;
    const isDown = at.top && at.bottom;
    if (isAcross && !at.top && !at.bottom) continue;
    if (isDown && !isAcross && !at.left && !at.right) continue;
    if (!isAcross && at.left) left = Math.max(left, x);
    else if (at.top && !(isDown && !isAcross)) top = Math.max(top, y);
    else if (!isAcross && at.right) right = Math.min(right, part.x);
    else if (at.bottom) bottom = Math.min(bottom, part.y);
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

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
