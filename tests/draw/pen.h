// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// An imitated pen for a private GNOME session. It makes the same events inside
// GNOME Shell that a real pen would, and nothing outside of it: a pen made with
// /dev/uinput would also write on the real desktop.

#pragma once
#include <glib-object.h>

#define FAKE_TYPE_PEN (fake_pen_get_type())
G_DECLARE_FINAL_TYPE(FakePen, fake_pen, FAKE, PEN, GObject)

/**
 * fake_pen_new:
 * @backend: the backend of GNOME Shell
 * @seat: its seat
 * @product: the product number of the device
 *
 * Returns: (transfer full): a pen that GNOME Shell knows about
 */
FakePen *fake_pen_new(GObject *backend, GObject *seat, guint product);
void fake_pen_near(FakePen *pen, gboolean is_near);
void fake_pen_move(FakePen *pen, double x, double y, double pressure);
void fake_pen_tip(FakePen *pen, gboolean is_down);
void fake_pen_eraser(FakePen *pen, gboolean is_eraser);
/**
 * fake_pen_play:
 * @pen: the pen
 * @points: (array length=n): x, y and pressure of each point, one after another
 * @n: how many numbers
 * @interval: microseconds between two points
 *
 * Moves the pen from a thread of its own, as a real one does.
 */
void fake_pen_play(FakePen *pen, const double *points, gsize n, guint interval);
/**
 * fake_pen_get_times:
 * @pen: the pen
 * @n: (out): how many
 *
 * Returns: (array length=n) (transfer none): when each point was sent
 */
const gint64 *fake_pen_get_times(FakePen *pen, gsize *n);
/**
 * fake_pen_watch:
 * @pen: the pen
 * @stage: everything GNOME Shell draws
 *
 * Emits `shown` with the time whenever a picture has reached the screen.
 */
void fake_pen_watch(FakePen *pen, GObject *stage);
gboolean fake_pen_is_playing(FakePen *pen);
/**
 * fake_pen_look:
 * @framebuffer: what is being painted
 * @x: left
 * @y: top
 * @width: width
 * @height: height
 * @n: (out): how many bytes
 *
 * Returns: (array length=n) (transfer full): red, green, blue, alpha
 */
guint8 *fake_pen_look(GObject *framebuffer, int x, int y, int width, int height,
                      gsize *n);
