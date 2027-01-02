// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turns a sketch into a PNG or SVG, trimmed to its ink.
//!
//! A sketch is measured in the pixels GNOME counts in, of which a screen has
//! `per_mm` in a millimetre.

use std::{fmt::Write as _, rc::Rc};

use gtk::cairo;
use ink_core::{
    Rect,
    sketch::{Color, Line},
};

use crate::signing_box::fill;

/// Free space around the ink, in millimetres.
const MARGIN: f64 = 3.0;
/// 300 dots per inch, for files and for copying in high resolution.
pub const FINE: f64 = 300.0 / 25.4;
/// A picture never gets larger than this, which takes 200 MB of memory while it
/// is made. A drawing over the whole canvas in high resolution would be 75
/// million. Other programs have to open it too.
const MAX_PIXELS: f64 = 50_000_000.0;
/// The drawing library cannot make a picture with a longer side.
const MAX_SIDE: f64 = 32_000.0;

/// The bytes of a file.
pub struct Exported {
    pub data: Vec<u8>,
    /// It has less detail than was asked for, because the drawing is so large.
    pub is_coarser: bool,
}

pub struct Export<'a> {
    pub lines: &'a [Rc<Line>],
    pub per_mm: f64,
    pub transparent: bool,
}

impl Export<'_> {
    /// The ink and its margin. `None` without ink.
    fn area(&self) -> Option<Rect> {
        let margin = MARGIN * self.per_mm;
        let ink = self
            .lines
            .iter()
            .map(|l| l.bounds)
            .reduce(|a, b| a.union(&b))?;
        Some(Rect {
            x0: ink.x0 - margin,
            y0: ink.y0 - margin,
            x1: ink.x1 + margin,
            y1: ink.y1 + margin,
        })
    }

    /// A PNG with `dots` in a millimetre, for a screen that has `screen`.
    pub fn png(&self, dots: f64, screen: f64) -> Option<Exported> {
        let area = self.area()?;
        // Less fine rather than cut off.
        let (wide, high) = (
            area.width() * dots / self.per_mm,
            area.height() * dots / self.per_mm,
        );
        let part = (MAX_PIXELS / (wide * high))
            .sqrt()
            .min(MAX_SIDE / wide.max(high))
            .min(1.0);
        let dots = dots * part;
        let scale = dots / self.per_mm;
        let pixels = |v: f64| (v * scale).ceil().max(1.0) as i32;
        let (width, height) = (pixels(area.width()), pixels(area.height()));
        let paint = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)?;
            let cr = cairo::Context::new(&surface)?;
            if !self.transparent {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.paint()?;
            }
            cr.scale(scale, scale);
            cr.translate(-area.x0, -area.y0);
            paint_lines(&cr, self.lines)?;
            drop(cr);
            let mut out = Vec::new();
            surface.write_to_png(&mut out)?;
            Ok(out)
        };
        let png = paint().ok()?;
        Some(Exported {
            data: with_size(&png, (width as u32, height as u32), dots, dots / screen),
            is_coarser: part < 1.0,
        })
    }

    pub fn svg(&self) -> Option<String> {
        let area = self.area()?;
        let (w, h) = (area.width(), area.height());
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.2}mm\" height=\"{:.2}mm\" \
             viewBox=\"0 0 {w:.2} {h:.2}\">\n",
            w / self.per_mm,
            h / self.per_mm,
        );
        if !self.transparent {
            let _ = writeln!(
                out,
                "<rect width=\"{w:.2}\" height=\"{h:.2}\" fill=\"#ffffff\"/>"
            );
        }
        for line in self.lines {
            let Color(r, g, b) = line.color;
            let _ = write!(out, "<path fill=\"#{r:02x}{g:02x}{b:02x}\" d=\"");
            for shape in &line.shapes {
                for (i, p) in shape.iter().enumerate() {
                    let command = if i == 0 { 'M' } else { 'L' };
                    let _ = write!(out, "{command}{:.2} {:.2}", p.x - area.x0, p.y - area.y0);
                }
                out.push('Z');
            }
            out.push_str("\"/>\n");
        }
        out.push_str("</svg>\n");
        Some(out)
    }
}

pub fn paint_lines(cr: &cairo::Context, lines: &[Rc<Line>]) -> Result<(), cairo::Error> {
    lines.iter().try_for_each(|l| paint_line(cr, l))
}

