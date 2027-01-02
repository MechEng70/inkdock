// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws PDFs with Poppler and measures where the ink landed.

#![allow(clippy::unwrap_used, dead_code)]

use std::{path::PathBuf, process::Command};

use ink_core::{Point, Rect, placement::ink_to_page};
use pdf_ink::{INK, Mark, inspect};
use qpdf::{
    QPdf, QPdfArray, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType, QPdfStream,
    StreamDecodeLevel,
};

/// Half a millimetre in points.
pub const TOLERANCE: f64 = 0.5 * 72.0 / 25.4;
pub const DPI: f64 = 144.0;

pub struct Temp(pub tempfile::TempDir);
impl Temp {
    pub fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    pub fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let p = self.0.path().join(name);
        std::fs::write(&p, data).unwrap();
        p
    }
}

/// An "L", so that a mirrored or turned result is noticed.
pub fn letter_l() -> (Vec<Vec<Point>>, Rect) {
    let p = Point::new;
    let shape = vec![
        p(0.0, 0.0),
        p(10.0, 0.0),
        p(10.0, 30.0),
        p(60.0, 30.0),
        p(60.0, 40.0),
        p(0.0, 40.0),
    ];
    (
        vec![shape],
        Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 60.0,
            y1: 40.0,
        },
    )
}

pub fn mark(bytes: &[u8], password: Option<&str>, page: usize, target: Rect) -> Mark {
    let info = inspect(bytes, password).unwrap();
    let geometry = info.pages[page].unwrap();
    let (shapes, bounds) = letter_l();
    Mark {
        page,
        shapes,
        to_page: ink_to_page(bounds, target, &geometry),
        color: INK,
        darkens: false,
    }
}

pub struct Picture {
    pub width: usize,
    pub pixels: Vec<u8>,
}
impl Picture {
    pub fn color_at(&self, x: f64, y: f64) -> [u8; 3] {
        let px = |v: f64| (v * DPI / 72.0) as usize;
        let i = (px(y) * self.width + px(x)) * 3;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]]
    }
    pub fn is_ink(&self, x: usize, y: usize) -> bool {
        let i = (y * self.width + x) * 3;
        let near = |v: u8, want: i32| (i32::from(v) - want).abs() < 14;
        near(self.pixels[i], 10) && near(self.pixels[i + 1], 10) && near(self.pixels[i + 2], 41)
    }
    pub fn ink_at(&self, x: f64, y: f64) -> bool {
        let px = |v: f64| (v * DPI / 72.0) as usize;
        self.is_ink(px(x), px(y))
    }
    pub fn ink_box(&self) -> Option<Rect> {
        let height = self.pixels.len() / 3 / self.width;
        let found: Vec<_> = (0..height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|&(x, y)| self.is_ink(x, y))
            .collect();
        let pt = |v: usize| v as f64 * 72.0 / DPI;
        Some(Rect {
            x0: pt(found.iter().map(|p| p.0).min()?),
            y0: pt(found.iter().map(|p| p.1).min()?),
            x1: pt(found.iter().map(|p| p.0).max()? + 1),
            y1: pt(found.iter().map(|p| p.1).max()? + 1),
        })
    }
}

pub fn draw(bytes: &[u8], password: Option<&str>, page: usize) -> Picture {
    let dir = Temp::new();
    let file = dir.write("a.pdf", bytes);
    let n = (page + 1).to_string();
    let mut c = Command::new("pdftoppm");
    c.args(["-cropbox", "-r", "144", "-f", &n, "-l", &n]);
    if let Some(p) = password {
        c.args(["-upw", p]);
    }
    let out = c.arg(file).output().unwrap();
    assert!(out.status.success());
    let data = out.stdout;
    let mut at = 0;
    let mut header = Vec::new();
    while header.len() < 4 {
        let end = at + data[at..].iter().position(u8::is_ascii_whitespace).unwrap();
        header.push(String::from_utf8(data[at..end].to_vec()).unwrap());
        at = end + 1;
    }
    Picture {
        width: header[1].parse().unwrap(),
        pixels: data[at..].to_vec(),
    }
}

