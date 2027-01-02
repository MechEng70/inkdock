// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adding ink to pages as vector shapes.

use std::fmt::Write as _;

use ink_core::{Point, Rect, placement::Matrix, sketch::Color};
use qpdf::{QPdf, QPdfArray, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType};

use crate::{
    check::{DARKENS, Look, ends_with, notes, stamp_at},
    fields::{self, FieldId, can_add_to},
    open::{PdfError, array, dict, geometry, inherited, number, open, rect},
    redline::parts,
};

/// Annotation flags: print, locked, contents locked.
const STAMP_FLAGS: i64 = 4 + 128 + 512;
/// Hidden or not shown on screen.
pub(crate) const HIDDEN_FLAGS: i64 = 2 + 32;

/// Nearly black, for a signature.
pub const INK: Color = Color(10, 10, 41);
/// What a highlighter starts with.
pub const HIGHLIGHTER: Color = Color(255, 230, 0);
/// How strong the highlighter is, from 0 to 1. It is only see-through, so it
/// looks the same in every viewer, and black text below it gets a little lighter.
pub const HIGHLIGHTER_STRENGTH: f64 = 0.4;
/// True to use the blend mode Multiply as well, which keeps black text black,
/// but only in viewers that know it. The screen needs it then too: see `paint`
/// in `editor.rs` of the sign app.
pub const HIGHLIGHTER_MULTIPLIES: bool = false;

/// Ink for one page.
#[derive(Clone, PartialEq)]
pub struct Mark {
    /// Zero-based page number.
    pub page: usize,
    /// Closed shapes, filled together with the nonzero rule.
    pub shapes: Vec<Vec<Point>>,
    /// Takes the shapes to PDF user space.
    pub to_page: Matrix,
    pub color: Color,
    /// True for a highlighter: what is below stays readable.
    pub darkens: bool,
}

// Ink is private, so never print it.
impl std::fmt::Debug for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mark")
            .field("page", &self.page)
            .field("shapes", &self.shapes.len())
            .finish_non_exhaustive()
    }
}

/// A new PDF.
#[derive(Debug)]
pub struct Copy {
    pub bytes: Vec<u8>,
    /// Something in the original was broken, so a part may be missing here. Some
    /// damage shows only while writing.
    pub is_damaged: bool,
}

/// Returns a copy of the PDF with the ink added. The input is not changed.
///
/// The fields in `flatten` stop being fillable. See `covered_fields`.
pub fn insert(
    bytes: &[u8],
    password: Option<&str>,
    marks: &[Mark],
    flatten: &[FieldId],
) -> Result<Copy, PdfError> {
    if marks.is_empty() {
        return Err(PdfError::EmptyInk);
    }
    let doc = open(bytes, password)?;
    let pages = doc.get_pages()?;
    let staying = fields::flatten(&doc, &pages, marks, flatten)?;
    // What each page will hold in the end.
    let mut wanted: Vec<Wanted> = pages
        .iter()
        .map(|p| Wanted {
            notes: count(p),
            ..Wanted::default()
        })
        .collect();
    for part in in_order(marks) {
        let index = part[0].page;
        let page = pages.get(index).ok_or(PdfError::Page)?;
        geometry(page).ok_or(PdfError::Page)?;
        add_part(&doc, &pages, &part, &mut wanted[index])?;
    }
    let (out, is_damaged, check) = write_checked(&doc, &pages, &wanted, password)?;
    if !flatten.is_empty() && fields::names(&check) != staying {
        return Err(PdfError::Verify);
    }
    Ok(Copy {
        bytes: out,
        is_damaged,
    })
}

/// The marks from the bottom to the top, those that are filled together in one
/// part. The highlighter is below everything else. All of its lines in one color
/// are one part, so that they get no darker where they cross.
fn in_order(marks: &[Mark]) -> Vec<Vec<&Mark>> {
    let mut parts: Vec<Vec<&Mark>> = Vec::new();
    for mark in marks.iter().filter(|m| m.darkens) {
        let same = parts
            .iter_mut()
            .find(|p| p[0].page == mark.page && p[0].color == mark.color);
        match same {
            Some(part) => part.push(mark),
            None => parts.push(vec![mark]),
        }
    }
    parts.extend(marks.iter().filter(|m| !m.darkens).map(|m| vec![m]));
    parts
}

/// What a page must hold when the new file is opened again.
#[derive(Default)]
struct Wanted {
    /// How many notes, with the stamps.
    notes: usize,
    /// Ink at the end of the page content, in this order.
    in_page: Vec<Look>,
    /// Ink in a stamp, with its place among the notes.
    stamps: Vec<(usize, Look)>,
}

