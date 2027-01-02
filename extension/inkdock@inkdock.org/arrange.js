// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The screens as a small picture, and what to call them. No GNOME here, so it can
// be tested alone.

// Two of the same kind get their side after the name, more get a number.
export function named(screens) {
  return screens.map((screen) => {
    const same = screens
      .filter((s) => s.name === screen.name)
      .sort((a, b) => a.place.x - b.place.x || a.place.y - b.place.y);
    if (same.length === 1) return screen;
    const words =
      same.length > 2
        ? same.map((_, i) => i + 1)
        : same[0].place.x === same[1].place.x
          ? ["top", "bottom"]
          : ["left", "right"];
    return {
      ...screen,
      name: `${screen.name} (${words[same.indexOf(screen)]})`,
    };
  });
}

// Where each place is in a picture no larger than the room, with a gap between
// them and in the middle of it.
export function pictured(places, room, gap) {
  const left = Math.min(...places.map((p) => p.x));
  const top = Math.min(...places.map((p) => p.y));
  const width = Math.max(...places.map((p) => p.x + p.width)) - left;
  const height = Math.max(...places.map((p) => p.y + p.height)) - top;
  const scale = Math.min(room.width / width, room.height / height);
  const [dx, dy] = [
    (room.width - width * scale) / 2,
    (room.height - height * scale) / 2,
  ];
  return places.map((p) => ({
    x: Math.round(dx + (p.x - left) * scale + gap / 2),
    y: Math.round(dy + (p.y - top) * scale + gap / 2),
    width: Math.round(p.width * scale - gap),
    height: Math.round(p.height * scale - gap),
  }));
}

// The screen that was chosen last, from its own name. Behind another plug it is
// still the same one, unless there are two of its kind, or were in `before`.
export function matching(id, screens, before = []) {
  const exact = screens.find((s) => s.id === id);
  if (exact) return exact;
  const kind = (text) => text.split("|").slice(1).join("|");
  const alike = (all) => all.filter((s) => kind(id) && kind(s.id) === kind(id));
  const same = alike(screens);
  return same.length === 1 && alike(before).length < 2 ? same[0] : null;
}
