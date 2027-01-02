// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Redlines: written as stamps, read again, recognized, removed and
//! made permanent. Poppler draws every result, and each pixel of the page is
//! compared: color where the line is, no change anywhere else.

// Helpers here are test code too, but clippy only exempts the tests themselves.
#![allow(clippy::unwrap_used)]

mod support;

use std::{
    process::Command,
    time::{Duration, Instant, SystemTime},
};

use ink_core::{PenStyle, Point, Rect, Sample, Stroke, sketch::Color};
use pdf_ink::{Change, Line, PdfError, StoredLine, inspect, redline, stored_lines};
use qpdf::{QPdf, QPdfArray, QPdfDictionary, QPdfObjectLike, QPdfStream, StreamDecodeLevel};
use support::*;

const RED: Color = Color(214, 0, 12);
const BLUE: Color = Color(20, 60, 200);

fn even(width: f64) -> PenStyle {
    PenStyle {
        min_width: width,
        max_width: width,
    }
}

fn stroke(points: &[(f64, f64)]) -> Stroke {
    let mut s = Stroke::new();
    for &(x, y) in points {
        s.push(Sample {
            x,
            y,
            pressure: 0.5,
        });
    }
    s
}

/// A line drawn on the page as shown.
fn line(
    bytes: &[u8],
    password: Option<&str>,
    page: usize,
    color: Color,
    width: f64,
    points: &[(f64, f64)],
) -> Line {
    let geometry = inspect(bytes, password).unwrap().pages[page].unwrap();
    let (stroke, style) = (stroke(points), even(width));
    Line {
        page,
        color,
        width,
        path: stroke.path(&style),
        shapes: stroke.outline(&style),
        to_page: geometry.view_to_page(),
    }
}

/// A hook that looks different when it is turned or mirrored. It fills most of
/// the page as shown, so that a wrong scale is noticed too.
fn hook(bytes: &[u8], password: Option<&str>, page: usize) -> Line {
    let geometry = inspect(bytes, password).unwrap().pages[page].unwrap();
    let (w, h) = geometry.view_size();
    let points = [(0.1, 0.12), (0.8, 0.2), (0.7, 0.9), (0.6, 0.85)].map(|(x, y)| (x * w, y * h));
    line(bytes, password, page, RED, w / 100.0, &points)
}

fn change<'a>(erase: &'a [pdf_ink::LineId], add: &'a [Line]) -> Change<'a> {
    Change {
        erase,
        add,
        author: None,
        when: SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_761_599),
        permanent: false,
    }
}

fn permanent<'a>(add: &'a [Line]) -> Change<'a> {
    Change {
        permanent: true,
        ..change(&[], add)
    }
}

fn add(bytes: &[u8], password: Option<&str>, lines: &[Line]) -> Vec<u8> {
    redline(bytes, password, &change(&[], lines)).unwrap().bytes
}

fn ids(lines: &[StoredLine]) -> Vec<pdf_ink::LineId> {
    lines.iter().map(|l| l.id.clone()).collect()
}

fn distance(a: Point, b: Point, p: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Point::new(a.x + t * dx, a.y + t * dy).distance(p)
}

/// Checks every pixel of the page: the color of the line inside each line, and
/// what was there before everywhere else. Only the edges are left out.
/// `unit` is the page's unit, which Poppler's pictures leave out.
fn assert_pixels(before: &Picture, after: &Picture, unit: f64, lines: &[&Line], what: &str) {
    assert_eq!(before.width, after.width, "{what}");
    assert_eq!(before.pixels.len(), after.pixels.len(), "{what}");
    let height = after.pixels.len() / 3 / after.width;
    let per_point = DPI / 72.0 / unit;
    let mut inside = vec![0; lines.len()];
    for y in 0..height {
        for x in 0..after.width {
            let p = Point::new((x as f64 + 0.5) / per_point, (y as f64 + 0.5) / per_point);
            // How deep in the line, in pixels. The last line is on top.
            let depth = lines.iter().enumerate().rev().map(|(i, l)| {
                let ways = l.path.windows(2).map(|w| distance(w[0], w[1], p));
                let near = ways.fold(l.path[0].distance(p), f64::min);
                (i, (l.width / 2.0 - near) * per_point)
            });
            let at = (y * after.width + x) * 3;
            let (old, new) = (&before.pixels[at..at + 3], &after.pixels[at..at + 3]);
            match depth.into_iter().find(|(_, d)| *d > -1.5) {
                None => assert_eq!(old, new, "{what}: changed beside the line at {p:?}"),
                Some((i, d)) if d > 1.0 => {
                    inside[i] += 1;
                    let Color(r, g, b) = lines[i].color;
                    let same = [r, g, b].iter().zip(new).all(|(a, b)| a.abs_diff(*b) <= 2);
                    assert!(same, "{what}: {new:?} is not {:?} at {p:?}", lines[i].color);
                }
                Some(_) => {}
            }
        }
    }
    assert!(inside.iter().all(|n| *n > 50), "{what}: {inside:?}");
}

/// What a stored line is on the page as shown.
fn assert_same_line(stored: &StoredLine, drawn: &Line, bytes: &[u8], password: Option<&str>) {
    let back = inspect(bytes, password).unwrap().pages[drawn.page]
        .unwrap()
        .page_to_view();
    let line = &stored.line;
    assert_eq!((line.page, line.color), (drawn.page, drawn.color));
    let near = |a: &[Point], b: &[Point]| {
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(b) {
            let a = back.apply(line.to_page.apply(*a));
            assert!(a.distance(*b) < 0.002, "{a:?} is not {b:?}");
        }
    };
    near(&line.path, &drawn.path);
    assert_eq!(line.shapes.len(), drawn.shapes.len());
    for (a, b) in line.shapes.iter().zip(&drawn.shapes) {
        near(a, b);
    }
    let width = line.width * line.to_page.then(&back).scale();
    assert!((width - drawn.width).abs() < 0.002, "{width}");
}