pub fn paint_line(cr: &cairo::Context, line: &Line) -> Result<(), cairo::Error> {
    let part = |v: u8| f64::from(v) / 255.0;
    let Color(r, g, b) = line.color;
    cr.set_source_rgb(part(r), part(g), part(b));
    fill(cr, &line.shapes)
}

/// Adds how large the picture is meant to be shown, in the two ways that apps
/// look for. It has `dots` in a millimetre, and `scale` of them go into one
/// pixel of the screen.
///
/// Office programs read the resolution in pHYs, and show the sketch in the
/// millimetres it was drawn in. Browsers ignore that and show every pixel, so
/// a sketch with the screen's own pixels is as large as it was drawn. Firefox
/// follows the resolution in Exif, but only if it agrees with the size written
/// beside it. Chrome does not, and shows a finer picture larger.
fn with_size(png: &[u8], (width, height): (u32, u32), dots: f64, scale: f64) -> Vec<u8> {
    // The signature, then the header chunk with its length, name and checksum.
    const HEADER: usize = 8 + 12 + 13;
    let (head, rest) = png.split_at(HEADER.min(png.len()));
    let mut out = head.to_vec();
    let per_metre = (dots * 1000.0).round() as u32;
    let mut size = Vec::new();
    size.extend(per_metre.to_be_bytes());
    size.extend(per_metre.to_be_bytes());
    size.push(1); // Pixels per metre.
    out.extend(chunk(*b"pHYs", &size));
    out.extend(chunk(*b"eXIf", &exif(width, height, scale)));
    out.extend(rest);
    out
}

fn exif(width: u32, height: u32, scale: f64) -> Vec<u8> {
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    const FRACTION: u16 = 5;
    let shown = |v: u32| (f64::from(v) / scale).round().max(1.0) as u32;
    let (shown_width, shown_height) = (shown(width), shown(height));
    let mut out = Vec::new();
    let entry = |out: &mut Vec<u8>, tag: u16, kind: u16, value: [u8; 4]| {
        out.extend(tag.to_be_bytes());
        out.extend(kind.to_be_bytes());
        out.extend(1_u32.to_be_bytes());
        out.extend(value);
    };
    // Two lists of entries, then the two fractions. A list is a count, 12 bytes
    // for each entry, and where the next one is.
    let second = 8 + 2 + 4 * 12 + 4;
    let fractions = second + 2 + 2 * 12 + 4;
    out.extend(b"MM\0\x2a");
    out.extend(8_u32.to_be_bytes());
    out.extend(4_u16.to_be_bytes());
    entry(&mut out, 0x011a, FRACTION, u32::to_be_bytes(fractions));
    entry(&mut out, 0x011b, FRACTION, u32::to_be_bytes(fractions + 8));
    entry(&mut out, 0x0128, SHORT, [0, 2, 0, 0]); // Per inch.
    entry(&mut out, 0x8769, LONG, u32::to_be_bytes(second));
    out.extend(0_u32.to_be_bytes());
    out.extend(2_u16.to_be_bytes());
    entry(&mut out, 0xa002, LONG, shown_width.to_be_bytes());
    entry(&mut out, 0xa003, LONG, shown_height.to_be_bytes());
    out.extend(0_u32.to_be_bytes());
    // 72 is the resolution at which a picture is shown pixel by pixel.
    for (pixels, shown) in [(width, shown_width), (height, shown_height)] {
        out.extend((pixels * 72).to_be_bytes());
        out.extend(shown.to_be_bytes());
    }
    out
}

fn chunk(name: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut body = name.to_vec();
    body.extend(data);
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(&body);
    out.extend(checksum(&body).to_be_bytes());
    out
}

