// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks each generated file with qpdf, pdfinfo and pdfsig.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A scratch folder that is removed on drop.
struct Scratch(tempfile::TempDir);

impl Scratch {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("create scratch folder"))
    }

    fn file(&self, bytes: &[u8]) -> PathBuf {
        let path = self.0.path().join("in.pdf");
        std::fs::write(&path, bytes).expect("write pdf");
        path
    }
}

fn run(program: &str, args: &[&str], path: &Path) -> Output {
    Command::new(program)
        .args(args)
        .arg(path)
        .output()
        .expect("run external tool")
}

fn text(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s
}

/// Passes `qpdf --check` without warnings.
fn check(bytes: &[u8]) {
    let dir = Scratch::new();
    let out = run("qpdf", &["--check"], &dir.file(bytes));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

/// `pdfinfo -box` output with runs of spaces collapsed.
fn info(bytes: &[u8]) -> String {
    let dir = Scratch::new();
    let out = run(
        "pdfinfo",
        &["-box", "-f", "1", "-l", "99"],
        &dir.file(bytes),
    );
    assert!(out.status.success(), "{}", text(&out));
    text(&out)
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn json(bytes: &[u8]) -> String {
    let dir = Scratch::new();
    let out = run("qpdf", &["--json=2"], &dir.file(bytes));
    assert!(out.status.success(), "{}", text(&out));
    text(&out)
}

fn has(haystack: &str, needle: &str) {
    assert!(
        haystack.contains(needle),
        "missing {needle:?} in:\n{haystack}"
    );
}

#[test]
fn simple() {
    let pdf = test_pdfs::simple();
    check(&pdf);
    let i = info(&pdf);
    has(&i, "Pages: 1");
    has(&i, "Page 1 size: 612 x 792 pts");
    has(&i, "Page 1 rot: 0");
}

#[test]
fn rotated() {
    for degrees in [0, 90, 180, 270] {
        let pdf = test_pdfs::rotated(degrees);
        check(&pdf);
        let i = info(&pdf);
        has(&i, &format!("Page 1 rot: {degrees}\n"));
        has(&i, "Page 1 MediaBox: 0.00 0.00 612.00 792.00");
    }
}

#[test]
fn cropped() {
    for degrees in [0, 90, 180, 270] {
        let pdf = test_pdfs::cropped(degrees);
        check(&pdf);
        let i = info(&pdf);
        has(&i, &format!("Page 1 rot: {degrees}\n"));
        has(&i, "Page 1 MediaBox: -50.00 -20.00 700.00 900.00");
        has(&i, "Page 1 CropBox: 100.00 150.00 500.00 650.00");
    }
}

#[test]
fn inherited_rotate() {
    let pdf = test_pdfs::inherited_rotate();
    check(&pdf);
    let i = info(&pdf);
    has(&i, "Page 1 rot: 90");
    has(&i, "Page 1 size: 612 x 792 pts");
    let raw = String::from_utf8_lossy(&pdf);
    let page = raw.split("/Type /Page ").nth(1).expect("page object");
    let page = page.split("endobj").next().expect("object end");
    for key in ["/Rotate", "/MediaBox", "/Resources"] {
        assert!(!page.contains(key), "{key} is on the page itself");
    }
}

#[test]
fn mixed_sizes() {
    let pdf = test_pdfs::mixed_sizes();
    check(&pdf);
    let i = info(&pdf);
    has(&i, "Pages: 4");
    has(&i, "Page 1 size: 595.28 x 841.89 pts (A4)");
    has(&i, "Page 2 size: 792 x 612 pts");
    has(&i, "Page 3 size: 841.89 x 1190.55 pts (A3)");
    has(&i, "Page 3 rot: 90");
    has(&i, "Page 4 size: 200 x 200 pts");
}

#[test]
fn many_pages() {
    let pdf = test_pdfs::many_pages(25);
    check(&pdf);
    has(&info(&pdf), "Pages: 25");
}

#[test]
fn user_unit() {
    let pdf = test_pdfs::user_unit(2.5);
    check(&pdf);
    has(&json(&pdf), "\"/UserUnit\": 2.5");
}

#[test]
fn cropped_unit() {
    let pdf = test_pdfs::cropped_unit(270, 200.0);
    check(&pdf);
    has(&json(&pdf), "\"/UserUnit\": 200");
    let i = info(&pdf);
    has(&i, "Page 1 rot: 270");
    has(&i, "Page 1 CropBox: 100.25 150.50 500.00 650.00");
}

#[test]
fn notes() {
    let pdf = test_pdfs::notes();
    check(&pdf);
    let j = json(&pdf);
    for kind in ["Highlight", "Ink", "Text", "Popup"] {
        has(&j, &format!("\"/Subtype\": \"/{kind}\""));
    }
    let shared = test_pdfs::shared_notes();
    check(&shared);
    let raw = String::from_utf8_lossy(&shared);
    assert_eq!(raw.matches("/Annots 4 0 R").count(), 2);
}

#[test]
fn drawing_notes() {
    for have_looks in [true, false] {
        let pdf = test_pdfs::drawing_notes(270, have_looks);
        check(&pdf);
        has(&info(&pdf), "Page 1 rot: 270");
        let raw = String::from_utf8_lossy(&pdf);
        for (kind, ..) in test_pdfs::DRAWING_NOTES {
            has(&raw, &format!("/Subtype /{kind} "));
        }
        assert_eq!(raw.matches("/S /C").count(), 2);
        assert_eq!(raw.matches("/AP").count(), if have_looks { 4 } else { 0 });
    }
}

#[test]
fn sheet() {
    let pdf = test_pdfs::sheet(&["1. (a) \\ b"]);
    check(&pdf);
    let i = info(&pdf);
    // 11 x 17 inches, stored upright and shown turned.
    has(&i, "Page 1 size: 792 x 1224 pts");
    has(&i, "Page 1 rot: 90");
    has(&String::from_utf8_lossy(&pdf), "(1. \\(a\\) \\\\ b) Tj");
    assert_eq!(test_pdfs::sheet_places().len(), 12);
}

#[test]
fn content_variants() {
    for pdf in [test_pdfs::unbalanced(), test_pdfs::content_array()] {
        check(&pdf);
        has(&info(&pdf), "Pages: 1");
    }
    let raw = String::from_utf8_lossy(&test_pdfs::unbalanced()).into_owned();
    has(&raw, "q\n0.5 0 0 0.5 30 40 cm");
    assert!(!raw.contains("\nQ\n"));
    let split = String::from_utf8_lossy(&test_pdfs::content_array()).into_owned();
    assert_eq!(split.matches("endstream").count(), 3);
    has(&split, "100 500\nendstream");
}

#[test]
fn shared_resources() {
    let pdf = test_pdfs::shared_resources();
    check(&pdf);
    has(&info(&pdf), "Pages: 2");
    let raw = String::from_utf8_lossy(&pdf);
    assert_eq!(raw.matches("/Resources 3 0 R").count(), 2);
    has(&raw, "/XObject <<");
}

#[test]
fn no_resources() {
    let pdf = test_pdfs::no_resources();
    // qpdf warns that Resources is missing, which is the point of this file.
    let dir = Scratch::new();
    let out = run("qpdf", &["--check"], &dir.file(&pdf));
    let report = text(&out);
    assert_eq!(out.status.code(), Some(3), "{report}");
    let warnings: Vec<&str> = report
        .lines()
        .filter(|l| l.starts_with("WARNING"))
        .collect();
    assert_eq!(warnings.len(), 1, "{report}");
    has(warnings[0], "Resources is missing");
    has(&info(&pdf), "Pages: 1");
    let raw = String::from_utf8_lossy(&pdf);
    assert!(!raw.contains("/Resources") && !raw.contains("/Contents"));
}

#[test]
fn form() {
    let pdf = test_pdfs::form();
    check(&pdf);
    let j = json(&pdf);
    for needle in [
        "\"fullname\": \"name\"",
        "\"fullname\": \"agree\"",
        "\"fullname\": \"sig\"",
        "\"ischeckbox\": true",
        "\"/Sig\"",
    ] {
        has(&j, needle);
    }
    let i = info(&pdf);
    has(&i, "Form: AcroForm");
}

#[test]
fn xfa_form() {
    let pdf = test_pdfs::xfa_form();
    check(&pdf);
    has(&info(&pdf), "Form: XFA");
}

#[test]
fn links() {
    let pdf = test_pdfs::javascript_free_links();
    check(&pdf);
    let j = json(&pdf);
    has(&j, "\"/Link\"");
    assert!(!j.contains("JavaScript"));
    has(&info(&pdf), "JavaScript: no");
}

#[test]
fn damaged() {
    let dir = Scratch::new();
    let path = dir.file(&test_pdfs::damaged());
    let out = run("qpdf", &["--check"], &path);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out));
    has(&text(&out), "WARNING");
    let out = run("qpdf", &["--show-npages"], &path);
    has(&text(&out), "1\n");
}