/// Writes a line, looks at it, reads it, removes it and makes it permanent.
fn check(what: &str, bytes: &[u8], password: Option<&str>, page: usize) {
    let geometry = inspect(bytes, password).unwrap().pages[page].unwrap();
    let unit = geometry.page_to_view().scale();
    let before = draw(bytes, password, page);
    let drawn = hook(bytes, password, page);

    let out = add(bytes, password, std::slice::from_ref(&drawn));
    assert_pixels(&before, &draw(&out, password, page), unit, &[&drawn], what);
    qpdf_ok(&out, password.unwrap_or(""));

    let stored = stored_lines(&out, password).unwrap();
    assert_eq!(stored.len(), 1, "{what}");
    assert_same_line(&stored[0], &drawn, bytes, password);

    let clean = redline(&out, password, &change(&ids(&stored), &[])).unwrap();
    assert!(stored_lines(&clean.bytes, password).unwrap().is_empty());
    assert!(
        draw(&clean.bytes, password, page).pixels == before.pixels,
        "{what}: something is left"
    );

    // From the first file and from the redlined one.
    let once = redline(bytes, password, &permanent(std::slice::from_ref(&drawn))).unwrap();
    let later = redline(&out, password, &permanent(&[])).unwrap();
    for new in [once, later] {
        let what = format!("{what}, permanent");
        assert!(stored_lines(&new.bytes, password).unwrap().is_empty());
        let after = draw(&new.bytes, password, page);
        assert_pixels(&before, &after, unit, &[&drawn], &what);
        qpdf_ok(&new.bytes, password.unwrap_or(""));
    }
}

#[test]
fn turned_pages() {
    for degrees in [0, 90, 180, 270] {
        let bytes = test_pdfs::rotated(degrees);
        check(&format!("turned {degrees}"), &bytes, None, 0);
    }
    check("inherited", &test_pdfs::inherited_rotate(), None, 0);
}

#[test]
fn turned_and_cropped_pages() {
    for degrees in [0, 90, 180, 270] {
        let bytes = test_pdfs::cropped(degrees);
        check(&format!("cropped {degrees}"), &bytes, None, 0);
    }
}

#[test]
fn turned_and_cropped_pages_with_a_large_unit() {
    for (degrees, unit) in [(0, 2.5), (90, 2.5), (180, 200.0), (270, 200.0)] {
        let bytes = test_pdfs::cropped_unit(degrees, unit);
        check(&format!("unit {unit}, {degrees}"), &bytes, None, 0);
    }
}

