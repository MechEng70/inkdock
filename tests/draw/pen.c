// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

#include "pen.h"
#include <graphene.h>

// From the headers of mutter 51, which Fedora only has in mutter-devel.
typedef void Event;
extern Event *clutter_event_motion_new(int flags, gint64 time_us, void *device,
                                       void *tool, int modifiers,
                                       graphene_point_t at,
                                       graphene_point_t delta,
                                       graphene_point_t unaccelerated,
                                       graphene_point_t constrained,
                                       double *axes);
extern Event *clutter_event_button_new(int type, int flags, gint64 time_us,
                                       void *device, void *tool, int modifiers,
                                       graphene_point_t at, int button,
                                       guint32 code, double *axes);
extern Event *clutter_event_proximity_new(int type, int flags, gint64 time_us,
                                          void *device, void *tool);
extern void clutter_event_put(const Event *event);
extern void clutter_event_free(Event *event);
extern GType clutter_input_device_tool_get_type(void);
extern GType clutter_input_device_type_get_type(void);
extern GType clutter_input_device_tool_type_get_type(void);
extern GType clutter_input_capabilities_get_type(void);
extern GType clutter_input_axis_flags_get_type(void);
extern GType clutter_event_type_get_type(void);
extern GType cogl_pixel_format_get_type(void);
extern gboolean cogl_framebuffer_read_pixels(void *framebuffer, int x, int y,
                                             int width, int height, int format,
                                             guint8 *pixels);
enum { AXES = 10, AXIS_X = 1, AXIS_Y = 2, AXIS_PRESSURE = 3 };
enum { TIP = 0x14a };

struct _FakePen {
  GObject parent;
  GObject *device, *tool, *eraser;
  double x, y, pressure;
  gboolean is_down, is_eraser;
  double *points;
  gint64 *times;
  gsize count;
  guint interval;
  gint is_playing;
  GThread *thread;
};
G_DEFINE_TYPE(FakePen, fake_pen, G_TYPE_OBJECT)

static int number(GType type, const char *nick) {
  GTypeClass *c = g_type_class_ref(type);
  int value;
  if (G_IS_ENUM_CLASS(c)) {
    GEnumValue *v = g_enum_get_value_by_nick(G_ENUM_CLASS(c), nick);
    value = v ? v->value : -1;
  } else {
    GFlagsValue *v = g_flags_get_value_by_nick(G_FLAGS_CLASS(c), nick);
    value = v ? (int)v->value : -1;
  }
  if (value < 0) g_error("%s has no %s", g_type_name(type), nick);
  g_type_class_unref(c);
  return value;
}

// The type of a tool cannot be used by itself, so this is one below it.
static GType tool_type(void) {
  static GType type;
  if (!type) {
    GTypeQuery q;
    g_type_query(clutter_input_device_tool_get_type(), &q);
    type = g_type_register_static_simple(q.type, "FakePenTool", q.class_size,
                                         NULL, q.instance_size, NULL, 0);
  }
  return type;
}

static void fake_pen_finalize(GObject *o) {
  FakePen *pen = FAKE_PEN(o);
  if (pen->thread) g_thread_join(pen->thread);
  g_clear_object(&pen->device);
  g_clear_object(&pen->tool);
  g_clear_object(&pen->eraser);
  g_free(pen->points);
  g_free(pen->times);
  G_OBJECT_CLASS(fake_pen_parent_class)->finalize(o);
}
static void fake_pen_class_init(FakePenClass *c) {
  G_OBJECT_CLASS(c)->finalize = fake_pen_finalize;
  g_signal_new("shown", FAKE_TYPE_PEN, G_SIGNAL_RUN_LAST, 0, NULL, NULL, NULL,
               G_TYPE_NONE, 3, G_TYPE_INT64, G_TYPE_INT, G_TYPE_INT);
}
static void fake_pen_init(FakePen *pen) { (void)pen; }

FakePen *fake_pen_new(GObject *backend, GObject *seat, guint product) {
  FakePen *pen = g_object_new(FAKE_TYPE_PEN, NULL);
  pen->device = g_object_new(
      g_type_from_name("MetaInputDeviceNative"), "backend", backend, "name",
      "Imitated pen", "seat", seat, "device-type", number(clutter_input_device_type_get_type(), "tablet-device"),
      "capabilities", number(clutter_input_capabilities_get_type(), "tablet-tool"),
      "vendor-id", 0x04f3, "product-id", product, NULL);
  pen->tool = g_object_new(
      tool_type(), "type", number(clutter_input_device_tool_type_get_type(), "pen"),
      "serial", (guint64)product, "id", (guint64)1, "axes",
      number(clutter_input_axis_flags_get_type(), "pressure"), NULL);
  pen->eraser = g_object_new(
      tool_type(), "type", number(clutter_input_device_tool_type_get_type(), "eraser"),
      "serial", (guint64)product, "id", (guint64)2, "axes",
      number(clutter_input_axis_flags_get_type(), "pressure"), NULL);
  g_signal_emit_by_name(seat, "device-added", pen->device);
  return pen;
}

