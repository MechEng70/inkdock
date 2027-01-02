// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The ink of Markup as a picture, kept by the graphics card. Each new piece of a
// line is added once and never drawn again, so a full screen costs no more than
// an empty one. Only Undo and the eraser draw lines again, and only where
// something was taken away. Sizes here are real pixels, not GNOME's points.

import Cogl from "gi://Cogl";
import { overlap } from "./geometry.js";
import { HIGHLIGHTER } from "./inks.js";

// The distance to a line that gets wider or thinner, for smooth edges. Where two
// pieces meet, both cover a part of the same pixels there. Added to each other they
// would be too dark, and every joint a dot. So a piece only adds what it has more
// than the one before.
const NEEDS = `
uniform vec4 ink;
float inkdock_cover(vec2 place, vec2 from, vec2 to, float first, float last) {
  vec2 way = to - from;
  vec2 here = place - from;
  float part = clamp(dot(here, way) / max(dot(way, way), 0.0001), 0.0, 1.0);
  float gap = length(here - way * part) - mix(first, last, part);
  return clamp(0.5 - gap, 0.0, 1.0);
}
`;
const DRAW = `
vec2 place = cogl_tex_coord_in[0].xy;
vec2 before = cogl_tex_coord_in[0].zw;
vec2 from = cogl_tex_coord_in[1].xy;
vec2 to = cogl_tex_coord_in[1].zw;
vec3 radii = cogl_tex_coord_in[2].xyz;
float old = inkdock_cover(place, before, from, radii.x, radii.y);
float now = inkdock_cover(place, from, to, radii.y, radii.z);
cogl_color_out = ink * max(now - old, 0.0) / max(1.0 - old, 0.001);
`;
// For each corner: its place, where the piece before began, both ends of this one,
// and the radii at these three.
const NUMBERS = 11;
const STRIDE = NUMBERS * Float32Array.BYTES_PER_ELEMENT;
const PARTS = [
  ["cogl_position_in", 0, 2],
  ["cogl_tex_coord0_in", 0, 4],
  ["cogl_tex_coord1_in", 4, 4],
  ["cogl_tex_coord2_in", 8, 3],
];
const CORNERS = 6; // Two triangles for each piece.
const NOTHING = -2; // A radius that covers no pixel, not even in part.

const cogl = () => global.stage.context.get_backend().get_cogl_context();

class Picture {
  constructor(width, height) {
    this.texture = Cogl.Texture2D.new_with_size(cogl(), width, height);
    this.target = Cogl.Offscreen.new_with_texture(this.texture);
    this.target.allocate();
    this.target.orthographic(0, 0, width, height, -1, 1);
    this.wipe();
  }

  wipe() {
    this.target.clear4f(Cogl.BufferBit.COLOR, 0, 0, 0, 0);
  }

  // Runs `work` so that it changes nothing outside the box.
  within({ x, y, width, height }, work) {
    this.target.push_rectangle_clip(x, y, x + width, y + height);
    try {
      work();
    } finally {
      this.target.pop_clip();
    }
  }
}

export class Paper {
  constructor(width, height) {
    this.size = { width, height };
    this._shapes = new WeakMap();
    this._ink = new Picture(width, height);
    this._brush = Cogl.Pipeline.new(cogl());
    // Cogl looks at this color alone to decide whether anything below can show
    // through. If it is opaque, a piece wipes out what is around it.
    this._brush.set_color(new Cogl.Color({ red: 0, alpha: 128 }));
    // Only to have places inside a piece.
    for (const layer of [0, 1, 2]) this._brush.set_layer_null_texture(layer);
    const snippet = Cogl.Snippet.new(Cogl.SnippetHook.FRAGMENT, NEEDS, null);
    snippet.set_replace(DRAW);
    this._brush.add_snippet(snippet);
    this._color = this._brush.get_uniform_location("ink");
  }

  // The finished ink, and all of a pen's line.
  get texture() {
    return this._ink.texture;
  }