#[test]
fn protected_files_keep_their_password() {
    let bytes = test_pdfs::encrypted("open", "boss", false).unwrap();
    check("protected", &bytes, Some("open"), 0);
    let drawn = hook(&bytes, Some("open"), 0);
    let out = add(&bytes, Some("open"), &[drawn]);
    assert_eq!(stored_lines(&out, None).unwrap_err(), PdfError::Password);
    assert_eq!(stored_lines(&out, Some("boss")).unwrap().len(), 1);
    let rights = |bytes: &[u8]| {
        let dir = Temp::new();
        let out = Command::new("qpdf")
            .args(["--password=open", "--show-encryption"])
            .arg(dir.write("a.pdf", bytes))
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(rights(&out), rights(&bytes));
}

#[test]
fn awkward_pages() {
    check("unbalanced", &test_pdfs::unbalanced(), None, 0);
    check("content array", &test_pdfs::content_array(), None, 0);
    check("no resources", &test_pdfs::no_resources(), None, 0);
    check("repaired", &test_pdfs::damaged(), None, 0);
    check("notes", &test_pdfs::notes(), None, 0);
    check("form", &test_pdfs::form(), None, 0);
    check("signed", &test_pdfs::signed().unwrap(), None, 0);
}

#[test]
fn only_the_chosen_page_gets_the_line() {
    for bytes in [
        test_pdfs::mixed_sizes(),
        test_pdfs::shared_notes(),
        test_pdfs::shared_resources(),
    ] {
        let pages = inspect(&bytes, None).unwrap().pages.len();
        for page in 0..pages {
            check(&format!("page {page}"), &bytes, None, page);
            let drawn = hook(&bytes, None, page);
            let list = std::slice::from_ref(&drawn);
            let results = [
                add(&bytes, None, list),
                redline(&bytes, None, &permanent(list)).unwrap().bytes,
            ];
            for (out, other) in results
                .iter()
                .flat_map(|o| (0..pages).filter(|p| *p != page).map(move |p| (o, p)))
            {
                assert!(
                    draw(out, None, other).pixels == draw(&bytes, None, other).pixels,
                    "page {other} changed too"
                );
            }
        }
    }
}

#[test]
fn each_line_keeps_its_color_width_and_order() {
    let bytes = test_pdfs::simple();
    let lines = [
        line(&bytes, None, 0, BLUE, 9.0, &[(50.0, 50.0), (500.0, 300.0)]),
        line(&bytes, None, 0, RED, 3.0, &[(50.0, 300.0), (500.0, 50.0)]),
        // A dot.
        line(&bytes, None, 0, Color(1, 128, 254), 12.0, &[(300.0, 700.0)]),
    ];
    let before = draw(&bytes, None, 0);
    let out = add(&bytes, None, &lines);
    let all: Vec<&Line> = lines.iter().collect();
    assert_pixels(&before, &draw(&out, None, 0), 1.0, &all, "three");
    let stored = stored_lines(&out, None).unwrap();
    assert_eq!(stored.len(), 3);
    for (stored, drawn) in stored.iter().zip(&lines) {
        assert_same_line(stored, drawn, &bytes, None);
    }

    // One goes, one comes, two stay as they are in the file.
    let new = line(&bytes, None, 0, BLUE, 4.0, &[(60.0, 600.0), (200.0, 650.0)]);
    let second = redline(
        &out,
        None,
        &change(&[stored[0].id.clone()], std::slice::from_ref(&new)),
    )
    .unwrap()
    .bytes;
    let after = stored_lines(&second, None).unwrap();
    assert_eq!(ids(&after)[..2], ids(&stored)[1..]);
    let left = [&lines[1], &lines[2], &new];
    let picture = draw(&second, None, 0);
    assert_pixels(&before, &picture, 1.0, &left, "second");
    let entries = |bytes: &[u8]| contents_of(bytes, 0);
    assert_eq!(entries(&second)[..2], entries(&out)[1..]);

    // The same picture when all of it is made permanent.
    let last = redline(&second, None, &permanent(&[])).unwrap();
    assert_eq!(last.not_permanent, 0);
    let picture = draw(&last.bytes, None, 0);
    assert_pixels(&before, &picture, 1.0, &left, "permanent");
}

#[test]
fn pressure_is_kept() {
    let bytes = test_pdfs::simple();
    let mut s = Stroke::new();
    for i in 0..60 {
        s.push(Sample {
            x: 50.0 + f64::from(i) * 8.0,
            y: 400.0,
            pressure: f64::from(i) / 60.0,
        });
    }
    let style = PenStyle {
        min_width: 2.0,
        max_width: 20.0,
    };
    let drawn = Line {
        page: 0,
        color: RED,
        width: 20.0,
        path: s.path(&style),
        shapes: s.outline(&style),
        to_page: inspect(&bytes, None).unwrap().pages[0]
            .unwrap()
            .view_to_page(),
    };
    let out = add(&bytes, None, std::slice::from_ref(&drawn));
    let picture = draw(&out, None, 0);
    let tall = |x: usize| {
        (0..1584)
            .filter(|y| {
                let at = (y * picture.width + x) * 3;
                picture.pixels[at] > 200 && picture.pixels[at + 1] < 30
            })
            .count()
    };
    let (thin, thick) = (tall(130), tall(1000));
    assert!(
        (4..=6).contains(&thin) && (34..=40).contains(&thick),
        "{thin} {thick}"
    );
    let stored = stored_lines(&out, None).unwrap();
    assert_same_line(&stored[0], &drawn, &bytes, None);
}

#[test]
fn notes_of_others_stay_as_they_are() {
    let bytes = test_pdfs::notes();
    let others = contents_of(&bytes, 0);
    assert_eq!(others.len(), 6);
    assert!(stored_lines(&bytes, None).unwrap().is_empty());
    let drawn = hook(&bytes, None, 0);
    let out = add(&bytes, None, std::slice::from_ref(&drawn));
    assert_eq!(contents_of(&out, 0)[..6], others);
    let stored = stored_lines(&out, None).unwrap();
    let clean = redline(&out, None, &change(&ids(&stored), &[])).unwrap();
    assert_eq!(contents_of(&clean.bytes, 0), others);
    let last = redline(&out, None, &permanent(&[])).unwrap();
    assert_eq!(contents_of(&last.bytes, 0)[..6], others);
    // The line goes over the highlight, so page content would be below it.
    assert_eq!(last.not_permanent, 1);
    assert_eq!(contents_of(&last.bytes, 0).len(), 7);
}

#[test]
fn a_removed_line_leaves_nothing_in_the_file() {
    let bytes = test_pdfs::simple();
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let has = |bytes: &[u8]| {
        let dir = Temp::new();
        let out = Command::new("qpdf")
            .args(["--qdf", "--object-streams=disable"])
            .arg(dir.write("a.pdf", bytes))
            .arg("-")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        ["inkdock-", "/XXInkDock", "Redline", "0.8392"]
            .iter()
            .any(|t| text.contains(t))
    };
    assert!(has(&out));
    let stored = stored_lines(&out, None).unwrap();
    let clean = redline(&out, None, &change(&ids(&stored), &[])).unwrap();
    assert!(!has(&clean.bytes));
}

/// Changes a file the way another program would. Gets the page, its list of
/// notes and the last note in it.
fn edit(
    bytes: &[u8],
    change: impl FnOnce(&QPdf, &QPdfDictionary, &QPdfArray, &QPdfDictionary),
) -> Vec<u8> {
    let doc = QPdf::read_from_memory(bytes).unwrap();
    let page = doc.get_pages().unwrap().remove(0);
    let list = QPdfArray::from(page.get("/Annots").unwrap());
    let last = QPdfDictionary::from(list.get(list.len() - 1).unwrap());
    change(&doc, &page, &list, &last);
    doc.writer().write_to_memory().unwrap()
}

fn set(key: &'static str, value: &'static str) -> impl Fn(&QPdf, &QPdfDictionary) {
    move |doc, note| note.set(key, doc.parse_object(value).unwrap())
}

/// The entry that only InkDock reads.
fn private(note: &QPdfDictionary) -> QPdfDictionary {
    note.get("/XXInkDock").unwrap().into()
}

fn set_private(key: &'static str, value: &'static str) -> impl Fn(&QPdf, &QPdfDictionary) {
    move |doc, note| set(key, value)(doc, &private(note))
}

fn look(note: &QPdfDictionary) -> QPdfStream {
    let looks = QPdfDictionary::from(note.get("/AP").unwrap());
    looks.get("/N").unwrap().into()
}

fn replace_look(doc: &QPdf, note: &QPdfDictionary, change: impl Fn(String) -> String) {
    let look = look(note);
    let data = look.get_data(StreamDecodeLevel::Generalized).unwrap();
    let old = String::from_utf8(data.as_ref().to_vec()).unwrap();
    let new = change(old.clone());
    assert_ne!(old, new);
    look.replace_data(new, doc.new_null(), doc.new_null());
}

fn move_all(doc: &QPdf, note: &QPdfDictionary) {
    let by_ten = |key: &str, from: &QPdfDictionary| {
        let nested = from.get(key).unwrap().to_binary();
        let moved: Vec<String> = nested
            .split_whitespace()
            .map(|t| {
                t.parse::<f64>()
                    .map_or(t.into(), |v| format!("{:.3}", v + 10.0))
            })
            .collect();
        from.set(key, doc.parse_object(&moved.join(" ")).unwrap());
    };
    by_ten("/Rect", note);
    by_ten("/Path", &private(note));
    by_ten("/BBox", &look(note).get_dictionary());
    replace_look(doc, note, |old| {
        old.lines()
            .map(|l| {
                let t: Vec<&str> = l.split(' ').collect();
                match t[..] {
                    [x, y, op] => format!(
                        "{:.3} {:.3} {op}\n",
                        x.parse::<f64>().unwrap() + 10.0,
                        y.parse::<f64>().unwrap() + 10.0
                    ),
                    _ => format!("{l}\n"),
                }
            })
            .collect()
    });
}

fn recolor_all(doc: &QPdf, note: &QPdfDictionary) {
    set_private("/Color", "[0 1 0]")(doc, note);
    replace_look(doc, note, |old| {
        let (_, rest) = old.split_once('\n').unwrap();
        format!("0 1 0 rg\n{rest}")
    });
}

type Edit = Box<dyn Fn(&QPdf, &QPdfDictionary)>;

/// What makes a line foreign. Every one of these is still shown.
fn changes_by_others() -> Vec<(&'static str, Edit)> {
    vec![
        ("place", Box::new(set("/Rect", "[100 100 400 500]"))),
        ("place and line", Box::new(move_all)),
        ("color only", Box::new(set_private("/Color", "[0 1 0]"))),
        ("color and look", Box::new(recolor_all)),
        ("no color", Box::new(set_private("/Color", "[]"))),
        ("gray", Box::new(set_private("/Color", "[0]"))),
        ("color of the note", Box::new(set("/C", "[0 1 0]"))),
        ("line", Box::new(set_private("/Path", "[100 100 200 200]"))),
        ("odd line", Box::new(set_private("/Path", "[1 1 2]"))),
        ("empty line", Box::new(set_private("/Path", "[]"))),
        ("not a line", Box::new(set_private("/Path", "7"))),
        ("width", Box::new(set_private("/Width", "9"))),
        ("no width", Box::new(set_private("/Width", "null"))),
        ("more that is private", Box::new(set_private("/More", "1"))),
        ("nothing private", Box::new(set("/XXInkDock", "null"))),
        ("private, another kind", Box::new(set("/XXInkDock", "[1]"))),
        ("border", Box::new(set("/BS", "<< /W 9 /S /S >>"))),
        ("turned", Box::new(set("/Rotate", "90"))),
        ("layer", Box::new(set("/OC", "<< /Type /OCG /Name (A) >>"))),
        ("icon", Box::new(set("/Name", "/Approved"))),
        ("no icon", Box::new(set("/Name", "null"))),
        ("locked", Box::new(set("/F", "132"))),
        ("hidden", Box::new(set("/F", "6"))),
        ("see-through", Box::new(set("/CA", "0.5"))),
        ("text", Box::new(set("/Contents", "(Not here)"))),
        (
            "text after a zero",
            Box::new(set("/Contents", "(Redline\\000 hole 6 mm)")),
        ),
        (
            "text after a zero, wide",
            Box::new(set(
                "/Contents",
                "<FEFF005200650064006C0069006E006500000041>",
            )),
        ),
        ("no text", Box::new(set("/Contents", "null"))),
        ("author", Box::new(set("/T", "(Somebody)"))),
        ("date", Box::new(set("/M", "(D:20300101000000Z)"))),
        ("name", Box::new(set("/NM", "(inkdock-1-0-0)"))),
        ("no name", Box::new(set("/NM", "null"))),
        ("name of another kind", Box::new(set("/NM", "/inkdock"))),
        ("subject", Box::new(set("/Subj", "(Pencil)"))),
        ("kind", Box::new(set("/Subtype", "/Ink"))),
        (
            "page",
            Box::new(|doc, note| note.set("/P", doc.get_root().unwrap())),
        ),
        ("no look", Box::new(set("/AP", "null"))),
        (
            "a look for the mouse",
            Box::new(|doc, note| {
                let looks = QPdfDictionary::from(note.get("/AP").unwrap());
                looks.set("/D", looks.get("/N").unwrap());
                let _ = doc;
            }),
        ),
        (
            "look moved",
            Box::new(|doc, note| {
                let form = look(note).get_dictionary();
                form.set("/Matrix", doc.parse_object("[1 0 0 1 50 0]").unwrap());
            }),
        ),
        (
            "look cut",
            Box::new(|doc, note| {
                let form = look(note).get_dictionary();
                form.set("/BBox", doc.parse_object("[0 0 200 200]").unwrap());
            }),
        ),
        (
            "more in the look",
            Box::new(|doc, note| {
                replace_look(doc, note, |old| format!("{old}0 0 9 9 re f\n"));
            }),
        ),
        (
            "numbers no PDF has",
            Box::new(|doc, note| {
                replace_look(doc, note, |old| old.replacen(" m\n", " m\nnan 1e5 l\n", 1));
            }),
        ),
        (
            "broken look",
            Box::new(|doc, note| {
                replace_look(doc, note, |old| old[..old.len() / 2].into());
            }),
        ),
        (
            "look that can't be unpacked",
            Box::new(|doc, note| {
                look(note).replace_data([1, 2, 3], doc.new_name("/FlateDecode"), doc.new_null());
            }),
        ),
    ]
}

/// A changed line is not in the list, cannot be removed, and stays exactly as
/// it is whatever is done to the file.
fn assert_foreign(what: &str, changed: &[u8], old: &[pdf_ink::LineId]) {
    assert!(stored_lines(changed, None).unwrap().is_empty(), "{what}");
    assert_eq!(
        redline(changed, None, &change(&old[..1], &[])).unwrap_err(),
        PdfError::Line,
        "{what}"
    );
    // One that can't be unpacked can't be compared like this.
    if what.contains("unpacked") {
        return;
    }
    let others = contents_of(changed, 0);
    let new = line(changed, None, 0, BLUE, 4.0, &[(20.0, 20.0), (60.0, 30.0)]);
    let new = std::slice::from_ref(&new);
    let out = add(changed, None, new);
    assert_eq!(contents_of(&out, 0)[..others.len()], others, "{what}");
    assert_eq!(stored_lines(&out, None).unwrap().len(), 1, "{what}");
    let out = redline(&out, None, &permanent(&[])).unwrap();
    assert_eq!(contents_of(&out.bytes, 0), others, "{what}");
}

#[test]
fn a_line_that_another_program_changed_is_foreign() {
    let bytes = test_pdfs::simple();
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let old = ids(&stored_lines(&out, None).unwrap());
    for (what, by_other) in changes_by_others() {
        let changed = edit(&out, |doc, _, _, note| by_other(doc, note));
        assert_foreign(what, &changed, &old);
    }
}

/// Some viewers show stamps but no `/Ink`, and do not say so.
#[test]
fn other_programs_find_a_stamp_that_they_can_delete() {
    for bytes in [test_pdfs::simple(), test_pdfs::cropped(90)] {
        let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
        edit(&out, |_, page, _, note| {
            let entry = |key: &str| note.get(key).map(|v| v.to_binary());
            let is = |key: &str, value: &str| {
                assert_eq!(entry(key).as_deref(), Some(value), "{key}");
            };
            is("/Subtype", "/Stamp");
            is("/Name", "/Redline");
            assert_eq!(note.get("/Contents").unwrap().as_string(), "Redline");
            // Printed, not hidden, not locked.
            is("/F", "4");
            assert_eq!(note.get("/P").unwrap().get_id(), page.get_id());
            // As large as its look, so nothing is stretched.
            let area = look(note).get_dictionary().get("/BBox").unwrap();
            is("/Rect", &area.to_binary());
            for other in ["/InkList", "/BS", "/C", "/OC", "/T", "/Rotate"] {
                assert_eq!(entry(other), None, "{other}");
            }
        });
    }
}

#[test]
fn stamps_of_others_are_never_ours() {
    let bytes = test_pdfs::simple();
    // A signature of ours that became a stamp, and two of other programs, one
    // of which has a name like ours.
    let place = Rect {
        x0: 300.0,
        y0: 300.0,
        x1: 400.0,
        y1: 360.0,
    };
    let note = with_boxes(&bytes, &[(0, [290, 400, 410, 500], 4)]);
    let mark = mark(&note, None, 0, place);
    let signed = pdf_ink::insert(&note, None, &[mark], &[]).unwrap().bytes;
    let signed = edit(&signed, |doc, _, list, last| {
        assert_eq!(last.get("/Subtype").unwrap().to_binary(), "/Stamp");
        for name in ["", "/NM (inkdock-1-0000000000000001-0000000000000002)"] {
            let stamp = format!(
                "<< /Type /Annot /Subtype /Stamp /Rect [9 9 50 50] /F 4 /Name /Redline \
                 /Contents (Redline) {name} >>"
            );
            let stamp = QPdfDictionary::from(doc.parse_object(&stamp).unwrap());
            stamp.set("/AP", last.get("/AP").unwrap());
            list.push(stamp.into_indirect());
        }
    });
    let others = contents_of(&signed, 0);
    assert_eq!(others.len(), 4);
    assert!(stored_lines(&signed, None).unwrap().is_empty());
    let out = add(&signed, None, &[hook(&signed, None, 0)]);
    let stored = stored_lines(&out, None).unwrap();
    assert_eq!(stored.len(), 1);
    let clean = redline(&out, None, &change(&ids(&stored), &[])).unwrap();
    assert_eq!(contents_of(&clean.bytes, 0), others);
    let fixed = redline(&out, None, &permanent(&[])).unwrap();
    assert_eq!(contents_of(&fixed.bytes, 0)[..4], others);
}

#[test]
fn a_line_on_another_page_is_foreign() {
    let bytes = test_pdfs::shared_resources();
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let old = ids(&stored_lines(&out, None).unwrap());
    let moved = edit(&out, |doc, page, list, _| {
        doc.get_pages().unwrap()[1].set("/Annots", list);
        page.remove("/Annots");
    });
    assert!(stored_lines(&moved, None).unwrap().is_empty());
    assert_eq!(
        redline(&moved, None, &change(&old, &[])).unwrap_err(),
        PdfError::Line
    );
    // One that does not name its page can't be told apart.
    let silent = edit(&out, |_, _, _, note| note.remove("/P"));
    assert_eq!(ids(&stored_lines(&silent, None).unwrap()), old);
}

#[test]
fn an_answered_line_is_foreign() {
    let bytes = test_pdfs::simple();
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let old = ids(&stored_lines(&out, None).unwrap());
    let reply = edit(&out, |doc, _, list, note| {
        let reply = doc
            .parse_object("<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (Why?) >>")
            .unwrap();
        QPdfDictionary::from(reply.clone()).set("/IRT", note);
        list.push(reply.into_indirect());
    });
    assert_foreign("answered", &reply, &old);
    let window = edit(&out, |doc, _, list, note| {
        let window = doc
            .parse_object("<< /Type /Annot /Subtype /Popup /Rect [0 0 9 9] >>")
            .unwrap();
        QPdfDictionary::from(window.clone()).set("/Parent", note);
        list.push(window.into_indirect());
    });
    assert_foreign("window", &window, &old);
}

#[test]
fn two_lines_with_the_same_name_are_foreign() {
    let bytes = test_pdfs::simple();
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let old = ids(&stored_lines(&out, None).unwrap());
    let twice = edit(&out, |_, _, list, note| list.push(note));
    assert!(stored_lines(&twice, None).unwrap().is_empty());
    let refused = |c: &Change| redline(&twice, None, c).unwrap_err();
    assert_eq!(refused(&change(&old, &[])), PdfError::Line);
    // qpdf calls such a file damaged, also after writing. So nothing is written.
    let new = [hook(&bytes, None, 0)];
    assert_eq!(refused(&change(&[], &new)), PdfError::Verify);

    let two = [
        line(&bytes, None, 0, RED, 4.0, &[(50.0, 50.0), (90.0, 90.0)]),
        line(&bytes, None, 0, RED, 4.0, &[(50.0, 250.0), (90.0, 290.0)]),
    ];
    let out = add(&bytes, None, &two);
    let old = ids(&stored_lines(&out, None).unwrap());
    let swapped = edit(&out, |_, _, list, second| {
        let first = QPdfDictionary::from(list.get(0).unwrap());
        let (a, b) = (first.get("/NM").unwrap(), second.get("/NM").unwrap());
        first.set("/NM", b);
        second.set("/NM", a);
    });
    assert_foreign("names swapped", &swapped, &old);
}

#[test]
fn a_file_that_was_only_written_anew_keeps_our_lines() {
    let bytes = test_pdfs::cropped(90);
    let out = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let old = ids(&stored_lines(&out, None).unwrap());
    for args in [
        vec!["--qdf", "--object-streams=disable"],
        vec!["--linearize", "--object-streams=generate"],
        vec!["--recompress-flate", "--compression-level=9"],
    ] {
        let dir = Temp::new();
        let new = dir.0.path().join("b.pdf");
        let done = Command::new("qpdf")
            .args(args)
            .arg(dir.write("a.pdf", &out))
            .arg(&new)
            .status()
            .unwrap();
        assert!(done.success());
        let new = std::fs::read(new).unwrap();
        assert_eq!(ids(&stored_lines(&new, None).unwrap()), old);
    }
    // The same numbers, written in another way.
    let new = edit(&out, |doc, _, _, note| {
        let longer: Vec<String> = QPdfArray::from(note.get("/Rect").unwrap())
            .iter()
            .map(|v| format!("{:.6}", v.to_binary().parse::<f64>().unwrap()))
            .collect();
        note.set(
            "/Rect",
            doc.parse_object(&format!("[{}]", longer.join(" ")))
                .unwrap(),
        );
        // The private entry too, and as objects of its own.
        let inner = private(note);
        let width = inner.get("/Width").unwrap().to_binary();
        let width = format!("{:.6}", width.parse::<f64>().unwrap());
        for (key, value) in [("/Width", &*width), ("/Color", "[.8392 0 0.04710]")] {
            let same = doc.parse_object(value).unwrap();
            inner.set(key, same.into_indirect());
        }
        let path = inner.get("/Path").unwrap();
        inner.set("/Path", path.into_indirect());
        note.set("/XXInkDock", inner.into_indirect());
        let wide = doc.parse_object("<FEFF005200650064006C0069006E0065>");
        note.set("/Contents", wide.unwrap());
    });
    assert_eq!(ids(&stored_lines(&new, None).unwrap()), old);

    // Pages taken out into a new file.
    let dir = Temp::new();
    let new = dir.0.path().join("b.pdf");
    let done = Command::new("qpdf")
        .args(["--empty", "--pages"])
        .arg(dir.write("a.pdf", &out))
        .args(["1", "--"])
        .arg(&new)
        .status()
        .unwrap();
    assert!(done.success());
    let new = std::fs::read(new).unwrap();
    assert_eq!(ids(&stored_lines(&new, None).unwrap()), old);
}

#[test]
fn a_list_of_notes_that_is_broken() {
    let bytes = test_pdfs::simple();
    let drawn = [hook(&bytes, None, 0)];
    let out = add(&bytes, None, &drawn);
    let wrong = |value: &'static str| {
        edit(&out, |doc, page, _, _| {
            page.set("/Annots", doc.parse_object(value).unwrap());
        })
    };
    // Not a list. qpdf leaves it out and says that the file is damaged.
    let bad = wrong("(text)");
    assert!(stored_lines(&bad, None).unwrap().is_empty());
    let out = redline(&bad, None, &change(&[], &drawn)).unwrap();
    assert!(out.is_damaged);
    assert_eq!(stored_lines(&out.bytes, None).unwrap().len(), 1);
    for value in ["[]", "null", "[null 5 (a) [] <<>> << /NM 7 /Subtype 3 >>]"] {
        let odd = wrong(value);
        assert!(stored_lines(&odd, None).unwrap().is_empty());
        assert_eq!(
            stored_lines(&add(&odd, None, &drawn), None).unwrap().len(),
            1
        );
    }
    assert_eq!(
        stored_lines(&test_pdfs::garbage(), None).unwrap_err(),
        PdfError::Damaged
    );
    let cut = add(&bytes, None, &drawn);
    let cut = &cut[..cut.len() / 2];
    if let Ok(found) = stored_lines(cut, None) {
        assert!(found.len() <= 1);
    }
    let broken = test_pdfs::broken_image();
    let drawn = [hook(&broken, None, 0)];
    assert!(
        redline(&broken, None, &change(&[], &drawn))
            .unwrap()
            .is_damaged
    );
}

