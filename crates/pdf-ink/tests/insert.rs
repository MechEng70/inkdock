// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adds ink to every kind of test PDF, draws the result with Poppler and
//! measures where the ink landed.

// Helpers here are test code too, but clippy only exempts the tests themselves.
#![allow(clippy::unwrap_used)]

mod support;

use std::process::Command;

use ink_core::{Point, Rect, sketch::Color};
use pdf_ink::{HIGHLIGHTER, HIGHLIGHTER_STRENGTH, INK, Mark, PdfError, insert, inspect};
use support::*;

const SPOT: Rect = Rect {
    x0: 40.0,
    y0: 60.0,
    x1: 130.0,
    y1: 120.0,
};

fn check(what: &str, bytes: &[u8], password: Option<&str>, page: usize, target: Rect) -> Vec<u8> {
    let out = insert(bytes, password, &[mark(bytes, password, page, target)], &[])
        .unwrap()
        .bytes;
    assert_landed(&draw(&out, password, page), target, what);
    qpdf_ok(&out, password.unwrap_or(""));
    assert_eq!(
        images(&out, password.unwrap_or("")),
        images(bytes, password.unwrap_or("")),
        "{what}"
    );
    out
}

#[test]
fn rotated_and_cropped_pages() {
    for degrees in [0, 90, 180, 270] {
        check(
            &format!("rotated {degrees}"),
            &test_pdfs::rotated(degrees),
            None,
            0,
            SPOT,
        );
        check(
            &format!("cropped {degrees}"),
            &test_pdfs::cropped(degrees),
            None,
            0,
            SPOT,
        );
    }
    check("inherited", &test_pdfs::inherited_rotate(), None, 0, SPOT);
}

#[test]
fn mixed_sizes_and_only_the_chosen_page() {
    let bytes = test_pdfs::mixed_sizes();
    for page in 0..4 {
        let out = check(&format!("mixed {page}"), &bytes, None, page, SPOT);
        for other in (0..4).filter(|&o| o != page) {
            assert!(
                draw(&out, None, other).ink_box().is_none(),
                "ink on page {other} too"
            );
        }
    }
}

#[test]
fn awkward_content() {
    check("unbalanced", &test_pdfs::unbalanced(), None, 0, SPOT);
    check("content array", &test_pdfs::content_array(), None, 0, SPOT);
    check("no resources", &test_pdfs::no_resources(), None, 0, SPOT);
    check("repaired", &test_pdfs::damaged(), None, 0, SPOT);
    check("links", &test_pdfs::javascript_free_links(), None, 0, SPOT);
}

#[test]
fn shared_resources_do_not_leak_to_the_other_page() {
    let bytes = test_pdfs::shared_resources();
    let out = check("shared", &bytes, None, 0, SPOT);
    assert!(draw(&out, None, 1).ink_box().is_none());
}

#[test]
fn several_marks_and_signing_twice() {
    let bytes = test_pdfs::simple();
    let low = Rect {
        x0: 300.0,
        y0: 600.0,
        x1: 390.0,
        y1: 660.0,
    };
    let both = [mark(&bytes, None, 0, SPOT), mark(&bytes, None, 0, low)];
    let once = insert(&bytes, None, &both, &[]).unwrap().bytes;
    let picture = draw(&once, None, 0);
    assert!(
        picture.ink_at(SPOT.x0 + 5.0, SPOT.y0 + 5.0) && picture.ink_at(low.x0 + 5.0, low.y0 + 5.0)
    );

    let first = insert(&bytes, None, &both[..1], &[]).unwrap().bytes;
    let second = insert(&first, None, &[mark(&first, None, 0, low)], &[])
        .unwrap()
        .bytes;
    let picture = draw(&second, None, 0);
    assert!(
        picture.ink_at(SPOT.x0 + 5.0, SPOT.y0 + 5.0) && picture.ink_at(low.x0 + 5.0, low.y0 + 5.0)
    );
}