/// The CRC-32 that PNG uses.
fn checksum(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |c, _| {
            (c >> 1) ^ (0xedb8_8320 * (c & 1))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_core::{
        PenStyle, Sample,
        sketch::{Pen, Sketch},
    };

    /// The real lower screen.
    const PER_MM: f64 = 1920.0 / 310.0;

    /// A red line of 100 mm and a blue one above it, 20 mm apart, each 1 mm wide.
    fn sketch() -> Sketch {
        let mut s = Sketch::default();
        for (y, color) in [
            (300.0, Color(200, 0, 0)),
            (300.0 - 20.0 * PER_MM, Color(0, 0, 200)),
        ] {
            s.start_line(Pen {
                color,
                style: PenStyle {
                    min_width: PER_MM,
                    max_width: PER_MM,
                },
            });
            for x in [500.0, 500.0 + 99.0 * PER_MM] {
                s.add(Sample {
                    x,
                    y,
                    pressure: 0.5,
                });
            }
            s.end_line();
        }
        s
    }

    fn picture(s: &Sketch, transparent: bool) -> (Vec<u8>, cairo::ImageSurface) {
        let png = Export {
            lines: s.lines(),
            per_mm: PER_MM,
            transparent,
        }
        .png(FINE, PER_MM)
        .unwrap()
        .data;
        let surface = cairo::ImageSurface::create_from_png(&mut png.as_slice()).unwrap();
        (png, surface)
    }

    /// Blue, green, red, alpha.
    fn pixel(s: &mut cairo::ImageSurface, x: usize, y: usize) -> [u8; 4] {
        let stride = s.stride() as usize;
        let data = s.data().unwrap();
        data[y * stride + x * 4..][..4].try_into().unwrap()
    }

    fn mm(v: f64) -> usize {
        (v * FINE) as usize
    }

    #[test]
    fn is_trimmed_to_the_ink_with_a_small_margin() {
        let (_, mut p) = picture(&sketch(), false);
        // 100 mm and 21 mm of ink, 3 mm on every side.
        assert!((f64::from(p.width()) / FINE - 106.0).abs() < 0.2);
        assert!((f64::from(p.height()) / FINE - 27.0).abs() < 0.2);
        let blue = pixel(&mut p, mm(50.0), mm(3.5));
        assert!(blue[0] > 190 && blue[2] < 10, "{blue:?}");
        let red = pixel(&mut p, mm(50.0), mm(23.5));
        assert!(red[2] > 190 && red[0] < 10, "{red:?}");
        assert_eq!(pixel(&mut p, mm(50.0), mm(2.5)), [255; 4]);
    }

    #[test]
    fn the_background_is_white_or_nothing() {
        for (transparent, wanted) in [(false, [255; 4]), (true, [0; 4])] {
            let (_, mut p) = picture(&sketch(), transparent);
            assert_eq!(pixel(&mut p, 0, 0), wanted);
            assert_eq!(pixel(&mut p, mm(50.0), mm(3.5))[3], 255);
        }
    }

    #[test]
    fn states_its_size_once_in_each_way() {
        let (png, p) = picture(&sketch(), false);
        let find = |name: &[u8]| {
            let at: Vec<_> = (0..png.len() - 4)
                .filter(|&i| &png[i..i + 4] == name)
                .collect();
            assert_eq!(at.len(), 1);
            at[0] + 4
        };
        let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        let physical = find(b"pHYs");
        assert_eq!((number(physical), png[physical + 8]), (11811, 1));
        // As a browser reads it: pixels * 72 / resolution is the shown size.
        let exif = find(b"eXIf");
        let fractions = exif + 92;
        let shown = f64::from(p.width()) * 72.0 * f64::from(number(fractions + 4))
            / f64::from(number(fractions));
        assert!((shown / PER_MM - 106.0).abs() < 0.3, "{shown}");
        assert_eq!(number(exif + 62 + 2 + 8), shown.round() as u32);
        // From the PNG standard: the checksum of the last, empty chunk.
        assert_eq!(checksum(b"IEND"), 0xae42_6082);
    }

    #[test]
    fn with_the_pixels_of_a_screen_it_is_as_large_as_it_was_drawn() {
        // Drawn on one screen, copied on another with more pixels.
        for screen in [PER_MM, 7.5] {
            let s = sketch();
            let export = Export {
                lines: s.lines(),
                per_mm: PER_MM,
                transparent: false,
            };
            let png = export.png(screen, screen).unwrap().data;
            let p = cairo::ImageSurface::create_from_png(&mut png.as_slice()).unwrap();
            assert!((f64::from(p.width()) / screen - 106.0).abs() < 0.4);
            let at = (0..png.len()).find(|&i| png[i..].starts_with(b"pHYs"));
            let at = at.unwrap() + 4;
            let per_metre = u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
            assert_eq!(per_metre, (screen * 1000.0).round() as u32);
        }
    }

    #[test]
    fn a_huge_drawing_gets_less_detail_and_says_so() {
        let line = |s: &mut Sketch, points: [(f64, f64); 2]| {
            s.start_line(Pen {
                color: Color(0, 0, 0),
                style: PenStyle {
                    min_width: PER_MM,
                    max_width: PER_MM,
                },
            });
            for (x, y) in points {
                s.add(Sample {
                    x: x * PER_MM,
                    y: y * PER_MM,
                    pressure: 0.5,
                });
            }
            s.end_line();
        };
        // The whole canvas, a very long line, and one that is not special.
        for (wide, high, dots, is_coarser) in [
            (890.0, 590.0, FINE, true),
            (890.0, 590.0, PER_MM, false),
            (4000.0, 1.0, FINE, true),
            (890.0, 1.0, FINE, false),
        ] {
            let mut s = Sketch::default();
            line(&mut s, [(0.0, 0.0), (wide, high)]);
            let export = Export {
                lines: s.lines(),
                per_mm: PER_MM,
                transparent: false,
            };
            let png = export.png(dots, PER_MM).unwrap();
            assert_eq!(png.is_coarser, is_coarser, "{wide} by {high}");
            let side = |at: usize| u32::from_be_bytes(png.data[at..at + 4].try_into().unwrap());
            let (w, h) = (f64::from(side(16)), f64::from(side(20)));
            assert!(
                w * h <= MAX_PIXELS * 1.001 && w.max(h) <= MAX_SIDE + 1.0,
                "{w} {h}"
            );
            // Its real size is still right.
            let at = (0..png.data.len()).find(|&i| png.data[i..].starts_with(b"pHYs"));
            let per_mm = f64::from(side(at.unwrap() + 4)) / 1000.0;
            assert!((w / per_mm - wide - 7.0).abs() < 1.0, "{w} {per_mm}");
        }
    }

    #[test]
    fn svg_has_shapes_in_the_right_size_and_no_picture() {
        let s = sketch();
        let export = |transparent| {
            Export {
                lines: s.lines(),
                per_mm: PER_MM,
                transparent,
            }
            .svg()
            .unwrap()
        };
        let svg = export(false);
        assert!(
            svg.contains("width=\"106.0") && svg.contains("height=\"27.0"),
            "{svg}"
        );
        assert_eq!(svg.matches("<path").count(), 2);
        assert!(svg.contains("#c80000") && svg.contains("#0000c8") && svg.contains("<rect"));
        assert!(!svg.contains("<image") && !svg.contains("NaN") && !svg.contains("-"));
        assert!(!export(true).contains("<rect"));
    }

    #[test]
    fn every_color_is_kept_exactly() {
        // Each value of red, green and blue at least once.
        for v in 0..=255_u8 {
            let color = Color(v, v.wrapping_mul(7).wrapping_add(3), 255 - v);
            let mut s = Sketch::default();
            s.start_line(Pen {
                color,
                style: PenStyle {
                    min_width: 2.0 * PER_MM,
                    max_width: 2.0 * PER_MM,
                },
            });
            for x in [0.0, 5.0 * PER_MM] {
                s.add(Sample {
                    x,
                    y: 0.0,
                    pressure: 1.0,
                });
            }
            s.end_line();
            for transparent in [false, true] {
                let export = Export {
                    lines: s.lines(),
                    per_mm: PER_MM,
                    transparent,
                };
                let png = export.png(PER_MM, PER_MM).unwrap().data;
                let mut p = cairo::ImageSurface::create_from_png(&mut png.as_slice()).unwrap();
                let (x, y) = (p.width() as usize / 2, p.height() as usize / 2);
                let Color(r, g, b) = color;
                assert_eq!(pixel(&mut p, x, y), [b, g, r, 255]);
                let wanted = format!("fill=\"#{r:02x}{g:02x}{b:02x}\" d=");
                assert!(export.svg().unwrap().contains(&wanted), "{wanted}");
            }
        }
    }

    #[test]
    fn nothing_without_ink() {
        let export = Export {
            lines: &[],
            per_mm: PER_MM,
            transparent: false,
        };
        assert!(export.png(FINE, PER_MM).is_none() && export.svg().is_none());
    }
}