#[test]
fn name_and_date_are_what_other_programs_expect() {
    let bytes = test_pdfs::simple();
    let drawn = [hook(&bytes, None, 0)];
    let entry = |out: &[u8], key: &str| {
        let doc = QPdf::read_from_memory(out).unwrap();
        let page = doc.get_pages().unwrap().remove(0);
        let list = QPdfArray::from(page.get("/Annots").unwrap());
        QPdfDictionary::from(list.get(0).unwrap())
            .get(key)
            .map(|v| v.as_string())
    };
    let out = add(&bytes, None, &drawn);
    // Nobody's name unless it was given.
    assert_eq!(entry(&out, "/T"), None);
    assert_eq!(entry(&out, "/M").unwrap(), "D:20261231235959Z");
    assert!(entry(&out, "/NM").unwrap().starts_with("inkdock-"));
    for name in ["Reviewer", "Zo\u{eb} \u{4e2d} (QA) \\"] {
        let with = Change {
            author: Some(name),
            ..change(&[], &drawn)
        };
        let out = redline(&bytes, None, &with).unwrap().bytes;
        assert_eq!(entry(&out, "/T").unwrap(), name);
        assert_eq!(stored_lines(&out, None).unwrap().len(), 1);
    }
}

#[test]
fn ink_over_a_field_is_shown_and_the_fields_stay() {
    let bytes = test_pdfs::form();
    // Across the text field, which has a white background.
    let drawn = line(&bytes, None, 0, RED, 6.0, &[(90.0, 150.0), (420.0, 195.0)]);
    let before = draw(&bytes, None, 0);
    let list = std::slice::from_ref(&drawn);
    let kept = redline(&bytes, None, &change(&[], list)).unwrap();
    let fixed = redline(&bytes, None, &permanent(list)).unwrap();
    assert_eq!(fixed.not_permanent, 1);
    for out in [kept.bytes, fixed.bytes] {
        let picture = draw(&out, None, 0);
        assert_pixels(&before, &picture, 1.0, &[&drawn], "field");
        assert_eq!(contents_of(&out, 0)[..3], contents_of(&bytes, 0));
    }
}