// Turns the pen around. Only while it is away from the screen.
void fake_pen_eraser(FakePen *pen, gboolean is_eraser) {
  if (is_eraser == pen->is_eraser) return;
  pen->is_eraser = is_eraser;
  GObject *other = pen->tool;
  pen->tool = pen->eraser;
  pen->eraser = other;
}

static void put(Event *event) {
  clutter_event_put(event);
  clutter_event_free(event);
}

static double *axes(FakePen *pen) {
  double *a = g_new0(double, AXES);
  a[AXIS_X] = pen->x;
  a[AXIS_Y] = pen->y;
  a[AXIS_PRESSURE] = pen->is_down ? pen->pressure : 0;
  return a;
}

void fake_pen_near(FakePen *pen, gboolean is_near) {
  static int in, out;
  if (!in) {
    in = number(clutter_event_type_get_type(), "proximity-in");
    out = number(clutter_event_type_get_type(), "proximity-out");
  }
  put(clutter_event_proximity_new(is_near ? in : out, 0, g_get_monotonic_time(),
                                  pen->device, pen->tool));
}

static void send_move(FakePen *pen, gint64 now) {
  graphene_point_t at = {(float)pen->x, (float)pen->y}, none = {0, 0};
  put(clutter_event_motion_new(0, now, pen->device, pen->tool,
                               pen->is_down ? 1 << 8 : 0, at, none, none, none,
                               axes(pen)));
}

void fake_pen_move(FakePen *pen, double x, double y, double pressure) {
  pen->x = x;
  pen->y = y;
  pen->pressure = pressure;
  send_move(pen, g_get_monotonic_time());
}

void fake_pen_tip(FakePen *pen, gboolean is_down) {
  static int press, release;
  graphene_point_t at = {(float)pen->x, (float)pen->y};
  if (!press) {
    press = number(clutter_event_type_get_type(), "button-press");
    release = number(clutter_event_type_get_type(), "button-release");
  }
  pen->is_down = is_down;
  put(clutter_event_button_new(is_down ? press : release, 0,
                               g_get_monotonic_time(), pen->device, pen->tool,
                               is_down ? 1 << 8 : 0, at, 1, TIP, axes(pen)));
}

static gpointer play(gpointer data) {
  FakePen *pen = data;
  gint64 start = g_get_monotonic_time();
  for (gsize i = 0; i < pen->count; i++) {
    gint64 wait = start + (gint64)(i + 1) * pen->interval - g_get_monotonic_time();
    if (wait > 0) g_usleep(wait);
    pen->x = pen->points[3 * i];
    pen->y = pen->points[3 * i + 1];
    pen->pressure = pen->points[3 * i + 2];
    pen->times[i] = g_get_monotonic_time();
    send_move(pen, pen->times[i]);
  }
  g_atomic_int_set(&pen->is_playing, FALSE);
  return NULL;
}

void fake_pen_play(FakePen *pen, const double *points, gsize n, guint interval) {
  if (pen->thread) g_thread_join(pen->thread);
  g_free(pen->points);
  g_free(pen->times);
  pen->points = g_memdup2(points, n * sizeof(double));
  pen->count = n / 3;
  pen->times = g_new0(gint64, pen->count);
  pen->interval = interval;
  g_atomic_int_set(&pen->is_playing, TRUE);
  pen->thread = g_thread_new("pen", play, pen);
}

const gint64 *fake_pen_get_times(FakePen *pen, gsize *n) {
  *n = pen->count;
  return pen->times;
}

// ClutterFrameInfo begins with two counters and then has the time. Each screen
// has its own pictures, so the place of the screen is told, too.
void clutter_stage_view_get_layout(gpointer view, int *place);
static void presented(gpointer stage, gpointer view, const gint64 *info,
                      gpointer pen) {
  (void)stage;
  int place[4];
  clutter_stage_view_get_layout(view, place);
  g_signal_emit_by_name(pen, "shown", info[2], place[0], place[1]);
}
void fake_pen_watch(FakePen *pen, GObject *stage) {
  g_signal_connect_object(stage, "presented", G_CALLBACK(presented), pen, 0);
}

gboolean fake_pen_is_playing(FakePen *pen) {
  return g_atomic_int_get(&pen->is_playing);
}

guint8 *fake_pen_look(GObject *framebuffer, int x, int y, int width, int height,
                      gsize *n) {
  static int format;
  guint8 *pixels = g_malloc0((gsize)width * height * 4);
  if (!format) format = number(cogl_pixel_format_get_type(), "rgba-8888-pre");
  cogl_framebuffer_read_pixels(framebuffer, x, y, width, height, format, pixels);
  *n = (gsize)width * height * 4;
  return pixels;
}