fn count(page: &QPdfDictionary) -> usize {
    notes(page).map_or(0, |n| n.len())
}

/// Like `write`, but there is no new file unless it has all of the ink.
fn write_checked(
    doc: &QPdf,
    pages: &[QPdfDictionary],
    wanted: &[Wanted],
    password: Option<&str>,
) -> Result<(Vec<u8>, bool, QPdf), PdfError> {
    let darkens = wanted
        .iter()
        .flat_map(|w| w.in_page.iter().chain(w.stamps.iter().map(|s| &s.1)))
        .any(|look| look.strength.is_some());
    let written = write(doc, pages.len(), password, darkens)?;
    if !holds(&written.2.get_pages()?, pages, wanted) {
        return Err(PdfError::Verify);
    }
    Ok(written)
}

/// True if the pages of the new file have their old shape and all of the ink,
/// where it should be.
fn holds(new: &[QPdfDictionary], old: &[QPdfDictionary], wanted: &[Wanted]) -> bool {
    new.len() == old.len()
        && new.iter().zip(old).zip(wanted).all(|((new, old), w)| {
            geometry(new) == geometry(old)
                && count(new) == w.notes
                && ends_with(new, &w.in_page)
                && w.stamps
                    .iter()
                    .all(|(at, look)| stamp_at(new, *at).as_ref() == Some(look))
        })
}

/// Writes the file and opens the result again to check it. Also tells whether
/// something in the original was broken.
///
/// `darkens` is true if something in it needs PDF 1.4.
pub(crate) fn write(
    doc: &QPdf,
    pages: usize,
    password: Option<&str>,
    darkens: bool,
) -> Result<(Vec<u8>, bool, QPdf), PdfError> {
    let mut writer = doc.writer();
    if darkens {
        writer.minimum_pdf_version("1.4");
    }
    writer.preserve_encryption(true);
    let out = writer.write_to_memory()?;
    let is_damaged = doc.more_warnings();

    let check = open(&out, password).map_err(|_| PdfError::Verify)?;
    let same_pages = check.get_num_pages().ok() == u32::try_from(pages).ok();
    if !same_pages || check.is_encrypted() != doc.is_encrypted() || check.more_warnings() {
        return Err(PdfError::Verify);
    }
    Ok((out, is_damaged, check))
}

/// Adds marks of one page, color and kind as one drawing.
fn add_part(
    doc: &QPdf,
    pages: &[QPdfDictionary],
    part: &[&Mark],
    wanted: &mut Wanted,
) -> Result<(), PdfError> {
    let page = &pages[part[0].page];
    let strength = part[0].darkens.then_some(HIGHLIGHTER_STRENGTH);
    let (path, bounds) = path(part).ok_or(PdfError::EmptyInk)?;
    let bbox = numbers(doc, &[bounds.x0, bounds.y0, bounds.x1, bounds.y1])?;
    let form = ink_form(doc, &bbox, path.as_bytes(), strength);
    let look = Look {
        commands: path.into_bytes(),
        area: rect(bbox.clone()).ok_or(PdfError::EmptyInk)?,
        strength,
    };

    // Annotations are painted above page content, so ink below one could be
    // hidden. Content that does not clean up after itself could move the ink,
    // and content that was cut off could swallow it.
    let in_place = [([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], form.clone())];
    if can_add_to(page) && !covered(page, &bounds) && add_to_content(doc, page, &in_place) {
        wanted.in_page.push(look);
    } else {
        let at = add_stamp(doc, pages, page, &form, &bbox)?;
        wanted.stamps.push((at, look));
        wanted.notes += 1;
    }
    Ok(())
}

/// A drawing that a page or an annotation can show. With a `strength` it is
/// see-through, if the commands use [`DARKENS`].
///
/// It must not get a `/Group`: with one, viewers cover the text of the page.
pub(crate) fn ink_form(
    doc: &QPdf,
    bbox: &QPdfObject,
    commands: &[u8],
    strength: Option<f64>,
) -> QPdfObject {
    let resources = doc.new_dictionary();
    if let Some(strength) = strength {
        let darkens = doc.new_dictionary();
        darkens.set("/Type", doc.new_name("/ExtGState"));
        if HIGHLIGHTER_MULTIPLIES {
            darkens.set("/BM", doc.new_name("/Multiply"));
        }
        darkens.set("/ca", doc.new_real_from_string(&format!("{strength:.3}")));
        let settings = doc.new_dictionary();
        settings.set(DARKENS, &darkens);
        resources.set("/ExtGState", &settings);
    }
    doc.new_stream_with_dictionary(
        [
            ("/Type", doc.new_name("/XObject")),
            ("/Subtype", doc.new_name("/Form")),
            ("/BBox", bbox.clone()),
            ("/Resources", resources.into()),
        ],
        commands,
    )
    .into_indirect()
}