#[test]
fn permanent_lines_keep_their_order_around_a_note() {
    let bytes = test_pdfs::notes();
    let lines = [
        // Over the highlight, so it can't be in the page content.
        line(&bytes, None, 0, RED, 9.0, &[(150.0, 100.0), (180.0, 400.0)]),
        // Away from all notes, but over the first line.
        line(&bytes, None, 0, BLUE, 9.0, &[(50.0, 350.0), (300.0, 360.0)]),
        // Away from everything.
        line(&bytes, None, 0, BLUE, 9.0, &[(50.0, 700.0), (300.0, 710.0)]),
    ];
    let out = redline(&bytes, None, &permanent(&lines)).unwrap();
    assert_eq!(out.not_permanent, 2);
    let all: Vec<&Line> = lines.iter().collect();
    let (before, after) = (draw(&bytes, None, 0), draw(&out.bytes, None, 0));
    assert_pixels(&before, &after, 1.0, &all, "order");
}

/// Puts notes of another program, solid gray boxes, into the page's list.
fn with_boxes(bytes: &[u8], boxes: &[(usize, [u32; 4], u32)]) -> Vec<u8> {
    let doc = QPdf::read_from_memory(bytes).unwrap();
    let page = doc.get_pages().unwrap().remove(0);
    let mut list = page
        .get("/Annots")
        .map_or_else(|| doc.new_array(), QPdfArray::from);
    for (at, [x0, y0, x1, y1], flags) in boxes {
        let area = format!("{x0} {y0} {x1} {y1}");
        let look = doc.new_stream(format!("0.7 g {x0} {y0} {} {} re f", x1 - x0, y1 - y0));
        let info = look.get_dictionary();
        info.set("/Subtype", doc.new_name("/Form"));
        info.set("/BBox", doc.parse_object(&format!("[{area}]")).unwrap());
        let looks = doc.new_dictionary();
        looks.set("/N", look.into_indirect());
        let note = format!("<< /Type /Annot /Subtype /Square /Rect [{area}] /F {flags} >>");
        let note = QPdfDictionary::from(doc.parse_object(&note).unwrap());
        note.set("/AP", &looks);
        let note = note.into_indirect();
        if *at < list.len() {
            list.insert(*at, note);
        } else {
            assert_eq!(*at, list.len());
            list.push(note);
        }
    }
    page.set("/Annots", &list);
    doc.writer().write_to_memory().unwrap()
}

