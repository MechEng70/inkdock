// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading a PDF and finding out what is special about it.

use std::fmt;

use ink_core::{Point, Rect, placement::PageGeometry};
use qpdf::{
    QPdf, QPdfArray, QPdfDictionary, QPdfErrorCode, QPdfObject, QPdfObjectLike, QPdfObjectType,
    QPdfScalar,
};

/// Limits on nesting and size, so a hostile file cannot keep us busy forever.
const MAX_DEPTH: usize = 64;
const MAX_FIELDS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfError {
    /// The password is missing or wrong.
    Password,
    /// Not a PDF, or damaged beyond repair.
    Damaged,
    /// The page does not exist or has no usable area.
    Page,
    /// There is no ink to insert.
    EmptyInk,
    /// A form field can no longer be flattened as asked.
    Field,
    /// A stored line is not there any more, or another program changed it.
    Line,
    /// The new file did not pass our own check.
    Verify,
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Password => "The password is missing or wrong.",
            Self::Damaged => "This file is damaged or is not a PDF.",
            Self::Page => "This page cannot be used.",
            Self::EmptyInk => "There is no ink to add.",
            Self::Field => "A form field could not be changed safely.",
            Self::Line => "A mark could not be changed safely.",
            Self::Verify => "The new file did not pass its check.",
        })
    }
}

impl std::error::Error for PdfError {}

// The library's own message can contain file content, so only its code is used.
impl From<qpdf::QPdfError> for PdfError {
    fn from(e: qpdf::QPdfError) -> Self {
        match e.error_code() {
            QPdfErrorCode::InvalidPassword => Self::Password,
            _ => Self::Damaged,
        }
    }
}

/// What the app needs to know before it lets the user sign.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfInfo {
    /// One entry per page. `None` for a page without a usable area.
    pub pages: Vec<Option<PageGeometry>>,
    /// Holds a digital signature, which saving a changed copy breaks.
    pub digitally_signed: bool,
    pub encrypted: bool,
    /// Uses XFA, a form type that most viewers cannot show.
    pub xfa: bool,
    /// Was damaged and had to be repaired to open.
    pub repaired: bool,
}

/// Opens a PDF held in memory and describes it.
pub fn inspect(bytes: &[u8], password: Option<&str>) -> Result<PdfInfo, PdfError> {
    let doc = open(bytes, password)?;
    let pages = doc.get_pages()?.iter().map(geometry).collect();
    let form = doc
        .get_root()
        .and_then(|root| root.get("/AcroForm"))
        .and_then(dict);
    Ok(PdfInfo {
        pages,
        digitally_signed: is_signed(&doc, form.as_ref()),
        encrypted: doc.is_encrypted(),
        xfa: form.is_some_and(|f| f.has("/XFA")),
        repaired: doc.more_warnings(),
    })
}

pub(crate) fn open(bytes: &[u8], password: Option<&str>) -> Result<QPdf, PdfError> {
    let doc = match password {
        Some(p) => QPdf::read_from_memory_encrypted(bytes, p)?,
        None => QPdf::read_from_memory(bytes)?,
    };
    Ok(doc)
}

fn is_signed(doc: &QPdf, form: Option<&QPdfDictionary>) -> bool {
    if doc
        .get_root()
        .and_then(|r| r.get("/Perms"))
        .and_then(dict)
        .is_some_and(|p| p.has("/DocMDP") || p.has("/UR3"))
    {
        return true;
    }
    let mut budget = MAX_FIELDS;
    form.and_then(|f| f.get("/Fields"))
        .and_then(array)
        .is_some_and(|fields| any_signed(&fields, false, 0, &mut budget))
}

fn any_signed(fields: &QPdfArray, parent_is_sig: bool, depth: usize, budget: &mut usize) -> bool {
    for field in fields.iter() {
        if depth > MAX_DEPTH || *budget == 0 {
            // Too strange to be sure. Warning once too often is the safe side.
            return true;
        }
        *budget -= 1;
        let Some(field) = dict(field) else { continue };
        let is_sig = match field.get("/FT") {
            Some(t) => t.get_type() == QPdfObjectType::Name && t.as_name() == "/Sig",
            None => parent_is_sig,
        };
        if is_sig && field.get("/V").and_then(dict).is_some() {
            return true;
        }
        if let Some(kids) = field.get("/Kids").and_then(array)
            && any_signed(&kids, is_sig, depth + 1, budget)
        {
            return true;
        }
    }
    false
}

/// Looks a key up on the page, then on its parents.
pub(crate) fn inherited(page: &QPdfDictionary, key: &str) -> Option<QPdfObject> {
    if let Some(v) = page.get(key) {
        return Some(v);
    }
    let mut node = page.get("/Parent").and_then(dict)?;
    for _ in 0..MAX_DEPTH {
        if let Some(v) = node.get(key) {
            return Some(v);
        }
        node = node.get("/Parent").and_then(dict)?;
    }
    None
}

pub(crate) fn geometry(page: &QPdfDictionary) -> Option<PageGeometry> {
    let letter = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 612.0,
        y1: 792.0,
    };
    let media = inherited(page, "/MediaBox")
        .and_then(rect)
        .unwrap_or(letter);
    let crop = inherited(page, "/CropBox").and_then(rect);
    let rotate = inherited(page, "/Rotate").and_then(number).unwrap_or(0.0);
    let unit = page.get("/UserUnit").and_then(number).unwrap_or(1.0);
    #[allow(clippy::cast_possible_truncation)]
    PageGeometry::new(media, crop, rotate as i64, unit)
}

pub(crate) fn dict(o: QPdfObject) -> Option<QPdfDictionary> {
    (o.get_type() == QPdfObjectType::Dictionary).then(|| o.into())
}

pub(crate) fn array(o: QPdfObject) -> Option<QPdfArray> {
    (o.get_type() == QPdfObjectType::Array).then(|| o.into())
}

pub(crate) fn number(o: QPdfObject) -> Option<f64> {
    let kind = o.get_type();
    matches!(kind, QPdfObjectType::Integer | QPdfObjectType::Real)
        .then(|| {
            let o = QPdfScalar::from(o);
            // The library follows the desktop's region: where a comma is the
            // decimal sign, it reads 595.28 as 595. So the text is read here.
            let read = (kind == QPdfObjectType::Real).then(|| o.as_real().parse().ok());
            read.flatten().unwrap_or_else(|| o.as_f64())
        })
        .filter(|v| v.is_finite())
}

pub(crate) fn rect(o: QPdfObject) -> Option<Rect> {
    let v: Vec<f64> = array(o)?.iter().filter_map(number).collect();
    match v[..] {
        [a, b, c, d] => Some(Rect::from_corners(Point::new(a, b), Point::new(c, d))),
        _ => None,
    }
}
