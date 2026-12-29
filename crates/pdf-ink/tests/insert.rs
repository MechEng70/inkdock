// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adds ink to every kind of test PDF, draws the result with Poppler and
//! measures where the ink landed.

// Helpers here are test code too, but clippy only exempts the tests themselves.
#![allow(clippy::unwrap_used)]

mod support;

use std::process::Command;

use ink_core::{Point, Rect};
use pdf_ink::{PdfError, insert, inspect};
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
