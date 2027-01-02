// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Where each button of the toolbar is, and how high the rows are. The toolbar
// has six rows of two places. The brightness takes both places of a row.
//
// `cells` are the twelve places from the top left, each with the id of what is
// there, or null. Used by the toolbar and by the settings window, so this file
// must not import anything from GNOME.

import { BUTTONS } from "./buttons.js";

export const ROWS = 6;
export const COLUMNS = 2;
const PLACES = ROWS * COLUMNS;

export const isWide = (id) => id === "brightness";
export const rowOf = (place) => Math.floor(place / COLUMNS);
const startOf = (row) => row * COLUMNS;
const PAIR = ["camera", "mic"];

const needed = (ids) => ids.length + ids.filter(isWide).length;

// Whether there is a place for all of these.
export const fits = (ids) => needed(ids) <= PLACES;

const empty = () => Array(PLACES).fill(null);

function put(cells, id, place) {
  cells[place] = id;
  if (isWide(id)) cells[place + 1] = id;
}

const isFree = (cells, id, place) =>
  cells[place] === null && (!isWide(id) || cells[place + 1] === null);

const isPlace = (id, place) =>
  Number.isInteger(place) &&
  place >= 0 &&
  place < PLACES &&
  (!isWide(id) || place % COLUMNS === 0);

const inRows = (ids) =>
  ids.flatMap((id, i) => (i % 2 ? [] : [ids.slice(i, i + 2)]));

// The places as long as nobody has moved anything: each group in rows of its
// own, without gaps, and Screen alone at the bottom. Camera and Mic are always
// side by side. If there are too many for that, one of the others is beside
// Screen, but none with a state: a finger that wants Mic must not turn the
// screen off.
function packed(ids) {
  const about = (id) => BUTTONS.find((b) => b.id === id);
  const isLast = (id) => about(id)?.group === "bottom";
  const pair = ids.includes("camera") && ids.includes("mic") ? PAIR : [];
  const inGroup = (group) => {
    const some = ids.filter((id) => about(id)?.group === group);
    const together = pair.filter((id) => some.includes(id));
    const rest = some.filter((id) => !together.includes(id));
    return [...inRows(rest), ...inRows(together)];
  };
  const groups = new Set(
    ids.filter((id) => !isLast(id)).map((id) => about(id)?.group),
  );
  let top = [...groups].flatMap(inGroup);
  let bottom = ids.filter(isLast);
  if (top.length + Math.min(bottom.length, 1) > ROWS) {
    const wide = ids.filter(isWide);
    const rest = ids.filter(
      (id) => !isWide(id) && !isLast(id) && !pair.includes(id),
    );
    const room = ROWS - pair.length / 2 - wide.length - bottom.length;
    if (rest.length > room * COLUMNS) {
      const at = rest.findLastIndex((id) => !about(id)?.hasState);
      bottom = [...bottom, ...rest.splice(at, 1)];
    }
    top = [...inRows(rest), ...inRows(pair), ...wide.map((id) => [id])];
  }
  const cells = empty();
  const show = (row, i) =>
    row.forEach((id, column) => put(cells, id, startOf(i) + column));
  top.forEach(show);
  show(bottom, ROWS - 1);
  return cells;
}

// Frees a row that has only one button, if that can go somewhere else.
function makeRow(cells) {
  for (let from = PLACES - 1; from >= 0; from--) {
    if (cells[from] === null || isWide(cells[from])) continue;
    const beside = from % COLUMNS ? from - 1 : from + 1;
    if (cells[beside] !== null) continue;
    const to = cells.findIndex((id, i) => id === null && i !== beside);
    if (to < 0) return -1;
    cells[to] = cells[from];
    cells[from] = null;
    return startOf(rowOf(from));
  }
  return -1;
}

// The places of the buttons `ids`. `stored` has those that somebody chose, as
// { id: place }, and may be damaged. What has no place there gets the first free
// one. Nothing moves for it, except to make a whole row for the brightness.
export function layout(ids, stored) {
  const shown = [...ids];
  // One of a later version goes first.
  const isNew = (id) => BUTTONS.find((b) => b.id === id)?.isNew;
  while (!fits(shown)) shown.splice(shown.findLastIndex(isNew), 1);
  if (!shown.some((id) => isPlace(id, stored[id]))) return packed(shown);
  const cells = empty();
  const wideFirst = [
    ...shown.filter(isWide),
    ...shown.filter((id) => !isWide(id)),
  ];
  const rest = wideFirst.filter((id) => {
    const place = stored[id];
    if (!isPlace(id, place) || !isFree(cells, id, place)) return true;
    put(cells, id, place);
    return false;
  });
  // The places of hidden ones are taken last.
  const kept = empty();
  for (const [id, place] of Object.entries(stored))
    if (!ids.includes(id) && isPlace(id, place)) put(kept, id, place);
  const free = (id, all) =>
    all[0].findIndex(
      (_, i) => isPlace(id, i) && all.every((some) => isFree(some, id, i)),
    );
  for (const id of rest) {
    let place = free(id, [cells, kept]);
    if (place < 0) place = free(id, [cells]);
    if (place < 0) place = makeRow(cells);
    if (place >= 0) put(cells, id, place);
  }
  return cells;
}