#[test]
fn a_permanent_line_stays_below_the_notes_that_cover_it() {
    let bytes = test_pdfs::simple();
    let drawn = [line(
        &bytes,
        None,
        0,
        RED,
        9.0,
        &[(50.0, 500.0), (500.0, 520.0)],
    )];
    let one = add(&bytes, None, &drawn);
    // Page coordinates: the line is around y 280.
    let (left, right) = ([100, 250, 200, 310], [300, 250, 400, 310]);
    for (boxes, stamps) in [
        (vec![(1, left, 4)], 0),
        (vec![(0, left, 4), (2, right, 4)], 1),
        (vec![(0, left, 4), (1, right, 4)], 1),
    ] {
        let file = with_boxes(&one, &boxes);
        let before = draw(&file, None, 0);
        let out = redline(&file, None, &permanent(&[])).unwrap();
        assert_eq!(out.not_permanent, stamps, "{boxes:?}");
        let after = draw(&out.bytes, None, 0);
        let same = |(a, b): (&u8, &u8)| a.abs_diff(*b) <= 3;
        assert!(
            before.pixels.iter().zip(&after.pixels).all(same),
            "{boxes:?}: something came to the front"
        );
    }
}

#[test]
fn notes_shown_only_on_paper_or_beside_their_place_count_as_below() {
    // Print but not on screen, and one that does not turn with the page.
    for (bytes, flags, place) in [
        (test_pdfs::simple(), 36, [100, 250, 200, 310]),
        (test_pdfs::rotated(90), 28, [230, 100, 260, 140]),
    ] {
        let file = with_boxes(&bytes, &[(0, place, flags)]);
        let drawn = [line(
            &file,
            None,
            0,
            RED,
            9.0,
            &[(50.0, 500.0), (500.0, 520.0)],
        )];
        let drawn = if flags == 28 {
            [line(
                &file,
                None,
                0,
                RED,
                9.0,
                &[(150.0, 200.0), (150.0, 300.0)],
            )]
        } else {
            drawn
        };
        let out = redline(&file, None, &permanent(&drawn)).unwrap();
        assert_eq!(out.not_permanent, 1, "{flags}");
    }
}

