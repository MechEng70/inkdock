// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// How large things on a screen really are. No GNOME here, so it can be tested
// alone.

const FINGER = 9; // Millimetres.
// What a screen has if nobody knows its size, and what no real one goes beyond.
const USUAL = 6;
const [LEAST, MOST] = [2, 20];

// Width and height in millimetres from what the screen says about itself, its
// EDID, or null. The first long description has them exactly.
export function sizeFromEdid(bytes) {
  if (bytes.length < 128) return null;
  const exact = [
    bytes[66] + ((bytes[68] & 0xf0) << 4),
    bytes[67] + ((bytes[68] & 0x0f) << 8),
  ];
  // Without a clock it is a text and no size. The other one is in centimetres.
  const hasExact = bytes[54] + bytes[55] > 0;
  const rough = [bytes[21] * 10, bytes[22] * 10];
  // Some only say 16 to 9 there, also as 160 and 90. GNOME knows that too.
  const isShape = ([w, h]) => w === 160 && (h === 90 || h === 100);
  const isReal = (size) =>
    !isShape(size) && size.every((mm) => mm >= 50 && mm <= 3000);
  return [...(hasExact ? [exact] : []), rough].find(isReal) ?? null;
}

// GNOME's points in a millimetre. From corner to corner, because a screen can be
// turned.
export function pointsPerMm({ width, height }, size) {
  if (!size) return USUAL;
  const found = Math.hypot(width, height) / Math.hypot(...size);
  return Math.min(Math.max(found, LEAST), MOST);
}

// The sizes of the toolbar on the main screen, in points: as on the lower screen,
// but larger where a finger needs that. `edge` is what a slider's frame takes.
export function mainSizes(perMm) {
  const finger = Math.ceil(FINGER * perMm);
  const edge = 4;
  return {
    column: Math.max(88, finger),
    button: Math.max(96, finger),
    slider: Math.max(60, finger + edge),
    gap: 8,
    tab: Math.max(56, finger),
  };
}
