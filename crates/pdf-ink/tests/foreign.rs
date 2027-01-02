// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Clouds, lines and texts that other programs added to a drawing. They have to
//! stay as they are, also below new ink.

// Helpers here are test code too, but clippy only exempts the tests themselves.
#![allow(clippy::unwrap_used)]

mod support;

use ink_core::{Point, Rect, placement::Matrix, sketch::Color};
use pdf_ink::{HIGHLIGHTER, INK, Mark, insert};
use support::*;
use test_pdfs::{DRAWING_NOTES, drawing_notes, shown_at};

const RED: Color = Color(224, 27, 36);
/// The space of the page itself, without turning.
const PLAIN: Matrix = Matrix {
    a: 1.0,
    b: 0.0,
    c: 0.0,
    d: 1.0,
    e: 0.0,
    f: 0.0,
};

fn bar(x0: f64, y0: f64, x1: f64, y1: f64, color: Color, darkens: bool) -> (Rect, Mark) {
    let p = Point::new;
    let mark = Mark {
        page: 0,
        shapes: vec![vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]],
        to_page: PLAIN,
        color,
        darkens,
    };
    (Rect { x0, y0, x1, y1 }, mark)
}

/// A pen line, a highlighter and a signature across each of the four.
fn across() -> Vec<(Rect, Mark)> {
    DRAWING_NOTES
        .iter()
        .flat_map(|(_, r, _)| {
            let [x0, y0, x1, y1] = r.map(f64::from);
            let middle = f64::midpoint(y0, y1);
            [
                bar(
                    x0 - 20.0,
                    middle - 7.0,
                    x1 + 20.0,
                    middle + 7.0,
                    HIGHLIGHTER,
                    true,
                ),
                bar(x0 + 30.0, y0 - 10.0, x0 + 34.0, y1 + 10.0, RED, false),
                bar(x0 + 60.0, y0 - 10.0, x0 + 66.0, y1 + 10.0, INK, false),
            ]
        })
        .collect()
}

/// How many points of a picture have a color, inside a part of the page.
fn count(picture: &Picture, degrees: u16, r: [u32; 4], want: [u8; 3]) -> usize {
    let [x0, y0, x1, y1] = r.map(|v| v * 2);
    (x0..x1)
        .flat_map(|x| (y0..y1).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let at = shown_at(
                degrees,
                f64::from(x) / 2.0 + 0.25,
                f64::from(y) / 2.0 + 0.25,
            );
            let got = picture.color_at(at.0, at.1);
            got.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 12)
        })
        .count()
}

fn marks_of_others_stay(degrees: u16, have_looks: bool) {
    let what = format!("turned by {degrees}, own looks: {have_looks}");
    let bytes = drawing_notes(degrees, have_looks);
    let others = contents_of(&bytes, 0);
    assert_eq!(others.len(), 4, "{what}");
    assert!(others.iter().all(|o| o.contains("/AP") == have_looks));
    let before = draw(&bytes, None, 0);
    for (kind, r, color) in DRAWING_NOTES {
        let n = count(&before, degrees, r, color);
        assert!(n > 300, "{what}: {kind} is not shown, {n}");
    }

    let (places, marks): (Vec<_>, Vec<_>) = across().into_iter().unzip();
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    qpdf_ok(&out, "");
    let now = contents_of(&out, 0);
    assert_eq!(now[..4], others, "{what}");
    // All ink is above them, so it is in stamps: one for the four lines of the
    // highlighter, and one for each other mark.
    assert_eq!(now.len(), 4 + 1 + 8, "{what}");

    // Beside the new ink every point is as before.
    let after = draw(&out, None, 0);
    assert_eq!(after.pixels.len(), before.pixels.len());
    for x in 0..1224 {
        for y in 0..1584 {
            let (x, y) = (f64::from(x) / 2.0 + 0.25, f64::from(y) / 2.0 + 0.25);
            let is_inked = places
                .iter()
                .any(|p| x > p.x0 - 1.0 && x < p.x1 + 1.0 && y > p.y0 - 1.0 && y < p.y1 + 1.0);
            let at = shown_at(degrees, x, y);
            assert!(
                is_inked || before.color_at(at.0, at.1) == after.color_at(at.0, at.1),
                "{what}: changed at {x} {y}"
            );
        }
    }
    // Pen and signature are shown where they cross, and below the highlighter the
    // mark of the other program can still be seen.
    for (kind, r, color) in DRAWING_NOTES {
        let [x0, y0, _, y1] = r.map(f64::from);
        for (x, want) in [(x0 + 32.0, [224, 27, 36]), (x0 + 63.0, [10, 10, 41])] {
            for y in [
                y0 - 5.0,
                y0 + 2.0,
                f64::midpoint(y0, y1),
                y1 - 2.0,
                y1 + 5.0,
            ] {
                let at = shown_at(degrees, x, y);
                let got = after.color_at(at.0, at.1);
                assert!(
                    got.iter()
                        .zip(want)
                        .all(|(a, b): (&u8, u8)| a.abs_diff(b) < 4),
                    "{what}, {kind}: {got:?} at {x} {y}"
                );
            }
        }
        let Color(r1, g1, b1) = HIGHLIGHTER;
        let mut below = color;
        for (b, h) in below.iter_mut().zip([r1, g1, b1]) {
            *b = (f64::from(*b) * 0.6 + f64::from(h) * 0.4).round() as u8;
        }
        let n = count(&after, degrees, r, below);
        assert!(n > 20, "{what}: {kind} is gone below the highlighter, {n}");
    }
}

#[test]
fn marks_with_a_look_of_their_own_stay() {
    for degrees in [0, 90, 180, 270] {
        marks_of_others_stay(degrees, true);
    }
}

/// The PDF program draws these from their color and corners. InkDock must not add
/// a look, because then others would show Poppler's idea of them.
#[test]
fn marks_without_a_look_stay() {
    for degrees in [0, 90, 180, 270] {
        marks_of_others_stay(degrees, false);
    }
}

/// For a look at them in other PDF programs, with `INKDOCK_TEST_FILES=<folder>`.
#[test]
fn files_for_other_programs() {
    let Some(folder) = std::env::var_os("INKDOCK_TEST_FILES") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    let (_, marks): (Vec<_>, Vec<_>) = across().into_iter().unzip();
    for (name, have_looks) in [("looks", true), ("no-looks", false)] {
        let bytes = drawing_notes(270, have_looks);
        let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
        std::fs::write(folder.join(format!("notes-{name}.pdf")), bytes).unwrap();
        std::fs::write(folder.join(format!("notes-{name}-signed.pdf")), out).unwrap();
    }
}