/// The text field is at [100 600 400 640] with an opaque background, which is
/// painted over page content.
#[test]
fn ink_over_a_form_field_stays_visible_and_the_field_stays() {
    let bytes = test_pdfs::form();
    let over = Rect {
        x0: 120.0,
        y0: 155.0,
        x1: 165.0,
        y1: 185.0,
    };
    let out = check("over a field", &bytes, None, 0, over);
    assert!(contains(&out, "/Stamp"));

    let away = check("beside fields", &bytes, None, 0, SPOT);
    assert!(!contains(&away, "/Stamp"));

    for result in [out, away] {
        let dir = Temp::new();
        let file = dir.write("a.pdf", &result);
        let json = Command::new("qpdf")
            .arg("--json")
            .arg("--json-key=acroform")
            .arg(file)
            .output()
            .unwrap();
        let json = String::from_utf8(json.stdout).unwrap();
        for name in ["name", "agree", "sig"] {
            assert!(
                json.contains(&format!("\"{name}\"")),
                "field {name} is gone"
            );
        }
    }
}

fn contains(bytes: &[u8], needle: &str) -> bool {
    let dir = Temp::new();
    let file = dir.write("a.pdf", bytes);
    let out = Command::new("qpdf")
        .args(["--qdf", "--object-streams=disable"])
        .arg(file)
        .arg("-")
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(needle)
}

/// Text or a list that never ends swallows whatever is added after it.
#[test]
fn a_signature_on_a_cut_off_page_does_not_vanish() {
    for tail in [
        "(abc",
        "(a\\)",
        "[ (a) 3",
        "/P << /A 1",
        "<41",
        "<< /A [ >>",
        // Nothing open, but some programs stop at such an end.
        "100 100 m 300",
        "100 100 m 300 300 l",
        "0.5 0 0",
        "(a)) Tj",
        "/P << /A 1 > > BDC EMC",
        "q QQ 2 0 0 2 0 0 cm Q",
    ] {
        let bytes = test_pdfs::cut_content(tail);
        let out = insert(&bytes, None, &[mark(&bytes, None, 0, SPOT)], &[]).unwrap();
        assert_landed(&draw(&out.bytes, None, 0), SPOT, tail);
        assert!(contains(&out.bytes, "/Stamp"), "{tail}");
    }
    let bytes = test_pdfs::cut_packed_content();
    let out = insert(&bytes, None, &[mark(&bytes, None, 0, SPOT)], &[]).unwrap();
    assert_landed(&draw(&out.bytes, None, 0), SPOT, "packed");
}

/// Ink in the page, ink in a stamp over the field, and ink in the page again.
#[test]
fn ink_in_the_page_and_in_a_stamp_at_once() {
    let bytes = test_pdfs::form();
    let spot = |x0, y0| Rect {
        x0,
        y0,
        x1: x0 + 45.0,
        y1: y0 + 30.0,
    };
    let places = [spot(300.0, 400.0), spot(120.0, 155.0), spot(300.0, 600.0)];
    let marks = places.map(|p| mark(&bytes, None, 0, p));
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    let picture = draw(&out, None, 0);
    for p in places {
        assert!(picture.ink_at(p.x0 + 3.0, p.y0 + 3.0));
    }
    let text = String::from_utf8_lossy(&out);
    assert_eq!(text.matches("/Subtype /Stamp").count(), 1);
}

#[test]
fn a_signature_over_a_note_is_only_on_its_page() {
    let bytes = test_pdfs::shared_box();
    let over = Rect {
        x0: 120.0,
        y0: 155.0,
        x1: 165.0,
        y1: 185.0,
    };
    for (page, other) in [(0, 1), (1, 0)] {
        let out = check("shared notes", &bytes, None, page, over);
        assert!(
            draw(&out, None, other).ink_box().is_none(),
            "ink on page {other} too"
        );
    }
}