#[test]
fn garbage() {
    let dir = Scratch::new();
    let out = run("qpdf", &["--check"], &dir.file(&test_pdfs::garbage()));
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn encrypted() {
    for allow_modify in [true, false] {
        let pdf = test_pdfs::encrypted("open sesame", "owner secret", allow_modify)
            .expect("encrypt with qpdf");
        let dir = Scratch::new();
        let path = dir.file(&pdf);
        assert_eq!(run("qpdf", &["--check"], &path).status.code(), Some(2));
        let out = run(
            "qpdf",
            &["--password=open sesame", "--show-encryption"],
            &path,
        );
        assert!(out.status.success(), "{}", text(&out));
        has(&text(&out), "R = 6");
        let allowed = if allow_modify {
            "allowed"
        } else {
            "not allowed"
        };
        has(&text(&out), &format!("modify anything: {allowed}"));
        let out = run("qpdf", &["--password=open sesame", "--check"], &path);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    }
}

#[test]
fn signed() {
    let pdf = test_pdfs::signed().expect("sign with openssl");
    check(&pdf);
    // An empty database of our own, so pdfsig never opens the user's.
    let dir = Scratch::new();
    let db = format!("sql:{}", dir.0.path().display());
    let made = Command::new("certutil")
        .args(["-N", "--empty-password", "-d", &db])
        .status()
        .expect("run certutil");
    assert!(made.success());
    let out = run(
        "pdfsig",
        &["-backend", "NSS", "-nssdir", &db, "-no-ocsp"],
        &dir.file(&pdf),
    );
    let report = text(&out);
    has(&report, "Signature Validation: Signature is Valid.");
    has(&report, "Total document signed");

    // Changing a signed byte must break the digest.
    let mut tampered = pdf.clone();
    let at = tampered
        .windows(9)
        .position(|w| w == b"Test page")
        .expect("page text");
    tampered[at] = b'B';
    let out = run(
        "pdfsig",
        &["-backend", "NSS", "-nssdir", &db, "-no-ocsp"],
        &dir.file(&tampered),
    );
    has(&text(&out), "Digest Mismatch");
}

/// The user opens this page in several PDF programs, so it must be a good file.
#[test]
fn highlighters() {
    use test_pdfs::{BARS, Way, column};
    let yellow = (255, 230, 0);
    let ways = [
        ("Multiply", 1.0, true),
        ("See-through, 40 percent", 0.4, false),
        ("Both: Multiply and 50 percent", 0.5, true),
    ]
    .map(|(title, strength, multiply)| Way {
        title,
        color: yellow,
        strength,
        multiply,
    });
    let pdf = test_pdfs::highlighters(&ways);
    check(&pdf);
    let dir = Scratch::new();
    let path = dir.file(&pdf);
    let out = Command::new("pdftoppm")
        .args(["-r", "72"])
        .arg(&path)
        .output()
        .expect("run pdftoppm");
    assert!(out.status.success(), "{}", text(&out));
    let pixels = &out.stdout[out.stdout.len() - 612 * 792 * 3..];
    let at = |x: f64, y: f64| {
        let i = (y as usize * 612 + x as usize) * 3;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let near = |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 4);
    for (i, want) in [[255, 230, 0], [255, 245, 153], [255, 242, 128]]
        .into_iter()
        .enumerate()
    {
        let x = column(i);
        // Behind the text of each bar, and where two lines cross.
        for (_, y, high) in BARS {
            let got = at(x + 152.0, y + high / 2.0);
            assert!(near(got, want), "column {i} at {y}: {got:?}");
        }
        for y in [645.0, 666.0, 690.0] {
            let got = at(x + 77.0, y);
            assert!(near(got, want), "crossing {i} at {y}: {got:?}");
        }
    }
    if let Some(folder) = std::env::var_os("INKDOCK_TEST_FILES") {
        std::fs::write(PathBuf::from(folder).join("highlighter-test.pdf"), &pdf).expect("write");
    }
}