// What to store, so that everything stays where it is now.
export const storedOf = (cells) =>
  Object.fromEntries(
    cells.flatMap((id, i) => (id && cells.indexOf(id) === i ? [[id, i]] : [])),
  );

// The same, and the old places of what is hidden, unless they are taken.
export function remember(stored, cells) {
  const others = Object.entries(stored).filter(
    ([id, place]) =>
      !cells.includes(id) && isPlace(id, place) && isFree(cells, id, place),
  );
  return { ...Object.fromEntries(others), ...storedOf(cells) };
}

// What is at `from` and what is at `to` change places. If the brightness is one
// of them, the two whole rows do.
export function swap(cells, from, to) {
  if (cells[from] === null) return cells;
  const now = [...cells];
  if (!isWide(cells[from]) && !isWide(cells[to])) {
    [now[from], now[to]] = [cells[to], cells[from]];
    return now;
  }
  const [a, b] = [from, to].map((place) => startOf(rowOf(place)));
  for (let i = 0; i < COLUMNS; i++)
    [now[a + i], now[b + i]] = [cells[b + i], cells[a + i]];
  return now;
}

// The place beside `id`, or null at the edge. `way` is up, down, left or right.
export function next(cells, id, way) {
  const place = cells.indexOf(id);
  if (way === "up") return place >= COLUMNS ? place - COLUMNS : null;
  if (way === "down") return place < PLACES - COLUMNS ? place + COLUMNS : null;
  if (isWide(id)) return null;
  const column = place % COLUMNS;
  if (way === "left") return column > 0 ? place - 1 : null;
  return column < COLUMNS - 1 ? place + 1 : null;
}

// Sizes: the usual one in GNOME's points, and the most it may be in real pixels
// of the lower screen. With that, six rows of buttons are never lower than 130
// of its 864 pixels, about 14 mm, whatever its scale. The brightness has 9 mm.
const GAP = [8, 12];
const SLIDER = [60, 90];
const FULL = 96;

// In real pixels. The main screen has its own, see measure.js.
export function lowerSizes(scale) {
  const most = ([points, pixels]) =>
    Math.floor(Math.min(points * scale, pixels));
  const [gap, slider] = [GAP, SLIDER].map(most);
  return { gap, slider, full: Math.floor(FULL * scale) };
}

// `height` of the toolbar in points, and how many pixels a point has. Gives, in
// points, the height of a button and of the gaps, for each row its place or null
// if it is empty, and the largest gap between them. All rows of buttons are
// equally high. Empty rows share what is left over, also those below the last
// button. Otherwise that one would jump to the bottom when the one there is
// hidden. Without an empty row in between, all are at the top.
export function place(cells, height, scale, sizes = lowerSizes(scale)) {
  const { gap, slider, full } = sizes;
  const all = Math.round(height * scale);
  const kinds = Array.from({ length: ROWS }, (_, i) => {
    const row = cells.slice(startOf(i), startOf(i + 1));
    if (row.every((id) => id === null)) return null;
    return row.some(isWide) ? "slider" : "buttons";
  });
  const used = kinds.filter((kind) => kind).length;
  const sliders = kinds.filter((kind) => kind === "slider").length;
  const room = all - gap * (used + 1) - slider * sliders;
  const count = used - sliders;
  const button = count ? Math.min(full, Math.floor(room / count)) : full;

  const last = kinds.findLastIndex((kind) => kind);
  const holes = kinds.filter((kind) => !kind).length;
  let left = room - button * count;
  let holesLeft = holes;
  let y = gap;
  const rows = kinds.map((kind, i) => {
    if (kind) {
      const row = { y, height: kind === "slider" ? slider : button };
      y += row.height + gap;
      return row;
    }
    if (i < last) {
      const part = Math.floor(left / holesLeft);
      left -= part;
      holesLeft -= 1;
      y += part;
    }
    return null;
  });

  let before = gap;
  let free = { y: gap, height: 0 };
  for (const row of [...rows.filter((r) => r), { y: all }]) {
    const space = row.y - gap - before;
    if (space > free.height) free = { y: before, height: space };
    before = row.y + (row.height ?? 0) + gap;
  }
  const inPoints = (part) =>
    part && { y: part.y / scale, height: part.height / scale };
  return {
    button: button / scale,
    gap: gap / scale,
    rows: rows.map(inPoints),
    free: inPoints(free),
  };
}