#[test]
fn encrypted_files_keep_their_password() {
    let bytes = test_pdfs::encrypted("open", "boss", false).unwrap();
    assert_eq!(inspect(&bytes, None).unwrap_err(), PdfError::Password);
    assert_eq!(inspect(&bytes, Some("no")).unwrap_err(), PdfError::Password);
    assert!(inspect(&bytes, Some("open")).unwrap().encrypted);
    let out = check("encrypted", &bytes, Some("open"), 0, SPOT);
    assert_eq!(inspect(&out, None).unwrap_err(), PdfError::Password);
    assert!(
        inspect(&out, Some("boss")).is_ok(),
        "owner password no longer works"
    );
}

#[test]
fn notices_special_files() {
    let plain = inspect(&test_pdfs::simple(), None).unwrap();
    assert!(!plain.digitally_signed && !plain.encrypted && !plain.xfa && !plain.repaired);
    let signed = test_pdfs::signed().unwrap();
    assert!(inspect(&signed, None).unwrap().digitally_signed);
    check("signed", &signed, None, 0, SPOT);
    // A signature field nobody has signed yet is not a signature.
    assert!(!inspect(&test_pdfs::form(), None).unwrap().digitally_signed);
    assert!(inspect(&test_pdfs::xfa_form(), None).unwrap().xfa);
    assert!(inspect(&test_pdfs::damaged(), None).unwrap().repaired);
    assert_eq!(
        inspect(&test_pdfs::garbage(), None).unwrap_err(),
        PdfError::Damaged
    );
}

#[test]
fn tells_about_damage_found_while_writing() {
    let bytes = test_pdfs::broken_image();
    assert!(!inspect(&bytes, None).unwrap().repaired);
    let marks = [mark(&bytes, None, 0, SPOT)];
    assert!(insert(&bytes, None, &marks, &[]).unwrap().is_damaged);
    for sound in [test_pdfs::simple(), test_pdfs::form()] {
        let marks = [mark(&sound, None, 0, SPOT)];
        assert!(!insert(&sound, None, &marks, &[]).unwrap().is_damaged);
    }
}

#[test]
fn refuses_bad_requests() {
    let bytes = test_pdfs::simple();
    let good = mark(&bytes, None, 0, SPOT);
    assert_eq!(
        insert(&bytes, None, &[], &[]).unwrap_err(),
        PdfError::EmptyInk
    );
    let mut m = good.clone();
    m.page = 7;
    assert_eq!(insert(&bytes, None, &[m], &[]).unwrap_err(), PdfError::Page);
    let mut m = good.clone();
    m.shapes = vec![vec![Point::default()]];
    assert_eq!(
        insert(&bytes, None, &[m], &[]).unwrap_err(),
        PdfError::EmptyInk
    );
    assert!(
        !format!("{good:?}").contains("10.0"),
        "debug output shows ink"
    );
}

#[test]
fn user_unit_is_part_of_the_page_size() {
    let info = inspect(&test_pdfs::user_unit(2.0), None).unwrap();
    assert_eq!(info.pages[0].unwrap().view_size(), (1224.0, 1584.0));
}

#[test]
fn large_files_stay_quick() {
    let bytes = test_pdfs::many_pages(500);
    let start = std::time::Instant::now();
    insert(&bytes, None, &[mark(&bytes, None, 499, SPOT)], &[]).unwrap();
    assert!(start.elapsed().as_secs() < 5);
}

fn bar(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    let p = Point::new;
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// Shapes in points of the page as shown.
fn shown(
    bytes: &[u8],
    password: Option<&str>,
    shapes: Vec<Vec<Point>>,
    color: Color,
    darkens: bool,
) -> Mark {
    let page = inspect(bytes, password).unwrap().pages[0].unwrap();
    Mark {
        page: 0,
        shapes,
        to_page: page.view_to_page(),
        color,
        darkens,
    }
}

fn is_near(got: [u8; 3], want: [u8; 3]) -> bool {
    got.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 4)
}

const RED: Color = Color(224, 27, 36);
const BLUE: Color = Color(28, 95, 214);
/// The yellow of the highlighter on white paper.
const ON_WHITE: [u8; 3] = [255, 245, 153];

