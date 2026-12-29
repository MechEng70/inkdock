// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Whether a pen is at work, so that a palm does not bring the toolbar. No GNOME
// here, so it can be tested alone.
//
// GNOME says which device was used last whenever that changes. A pen near the
// screen reports all the time. So if a palm touches the screen while the pen is
// near, the pen is back as the last device within milliseconds. InkDock's own
// windows also say when something is drawn in them.

const PAUSE = 500; // Milliseconds. The windows wait as long after the pen.

export class PenWatch {
  constructor(now) {
    this._now = now;
    this._last = -Infinity;
    this._isLast = false;
  }

  // The last used device has changed.
  changed(isPen) {
    this._isLast = isPen;
    if (isPen) this._last = this._now();
  }

  // Something is being drawn.
  wrote() {
    this._last = this._now();
  }

  isAtWork() {
    return this._isLast || this._now() - this._last < PAUSE;
  }
}

// Whether a touch of the tab was meant. A palm rests or slides. A pen has to be
// held still for a moment, because it may be writing there.
export function isTap({ isPen, ms, moved }, isPenAtWork) {
  if (moved > 18) return false;
  if (isPen) return ms >= 400;
  return ms <= 700 && !isPenAtWork;
}