pub fn assert_landed(picture: &Picture, target: Rect, what: &str) {
    let got = picture
        .ink_box()
        .unwrap_or_else(|| panic!("{what}: no ink visible"));
    for (a, b) in [
        (got.x0, target.x0),
        (got.y0, target.y0),
        (got.x1, target.x1),
        (got.y1, target.y1),
    ] {
        assert!(
            (a - b).abs() < TOLERANCE,
            "{what}: {got:?} is not {target:?}"
        );
    }
    let (w, h) = (target.width(), target.height());
    assert!(
        picture.ink_at(target.x0 + w * 0.08, target.y0 + h * 0.1),
        "{what}: turned"
    );
    assert!(
        picture.ink_at(target.x0 + w * 0.9, target.y0 + h * 0.88),
        "{what}: turned"
    );
    assert!(
        !picture.ink_at(target.x0 + w * 0.9, target.y0 + h * 0.2),
        "{what}: turned"
    );
}

pub fn qpdf_ok(bytes: &[u8], password: &str) {
    let dir = Temp::new();
    let file = dir.write("a.pdf", bytes);
    let out = Command::new("qpdf")
        .arg(format!("--password={password}"))
        .arg("--check")
        .arg(file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

pub fn images(bytes: &[u8], password: &str) -> usize {
    let dir = Temp::new();
    let file = dir.write("a.pdf", bytes);
    let out = Command::new("pdfimages")
        .args(["-upw", password, "-list"])
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .count()
        .saturating_sub(2)
}

/// An object with all it leads to, as text. Object numbers are left out,
/// because each new file has its own.
fn contents(o: &QPdfObject, seen: &mut Vec<(u32, u32)>) -> String {
    let id = (o.get_id(), o.get_generation());
    if id.0 != 0 {
        if seen.contains(&id) {
            return "(seen)".into();
        }
        seen.push(id);
    }
    let entries = |d: &QPdfDictionary, seen: &mut Vec<_>| {
        let mut keys = d.keys();
        keys.sort();
        let skipped = ["/P", "/Length", "/Filter", "/DecodeParms"];
        keys.retain(|k| !skipped.contains(&k.as_str()));
        keys.iter()
            .map(|k| format!("{k} {} ", contents(&d.get(k).unwrap(), seen)))
            .collect::<String>()
    };
    match o.get_type() {
        QPdfObjectType::Dictionary => format!("<<{}>>", entries(&o.clone().into(), seen)),
        QPdfObjectType::Array => QPdfArray::from(o.clone())
            .iter()
            .map(|i| contents(&i, seen) + " ")
            .collect(),
        QPdfObjectType::Stream => {
            let s = QPdfStream::from(o.clone());
            let data = s.get_data(StreamDecodeLevel::Generalized).unwrap();
            format!("{} {:?}", entries(&s.get_dictionary(), seen), data.as_ref())
        }
        _ => o.to_binary(),
    }
}

/// Everything in the page's list of notes, and which page each one names.
pub fn contents_of(bytes: &[u8], page: usize) -> Vec<String> {
    let doc = QPdf::read_from_memory(bytes).unwrap();
    let pages = doc.get_pages().unwrap();
    let list = pages[page].get("/Annots");
    let named = |note: &QPdfObject| {
        let note = (note.get_type() == QPdfObjectType::Dictionary)
            .then(|| QPdfDictionary::from(note.clone()))?;
        let id = note.get("/P")?.get_id();
        Some(pages.iter().position(|p| p.get_id() == id))
    };
    list.map(|l| {
        QPdfArray::from(l)
            .iter()
            .map(|o| format!("{:?} {}", named(&o), contents(&o, &mut Vec::new())))
            .collect()
    })
    .unwrap_or_default()
}