/// Text or a list that never ends would swallow whatever comes after it.
#[test]
fn page_content_that_was_cut_off_does_not_swallow_a_permanent_line() {
    for tail in [
        "(abc",
        "[ (a) 3",
        "/P << /A 1",
        "<41",
        "(a\\)",
        "<< /A [ >>",
        "{ 1",
        "100 100 m 300 300 l",
        "0.5 0 0",
    ] {
        let bytes = test_pdfs::cut_content(tail);
        let drawn = hook(&bytes, None, 0);
        let list = std::slice::from_ref(&drawn);
        let out = redline(&bytes, None, &permanent(list)).unwrap();
        let (before, after) = (draw(&bytes, None, 0), draw(&out.bytes, None, 0));
        assert_pixels(&before, &after, 1.0, &[&drawn], tail);
        assert_eq!(out.not_permanent, 1, "{tail}");
    }
}

#[test]
fn refuses_bad_requests() {
    let bytes = test_pdfs::simple();
    let good = hook(&bytes, None, 0);
    let refused = |c: &Change| redline(&bytes, None, c).unwrap_err();
    assert_eq!(refused(&change(&[], &[])), PdfError::EmptyInk);
    assert_eq!(refused(&permanent(&[])), PdfError::EmptyInk);
    let with = |f: &dyn Fn(&mut Line)| {
        let mut l = good.clone();
        f(&mut l);
        refused(&change(&[], &[l]))
    };
    assert_eq!(with(&|l| l.page = 7), PdfError::Page);
    assert_eq!(with(&|l| l.path.clear()), PdfError::EmptyInk);
    assert_eq!(with(&|l| l.shapes.clear()), PdfError::EmptyInk);
    assert_eq!(with(&|l| l.width = f64::NAN), PdfError::EmptyInk);
    assert_eq!(with(&|l| l.path[0].x = f64::INFINITY), PdfError::EmptyInk);
    assert_eq!(with(&|l| l.shapes[0][0].y = f64::NAN), PdfError::EmptyInk);
    let out = add(&bytes, None, std::slice::from_ref(&good));
    let stored = stored_lines(&out, None).unwrap();
    // It is in the redlined file, not in this one.
    assert_eq!(refused(&change(&ids(&stored), &[])), PdfError::Line);
    assert_eq!(
        PdfError::Line.to_string(),
        "A mark could not be changed safely."
    );
    for text in [format!("{good:?}"), format!("{stored:?}")] {
        assert!(!text.contains("61.2") && !text.contains("Point"), "{text}");
    }
}

#[test]
fn the_original_file_is_never_written() {
    let dir = Temp::new();
    let bytes = test_pdfs::notes();
    let original = dir.write("drawing.pdf", &bytes);
    let made = std::fs::metadata(&original).unwrap().modified().unwrap();
    let new = add(&bytes, None, &[hook(&bytes, None, 0)]);
    let copy = pdf_ink::save_copy(&original, &bytes, &new).unwrap();
    assert_ne!(copy, original);
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    let now = std::fs::metadata(&original).unwrap().modified().unwrap();
    assert_eq!(now, made);
}