#[test]
fn each_mark_has_its_own_color() {
    let bytes = test_pdfs::simple();
    let marks = [
        shown(&bytes, None, vec![bar(20.0, 20.0, 60.0, 60.0)], RED, false),
        shown(&bytes, None, vec![bar(40.0, 20.0, 80.0, 60.0)], BLUE, false),
        shown(&bytes, None, vec![bar(70.0, 20.0, 99.0, 60.0)], RED, false),
    ];
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    let picture = draw(&out, None, 0);
    // The newer one is on top.
    for (x, want) in [(30.0, RED), (50.0, BLUE), (75.0, RED), (90.0, RED)] {
        let Color(r, g, b) = want;
        assert!(is_near(picture.color_at(x, 40.0), [r, g, b]), "{x}");
    }
}

/// Two highlighter lines that cross, above text and a drawing. Every point is
/// compared with the page as it was.
fn check_highlighter(what: &str, bytes: &[u8], password: Option<&str>) -> Vec<u8> {
    let lines = [
        bar(30.0, 150.0, 370.0, 270.0),
        bar(160.0, 30.0, 300.0, 396.0),
    ];
    let marks = lines.map(|l| shown(bytes, password, vec![l], HIGHLIGHTER, true));
    let out = insert(bytes, password, &marks, &[]).unwrap().bytes;
    qpdf_ok(&out, password.unwrap_or(""));
    let (before, after) = (draw(bytes, password, 0), draw(&out, password, 0));
    assert_eq!(before.width, after.width);
    let Color(r, g, b) = HIGHLIGHTER;
    let (mut inside, mut printed) = (0, 0);
    for (i, (old, new)) in before
        .pixels
        .as_chunks::<3>()
        .0
        .iter()
        .zip(after.pixels.as_chunks::<3>().0)
        .enumerate()
    {
        let x = (i % before.width) as f64 * 72.0 / DPI;
        let y = (i / before.width) as f64 * 72.0 / DPI;
        // How far inside a line, less than 0 is outside.
        let depth =
            |x0: f64, y0: f64, x1: f64, y1: f64| (x - x0).min(x1 - x).min(y - y0).min(y1 - y);
        let depth = depth(30.0, 150.0, 370.0, 270.0).max(depth(160.0, 30.0, 300.0, 396.0));
        if depth < -1.0 {
            assert_eq!(old, new, "{what}: changed at {x} {y}");
        } else if depth > 1.0 {
            let mix = |v: u8, c: u8| {
                let v = f64::from(v);
                (v * (1.0 - HIGHLIGHTER_STRENGTH) + f64::from(c) * HIGHLIGHTER_STRENGTH).round()
                    as u8
            };
            let want = [mix(old[0], r), mix(old[1], g), mix(old[2], b)];
            assert!(
                is_near(*new, want),
                "{what}: {new:?}, not {want:?} at {x} {y}"
            );
            inside += 1;
            printed += usize::from(*old != [255; 3]);
        }
    }
    assert!(
        inside > 100_000 && printed > 100,
        "{what}: {inside} {printed}"
    );
    out
}

#[test]
fn what_is_below_a_highlighter_stays_readable() {
    for degrees in [0, 90, 180, 270] {
        check_highlighter(
            &format!("rotated {degrees}"),
            &test_pdfs::rotated(degrees),
            None,
        );
        check_highlighter(
            &format!("cropped {degrees}"),
            &test_pdfs::cropped(degrees),
            None,
        );
    }
    let pdf = test_pdfs::encrypted("open sesame", "owner", true).unwrap();
    check_highlighter("protected", &pdf, Some("open sesame"));
    let out = check_highlighter("plain", &test_pdfs::simple(), None);
    assert!(!contains(&out, "/Stamp"));
    // Only see-through, which every viewer draws alike.
    assert!(!contains(&out, "/Group") && !contains(&out, "/BM"));
}