/// Draws the forms, each moved by its matrix, at the end of the page content.
/// False if the page's structure does not allow it.
pub(crate) fn add_to_content(
    doc: &QPdf,
    page: &QPdfDictionary,
    forms: &[([f64; 6], QPdfObject)],
) -> bool {
    let resources = match inherited(page, "/Resources") {
        Some(r) => dict(r),
        None => {
            let new = doc.new_dictionary();
            page.set("/Resources", &new);
            Some(new)
        }
    };
    let Some(resources) = resources else {
        return false;
    };
    // A shared dictionary may gain an entry that other pages do not use. That is
    // harmless, and safer than copying entries with unusual names.
    let xobjects = match resources.get("/XObject") {
        Some(x) => dict(x),
        None => {
            let new = doc.new_dictionary();
            resources.set("/XObject", &new);
            Some(new)
        }
    };
    let Some(xobjects) = xobjects else {
        return false;
    };
    let mut commands = String::new();
    for (matrix, form) in forms {
        let Some(name) = (0..10_000)
            .map(|i| format!("/InkDock{i}"))
            .find(|n| !xobjects.has(n))
        else {
            return false;
        };
        xobjects.set(&name, form);
        commands.push_str("q ");
        for v in matrix {
            let _ = write!(commands, "{v:.6} ");
        }
        let _ = writeln!(commands, "cm {name} Do Q");
    }

    let parts = doc.new_array();
    match page.get("/Contents") {
        None => {}
        Some(old) => {
            parts.push(doc.new_stream(b"q\n").into_indirect());
            match old.get_type() {
                QPdfObjectType::Stream => parts.push(&old),
                QPdfObjectType::Array => {
                    let Some(old) = array(old) else { return false };
                    old.iter().for_each(|part| parts.push(&part));
                }
                _ => return false,
            }
            parts.push(doc.new_stream(b"\nQ\n").into_indirect());
        }
    }
    parts.push(doc.new_stream(commands.as_bytes()).into_indirect());
    page.set("/Contents", &parts);
    true
}

/// A drawing as a note that others cannot move by mistake.
pub(crate) fn stamp(doc: &QPdf, form: &QPdfObject, bbox: &QPdfObject) -> QPdfObject {
    let appearance = doc.new_dictionary();
    appearance.set("/N", form);
    let stamp = doc.new_dictionary();
    stamp.set("/Type", doc.new_name("/Annot"));
    stamp.set("/Subtype", doc.new_name("/Stamp"));
    stamp.set("/Rect", bbox);
    stamp.set("/F", doc.new_integer(STAMP_FLAGS));
    stamp.set("/AP", &appearance);
    stamp.into_indirect()
}

/// Adds a stamp above all notes of the page. Returns its place among them.
fn add_stamp(
    doc: &QPdf,
    pages: &[QPdfDictionary],
    page: &QPdfDictionary,
    form: &QPdfObject,
    bbox: &QPdfObject,
) -> Result<usize, PdfError> {
    let stamp = stamp(doc, form, bbox);
    let list = match page.get("/Annots") {
        None => doc.new_array(),
        Some(list) => {
            let list = array(list).ok_or(PdfError::Damaged)?;
            let id = |l: &QPdfArray| (l.get_id(), l.get_generation());
            let same = |p: &&QPdfDictionary| notes(p).is_some_and(|l| id(&l) == id(&list));
            if list.is_indirect() && pages.iter().filter(same).count() < 2 {
                list
            } else {
                // Other pages can have the same list, and would show the ink too.
                let own = doc.new_array();
                list.iter().for_each(|note| own.push(&note));
                own
            }
        }
    };
    let at = list.len();
    list.push(&stamp);
    page.set("/Annots", &list);
    Ok(at)
}

/// True if a visible annotation, such as a form field, overlaps the ink.
fn covered(page: &QPdfDictionary, ink: &Rect) -> bool {
    let Some(annotations) = page.get("/Annots").and_then(array) else {
        return false;
    };
    annotations.iter().filter_map(dict).any(|a| {
        let see_through = a.get("/Subtype").is_some_and(|s| {
            s.get_type() == QPdfObjectType::Name
                && matches!(s.as_name().as_str(), "/Link" | "/Popup")
        });
        #[allow(clippy::cast_possible_truncation)]
        let flags = a.get("/F").and_then(number).unwrap_or_default() as i64;
        !see_through
            && flags & HIDDEN_FLAGS == 0
            && a.get("/Rect")
                .and_then(rect)
                .is_some_and(|r| r.intersects(ink))
    })
}

