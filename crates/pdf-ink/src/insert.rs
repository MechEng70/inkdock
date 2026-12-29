// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adding ink to pages as vector shapes.

use std::fmt::Write as _;

use ink_core::{Point, Rect, placement::Matrix};
use qpdf::{QPdf, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType};

use crate::{
    fields::{self, FieldId, can_add_to},
    open::{PdfError, array, dict, geometry, inherited, number, open, rect},
};

/// Annotation flags: print, locked, contents locked.
const STAMP_FLAGS: i64 = 4 + 128 + 512;
/// Hidden or not shown on screen.
pub(crate) const HIDDEN_FLAGS: i64 = 2 + 32;

/// Ink for one page.
#[derive(Clone, PartialEq)]
pub struct Mark {
    /// Zero-based page number.
    pub page: usize,
    /// Closed shapes, filled together with the nonzero rule.
    pub shapes: Vec<Vec<Point>>,
    /// Takes the shapes to PDF user space.
    pub to_page: Matrix,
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
    for mark in marks {
        let page = pages.get(mark.page).ok_or(PdfError::Page)?;
        geometry(page).ok_or(PdfError::Page)?;
        add_mark(&doc, page, mark)?;
    }
    let mut writer = doc.writer();
    writer.preserve_encryption(true);
    let out = writer.write_to_memory()?;
    let is_damaged = doc.more_warnings();

    let check = open(&out, password).map_err(|_| PdfError::Verify)?;
    let same_pages = check.get_num_pages().ok() == u32::try_from(pages.len()).ok();
    if !same_pages || check.is_encrypted() != doc.is_encrypted() || check.more_warnings() {
        return Err(PdfError::Verify);
    }
    if !flatten.is_empty() && fields::names(&check) != staying {
        return Err(PdfError::Verify);
    }
    Ok(Copy {
        bytes: out,
        is_damaged,
    })
}

fn add_mark(doc: &QPdf, page: &QPdfDictionary, mark: &Mark) -> Result<(), PdfError> {
    let (path, bounds) = path(mark).ok_or(PdfError::EmptyInk)?;
    let bbox = numbers(doc, &[bounds.x0, bounds.y0, bounds.x1, bounds.y1])?;
    let form = doc
        .new_stream_with_dictionary(
            [
                ("/Type", doc.new_name("/XObject")),
                ("/Subtype", doc.new_name("/Form")),
                ("/BBox", bbox.clone()),
                ("/Resources", doc.new_dictionary().into()),
            ],
            path.as_bytes(),
        )
        .into_indirect();

    // Annotations are painted above page content, so ink below one could be
    // hidden. Content that does not clean up after itself could move the ink.
    let in_place = [([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], form.clone())];
    if can_add_to(page) && !covered(page, &bounds) && add_to_content(doc, page, &in_place) {
        return Ok(());
    }
    add_stamp(doc, page, &form, &bbox)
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

fn add_stamp(
    doc: &QPdf,
    page: &QPdfDictionary,
    form: &QPdfObject,
    bbox: &QPdfObject,
) -> Result<(), PdfError> {
    let appearance = doc.new_dictionary();
    appearance.set("/N", form);
    let stamp = doc.new_dictionary();
    stamp.set("/Type", doc.new_name("/Annot"));
    stamp.set("/Subtype", doc.new_name("/Stamp"));
    stamp.set("/Rect", bbox);
    stamp.set("/F", doc.new_integer(STAMP_FLAGS));
    stamp.set("/AP", &appearance);
    let stamp = stamp.into_indirect();
    match page.get("/Annots") {
        None => {
            let list = doc.new_array();
            list.push(&stamp);
            page.set("/Annots", &list);
        }
        Some(list) => array(list).ok_or(PdfError::Damaged)?.push(&stamp),
    }
    Ok(())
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

/// Turns the shapes into PDF drawing commands in page space, with their bounds.
fn path(mark: &Mark) -> Option<(String, Rect)> {
    let mut out = String::from("0.04 0.04 0.16 rg\n");
    let mut bounds: Option<Rect> = None;
    for shape in mark.shapes.iter().filter(|s| s.len() >= 3) {
        for (i, p) in shape.iter().enumerate() {
            let p = mark.to_page.apply(*p);
            if !(p.x.is_finite() && p.y.is_finite()) {
                return None;
            }
            let here = Rect::from_corners(p, p);
            bounds = Some(bounds.map_or(here, |b| Rect {
                x0: b.x0.min(p.x),
                y0: b.y0.min(p.y),
                x1: b.x1.max(p.x),
                y1: b.y1.max(p.y),
            }));
            let op = if i == 0 { 'm' } else { 'l' };
            writeln!(out, "{:.3} {:.3} {op}", p.x, p.y).ok()?;
        }
        out.push_str("h\n");
    }
    out.push_str("f\n");
    let b = bounds?;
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

fn numbers(doc: &QPdf, values: &[f64]) -> Result<QPdfObject, PdfError> {
    let text: Vec<String> = values.iter().map(|v| format!("{v:.3}")).collect();
    Ok(doc.parse_object(&format!("[{}]", text.join(" ")))?)
}