/// Whatever the order of the marks, the highlighter is at the bottom.
#[test]
fn the_highlighter_is_below_pen_and_signature() {
    let bytes = test_pdfs::simple();
    let marks = [
        shown(&bytes, None, vec![bar(20.0, 20.0, 60.0, 60.0)], RED, false),
        shown(
            &bytes,
            None,
            vec![bar(10.0, 30.0, 99.0, 50.0)],
            HIGHLIGHTER,
            true,
        ),
        shown(&bytes, None, vec![bar(50.0, 20.0, 80.0, 60.0)], INK, false),
    ];
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    let picture = draw(&out, None, 0);
    for (x, want) in [
        (15.0, ON_WHITE),
        (30.0, [224, 27, 36]),
        (55.0, [10, 10, 41]),
        (70.0, [10, 10, 41]),
        (90.0, ON_WHITE),
    ] {
        let got = picture.color_at(x, 40.0);
        assert!(is_near(got, want), "{got:?} at {x}");
    }
}

/// The note is gray and above the page, so the mark has to be a stamp.
#[test]
fn a_note_below_a_highlighter_stays_readable() {
    let bytes = test_pdfs::shared_box();
    let line = vec![bar(50.0, 160.0, 300.0, 180.0)];
    let out = insert(
        &bytes,
        None,
        &[shown(&bytes, None, line, HIGHLIGHTER, true)],
        &[],
    )
    .unwrap()
    .bytes;
    assert!(contains(&out, "/Stamp"));
    let picture = draw(&out, None, 0);
    for (x, want) in [(60.0, ON_WHITE), (290.0, [209, 199, 107])] {
        let got = picture.color_at(x, 170.0);
        assert!(is_near(got, want), "{got:?} at {x}");
    }
}

/// Files before version 1.4 had nothing that is see-through.
#[test]
fn a_highlighter_raises_an_old_version() {
    let mut bytes = test_pdfs::simple();
    bytes[..8].copy_from_slice(b"%PDF-1.3");
    let pen = shown(&bytes, None, vec![bar(20.0, 20.0, 60.0, 60.0)], RED, false);
    let out = insert(&bytes, None, std::slice::from_ref(&pen), &[])
        .unwrap()
        .bytes;
    assert!(out.starts_with(b"%PDF-1.3"));
    let marker = Mark {
        darkens: true,
        ..pen
    };
    let out = insert(&bytes, None, &[marker], &[]).unwrap().bytes;
    assert!(out.starts_with(b"%PDF-1.4"));
}

/// Only lines of the same color on the same page are filled together.
#[test]
fn highlighter_lines_keep_their_color_and_page() {
    let bytes = test_pdfs::mixed_sizes();
    let line = |page: usize, y: f64, color: Color| {
        let geometry = inspect(&bytes, None).unwrap().pages[page].unwrap();
        Mark {
            page,
            shapes: vec![bar(20.0, y, 99.0, y + 20.0)],
            to_page: geometry.view_to_page(),
            color,
            darkens: true,
        }
    };
    let green = Color(0, 255, 0);
    let marks = [
        line(0, 20.0, HIGHLIGHTER),
        line(0, 60.0, green),
        line(1, 100.0, HIGHLIGHTER),
    ];
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    let (first, second) = (draw(&out, None, 0), draw(&out, None, 1));
    let white = [255; 3];
    for (y, on_first, on_second) in [
        (30.0, ON_WHITE, white),
        (70.0, [153, 255, 153], white),
        (110.0, white, ON_WHITE),
    ] {
        let got = [first.color_at(60.0, y), second.color_at(60.0, y)];
        assert!(is_near(got[0], on_first), "first page, {y}: {got:?}");
        assert!(is_near(got[1], on_second), "second page, {y}: {got:?}");
    }
}

/// The pen is beside the note, but above a highlighter that had to be a stamp.
#[test]
fn the_pen_is_above_a_highlighter_over_a_note() {
    let bytes = test_pdfs::shared_box();
    let marks = [
        shown(
            &bytes,
            None,
            vec![bar(60.0, 150.0, 80.0, 190.0)],
            RED,
            false,
        ),
        shown(
            &bytes,
            None,
            vec![bar(50.0, 160.0, 300.0, 180.0)],
            HIGHLIGHTER,
            true,
        ),
    ];
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    let got = draw(&out, None, 0).color_at(70.0, 170.0);
    assert!(is_near(got, [224, 27, 36]), "{got:?}");
}