/// Turns the shapes of all marks into PDF drawing commands in page space, with
/// their bounds. They are filled at once, in the color of the first mark.
/// `None` if one of them has nothing to draw.
fn path(marks: &[&Mark]) -> Option<(String, Rect)> {
    let mut out = String::new();
    if marks[0].darkens {
        let _ = writeln!(out, "{DARKENS} gs");
    }
    let [r, g, b] = parts(marks[0].color);
    let _ = writeln!(out, "{r:.4} {g:.4} {b:.4} rg");
    let mut all: Option<Rect> = None;
    for mark in marks {
        let bounds = outline(mark, &mut out)?;
        all = Some(all.map_or(bounds, |a| a.union(&bounds)));
    }
    out.push_str("f\n");
    let b = all?;
    // Rounding must not shave the edge off.
    Some((
        out,
        Rect {
            x0: b.x0 - 0.01,
            y0: b.y0 - 0.01,
            x1: b.x1 + 0.01,
            y1: b.y1 + 0.01,
        },
    ))
}

/// Adds the shapes of one mark to the commands. Returns their bounds.
fn outline(mark: &Mark, out: &mut String) -> Option<Rect> {
    let mut bounds: Option<Rect> = None;
    for shape in mark.shapes.iter().filter(|s| s.len() >= 3) {
        for (i, p) in shape.iter().enumerate() {
            let p = mark.to_page.apply(*p);
            if !(p.x.is_finite() && p.y.is_finite()) {
                return None;
            }
            let here = Rect::from_corners(p, p);
            bounds = Some(bounds.map_or(here, |b| b.union(&here)));
            let op = if i == 0 { 'm' } else { 'l' };
            writeln!(out, "{:.3} {:.3} {op}", p.x, p.y).ok()?;
        }
        out.push_str("h\n");
    }
    bounds
}

fn numbers(doc: &QPdf, values: &[f64]) -> Result<QPdfObject, PdfError> {
    let text: Vec<String> = values.iter().map(|v| format!("{v:.3}")).collect();
    Ok(doc.parse_object(&format!("[{}]", text.join(" ")))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    const DRAWN: &str = "10 10 50 50 re f\n";

    /// Adds ink without asking if the page is well made, then opens the new
    /// file and looks for it.
    fn holds_after(bytes: &[u8], as_stamp: bool, change: impl Fn(&mut Wanted)) -> bool {
        let doc = open(bytes, None).unwrap();
        let pages = doc.get_pages().unwrap();
        let bbox = numbers(&doc, &[10.0, 10.0, 60.0, 60.0]).unwrap();
        let form = ink_form(&doc, &bbox, DRAWN.as_bytes(), None);
        let look = Look {
            commands: DRAWN.into(),
            area: rect(bbox.clone()).unwrap(),
            strength: None,
        };
        let mut wanted = Wanted {
            notes: count(&pages[0]),
            ..Wanted::default()
        };
        if as_stamp {
            let at = add_stamp(&doc, &pages, &pages[0], &form, &bbox).unwrap();
            wanted.stamps.push((at, look));
            wanted.notes += 1;
        } else {
            assert!(add_to_content(&doc, &pages[0], &[(PLAIN, form)]));
            wanted.in_page.push(look);
        }
        change(&mut wanted);
        match write_checked(&doc, &pages, &[wanted], None) {
            Ok(_) => true,
            Err(PdfError::Verify) => false,
            Err(e) => panic!("{e:?}"),
        }
    }

    #[test]
    fn a_new_file_without_the_ink_is_refused() {
        let whole = test_pdfs::simple();
        let cut = test_pdfs::cut_content("(abc");
        assert!(holds_after(&whole, false, |_| ()));
        assert!(holds_after(&whole, true, |_| ()));
        // A stamp does not depend on the page content.
        assert!(holds_after(&cut, true, |_| ()));
        assert!(!holds_after(&cut, false, |_| ()));
        assert!(!holds_after(&whole, true, |w| w.notes += 1));
        assert!(!holds_after(&whole, true, |w| w.stamps[0].0 += 1));
        assert!(!holds_after(&whole, true, |w| w.stamps[0].1.area.x0 += 1.0));
        assert!(!holds_after(&whole, false, |w| w.in_page[0].area.x0 += 1.0));
        assert!(!holds_after(&whole, false, |w| w.in_page[0]
            .commands
            .clear()));
    }
}