#[test]
fn many_lines_stay_quick() {
    let bytes = test_pdfs::simple();
    let lines: Vec<Line> = (0..500)
        .map(|i| {
            let y = 20.0 + f64::from(i) * 1.5;
            let points: Vec<_> = (0..150)
                .map(|x| {
                    (
                        30.0 + f64::from(x) * 3.5,
                        y + (f64::from(x) / 7.0).sin() * 9.0,
                    )
                })
                .collect();
            line(&bytes, None, 0, RED, 1.0, &points)
        })
        .collect();
    let start = Instant::now();
    let out = add(&bytes, None, &lines);
    let wrote = start.elapsed();
    assert_eq!(stored_lines(&out, None).unwrap().len(), 500);
    let fixed = redline(&out, None, &permanent(&[])).unwrap();
    println!(
        "500 lines of 150 points: {} kB, written in {wrote:?}, permanent {} kB, all {:?}",
        out.len() / 1000,
        fixed.bytes.len() / 1000,
        start.elapsed()
    );
    assert!(start.elapsed().as_secs() < 60);
}

/// The file that is opened by hand in other programs. With
/// `INKDOCK_TEST_FILES=<folder>` both versions are written there.
#[test]
fn the_sheet_for_other_programs() {
    let mm = |v: f64| v * 72.0 / 25.4;
    let pens = [
        (0.35, Color(220, 0, 0), "1. Thin red, 0.35 mm"),
        (0.5, Color(220, 0, 0), "2. Thin red, 0.5 mm"),
        (0.7, Color(220, 0, 0), "3. Red, 0.7 mm"),
        (1.0, Color(220, 0, 0), "4. Red, 1 mm, light to heavy"),
        (2.0, Color(220, 0, 0), "5. Red, 2 mm"),
        (0.5, Color(0, 70, 200), "6. Thin blue, 0.5 mm"),
        (1.5, Color(0, 70, 200), "7. Blue, 1.5 mm"),
        (0.5, Color(0, 130, 60), "8. Thin green, 0.5 mm"),
        (3.0, Color(0, 130, 60), "9. Green, 3 mm"),
        (1.0, Color(240, 130, 0), "10. Orange, 1 mm"),
        (1.0, Color(130, 40, 170), "11. Purple, 1 mm"),
        (4.0, Color(20, 20, 20), "12. Black dot, 4 mm"),
    ];
    let bytes = test_pdfs::sheet(&pens.map(|p| p.2));
    let geometry = inspect(&bytes, None).unwrap().pages[0].unwrap();
    assert_eq!(geometry.view_size(), (1224.0, 792.0));
    let places = test_pdfs::sheet_places();
    let lines: Vec<Line> = pens
        .iter()
        .zip(&places)
        .enumerate()
        .map(|(i, (&(width, color, _), place))| {
            let changes_width = i == 3;
            let style = PenStyle {
                min_width: mm(if changes_width { 0.2 } else { width }),
                max_width: mm(width),
            };
            let count = if i == 11 { 1 } else { 120 };
            let mut s = Stroke::new();
            for n in 0..count {
                let t = f64::from(n) / 119.0;
                // A check mark, a circle or a wave. The dot is one point.
                let (x, y) = match i {
                    11 => (0.5, 0.5),
                    _ if i % 3 == 0 && t < 0.3 => (0.2 + t, 0.5 + t),
                    _ if i % 3 == 0 => (0.5 + (t - 0.3) * 0.5, 0.8 - (t - 0.3) * 0.9),
                    _ if i % 3 == 1 => {
                        let a = t * std::f64::consts::TAU;
                        (0.5 + 0.4 * a.cos(), 0.5 + 0.35 * a.sin())
                    }
                    _ => (0.08 + 0.84 * t, 0.5 + 0.3 * (t * 15.0).sin()),
                };
                s.push(Sample {
                    x: place.x + x * place.width,
                    y: place.y + y * place.height,
                    pressure: t,
                });
            }
            Line {
                page: 0,
                color,
                width: style.max_width,
                path: s.path(&style),
                shapes: s.outline(&style),
                to_page: geometry.view_to_page(),
            }
        })
        .collect();
    let marked = add(&bytes, None, &lines);
    let fixed = redline(&marked, None, &permanent(&[])).unwrap();
    assert_eq!(fixed.not_permanent, 0);
    assert!(contents_of(&fixed.bytes, 0).is_empty());
    let stored = stored_lines(&marked, None).unwrap();
    assert_eq!(stored.len(), 12);
    for ((stored, drawn), place) in stored.iter().zip(&lines).zip(&places) {
        assert_same_line(stored, drawn, &bytes, None);
        // Each one is inside its own frame.
        let frame = Rect {
            x0: place.x,
            y0: place.y,
            x1: place.x + place.width,
            y1: place.y + place.height,
        };
        assert!(drawn.shapes.iter().flatten().all(|p| frame.contains(*p)));
    }
    let before = draw(&bytes, None, 0);
    for out in [&marked, &fixed.bytes] {
        let after = draw(out, None, 0);
        for (drawn, place) in lines.iter().zip(&places) {
            // The middle of the line has its color, more or less for thin ones.
            let p = drawn.path[drawn.path.len() / 3];
            let at = ((p.y * 2.0) as usize * after.width + (p.x * 2.0) as usize) * 3;
            let Color(r, g, b) = drawn.color;
            for (want, got) in [r, g, b].iter().zip(&after.pixels[at..at + 3]) {
                assert!(want.abs_diff(*got) < 110, "at {} {}", place.x, place.y);
            }
        }
        // Outside all frames nothing changed.
        for (i, (a, b)) in before.pixels.iter().zip(&after.pixels).enumerate() {
            let (x, y) = (
                (i / 3 % after.width) as f64 / 2.0,
                (i / 3 / after.width) as f64 / 2.0,
            );
            let framed = places
                .iter()
                .any(|p| x >= p.x && x <= p.x + p.width && y >= p.y && y <= p.y + p.height);
            assert!(framed || a == b, "changed at {x} {y}");
        }
    }
    if let Some(folder) = std::env::var_os("INKDOCK_TEST_FILES") {
        let folder = std::path::PathBuf::from(folder);
        std::fs::write(folder.join("redline-test.pdf"), &marked).unwrap();
        std::fs::write(folder.join("redline-test-permanent.pdf"), &fixed.bytes).unwrap();
    }
}