  // The highlighter's line while it is drawn. It is opaque here and has to be
  // shown see-through, so that it gets no darker where it crosses itself. Made
  // when it is first needed, because it takes as much memory as the ink.
  get wetTexture() {
    this._wet ??= new Picture(this.size.width, this.size.height);
    return this._wet.texture;
  }

  // A new piece, as Line.add returned it.
  add(line, { before, from, to }) {
    const picture = line.isSeeThrough ? this._wet : this._ink;
    this._fill(picture, line.color, this._shape([from, to], before));
  }

  // The pen has gone up.
  finish(line) {
    this._shapes.set(line, this._shape(line.points));
    if (line.isSeeThrough) this._dry(line.box);
  }

  // Draws the lines again where something was taken away or brought back.
  redraw(box, lines) {
    if (lines.some((line) => line.isSeeThrough)) void this.wetTexture;
    this._ink.within(box, () => {
      this._ink.wipe();
      for (const line of lines) {
        if (!overlap(line.box, box)) continue;
        if (!this._shapes.has(line))
          this._shapes.set(line, this._shape(line.points));
        const shape = this._shapes.get(line);
        if (line.isSeeThrough) {
          this._fill(this._wet, line.color, shape);
          this._dry(line.box);
        } else {
          this._fill(this._ink, line.color, shape);
        }
      }
    });
  }

  // Adds the highlighter's line to the finished ink.
  _dry(box) {
    const { width, height } = this.size;
    const [left, right] = [box.x, box.x + box.width];
    const [top, bottom] = [box.y, box.y + box.height];
    const pipeline = Cogl.Pipeline.new(cogl());
    pipeline.set_layer_texture(0, this._wet.texture);
    const part = Math.round(HIGHLIGHTER.opacity * 255);
    pipeline.set_color(
      new Cogl.Color({ red: part, green: part, blue: part, alpha: part }),
    );
    this._ink.target.draw_textured_rectangle(
      pipeline,
      left,
      top,
      right,
      bottom,
      left / width,
      top / height,
      right / width,
      bottom / height,
    );
    // Cogl may wait with this, and then the line would be gone already.
    this._ink.target.flush();
    this._wet.within(box, () => this._wet.wipe());
  }

  _fill({ target }, [red, green, blue], shape) {
    this._brush.set_uniform_float(this._color, 4, 1, [red, green, blue, 1]);
    shape.draw(target, this._brush);
  }

  // All pieces between the points, ready for the graphics card. `before` is the
  // point before them, if the line has been drawn up to the first one.
  _shape(points, before = null) {
    const count = Math.max(points.length - 1, 1);
    const data = new Float32Array(count * CORNERS * NUMBERS);
    let at = 0;
    for (let i = 0; i < count; i++) {
      const from = points[i];
      const to = points[i + 1] ?? from;
      const old = points[i - 1] ?? before ?? { ...from, radius: NOTHING };
      const reach = Math.max(from.radius, to.radius) + 1;
      const left = Math.floor(Math.min(from.x, to.x) - reach);
      const top = Math.floor(Math.min(from.y, to.y) - reach);
      const right = Math.ceil(Math.max(from.x, to.x) + reach);
      const bottom = Math.ceil(Math.max(from.y, to.y) + reach);
      const ends = [
        ...[old.x, old.y, from.x, from.y, to.x, to.y],
        ...[old.radius, from.radius, to.radius],
      ];
      for (const [x, y] of [
        [left, top],
        [right, top],
        [left, bottom],
        [left, bottom],
        [right, top],
        [right, bottom],
      ]) {
        data.set([x, y, ...ends], at);
        at += NUMBERS;
      }
    }
    const buffer = Cogl.AttributeBuffer.new(
      cogl(),
      new Uint8Array(data.buffer),
    );
    return Cogl.Primitive.new_with_attributes(
      Cogl.VerticesMode.TRIANGLES,
      count * CORNERS,
      PARTS.map(([name, offset, numbers]) =>
        Cogl.Attribute.new(
          buffer,
          name,
          STRIDE,
          offset * Float32Array.BYTES_PER_ELEMENT,
          numbers,
          Cogl.AttributeType.FLOAT,
        ),
      ),
    );
  }
}
