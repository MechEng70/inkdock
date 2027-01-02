// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Redlines: lines that other programs show and can delete.
//!
//! Each line is one `/Stamp` annotation with its own exact look. `/Ink` would
//! be the kind made for it, but some viewers, on phones above all, show none of
//! those and do not say so. What only InkDock needs is in an entry of its own.
//! The name of the line holds a checksum of everything in it. A line whose
//! checksum no longer fits, or that somebody answered, belongs to another
//! program: it is never changed.

use std::{
    collections::{HashMap, HashSet},
    fmt::{self, Write as _},
    hash::{BuildHasher, Hasher, RandomState},
    time::{SystemTime, UNIX_EPOCH},
};

use ink_core::{Point, Rect, placement::Matrix, sketch::Color};
use qpdf::{QPdf, QPdfArray, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType};

use crate::{
    check::{LIMIT, Look, ends_with, notes, numbers, numbers_of, plain_number, stamp_at},
    fields::{can_add_to, name, text},
    insert::{add_to_content, ink_form, stamp, write},
    open::{PdfError, array, dict, geometry, number, open, rect},
};

/// What the names of our lines begin with. The number is for a later format.
const NAME: &str = "inkdock-1-";
/// What our stamp is called, in place of "Draft", which is meant if there is no
/// name. The look takes precedence, so no program needs to know the name.
const ICON: &str = "/Redline";
/// Shown by other programs in the list of comments and beside the pointer. So
/// never a file name, a path or a person.
const TEXT: &str = "Redline";
/// What only InkDock reads: color, width and the middle of the line.
///
/// PDF keeps names that begin with XX free for entries that are not registered,
/// but means them for files that stay private, because two programs could choose
/// the same one (ISO 32000-1, annex E). We have no registered prefix. If the
/// name were used twice, the line would only count as foreign.
const PRIVATE: &str = "/XXInkDock";
const PRIVATE_KEYS: [&str; 3] = ["/Color", "/Width", "/Path"];
/// Annotation flags: print. Not locked, so that others can delete a line.
const FLAGS: i64 = 4;
/// Annotation flags: neither on the screen nor on paper.
const HIDDEN: i64 = 2;
/// Annotation flags: keeps its size when zoomed, or stays upright on a turned
/// page. Such a note reaches beyond its place in the file.
const LOOSE: i64 = 8 + 16;
/// Room around a line, so that its edge is not cut off. In points as shown.
const MARGIN: f64 = 0.5;
/// All that we ever write. Something else means that another program was here.
const KEYS: [&str; 13] = [
    "/Type",
    "/Subtype",
    "/Rect",
    "/F",
    "/Name",
    "/Contents",
    PRIVATE,
    "/NM",
    "/M",
    "/CreationDate",
    "/T",
    "/AP",
    "/P",
];

const TEXTS: [&str; 5] = ["/Contents", "/NM", "/M", "/CreationDate", "/T"];

/// One line drawn on a page.
#[derive(Clone, PartialEq)]
pub struct Line {
    /// Zero-based page number.
    pub page: usize,
    pub color: Color,
    /// Width at full pressure.
    pub width: f64,
    /// Along the middle of the line.
    pub path: Vec<Point>,
    /// Closed shapes, filled together with the nonzero rule. The exact look.
    pub shapes: Vec<Vec<Point>>,
    /// Takes the numbers above to PDF user space.
    pub to_page: Matrix,
}

// Ink is private, so never print it.
impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Line")
            .field("page", &self.page)
            .field("shapes", &self.shapes.len())
            .finish_non_exhaustive()
    }
}

/// Names a line that is stored in a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineId(String);

/// A line that InkDock wrote and nobody has changed since. Its numbers are in
/// PDF user space.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredLine {
    pub id: LineId,
    pub line: Line,
}

/// What to do with the lines of a file. All others in it stay as they are.
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    pub erase: &'a [LineId],
    pub add: &'a [Line],
    /// Shown by other programs. Only for the new lines.
    pub author: Option<&'a str>,
    pub when: SystemTime,
    /// Makes all lines, old and new, part of the page.
    pub permanent: bool,
}

/// A new PDF.
#[derive(Debug)]
pub struct Redlined {
    pub bytes: Vec<u8>,
    /// See [`crate::Copy`].
    pub is_damaged: bool,
    /// Lines that lie above the page as a stamp and not in it, because a note
    /// is below them or the page is badly made.
    pub not_permanent: usize,
}

/// Finds the lines that InkDock wrote and nobody has changed since, page by
/// page, the lowest first.
pub fn stored_lines(bytes: &[u8], password: Option<&str>) -> Result<Vec<StoredLine>, PdfError> {
    let doc = open(bytes, password)?;
    let found = find(&doc.get_pages()?);
    Ok(found.into_iter().map(|f| f.stored).collect())
}

/// Returns a copy of the PDF with the lines changed. The input is not changed.
pub fn redline(
    bytes: &[u8],
    password: Option<&str>,
    change: &Change,
) -> Result<Redlined, PdfError> {
    let doc = open(bytes, password)?;
    let pages = doc.get_pages()?;
    let stored = find(&pages);
    let is_erased = |f: &Found| change.erase.contains(&f.stored.id);
    if !change
        .erase
        .iter()
        .all(|id| stored.iter().any(|f| f.stored.id == *id))
    {
        return Err(PdfError::Line);
    }
    let nothing_to_fix = !change.permanent || stored.is_empty();
    if change.erase.is_empty() && change.add.is_empty() && nothing_to_fix {
        return Err(PdfError::EmptyInk);
    }

    // What each page will hold in the end, the lowest line first.
    let mut wanted: Vec<Wanted> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| Wanted {
            others: notes(page).map_or(0, |n| n.len())
                - stored
                    .iter()
                    .filter(|f| f.stored.line.page == index)
                    .count(),
            ..Wanted::default()
        })
        .collect();
    for found in stored.iter().filter(|f| !is_erased(f)) {
        wanted[found.stored.line.page]
            .lines
            .push((Some(found.stored.id.clone()), found.drawn.clone()));
    }
    for line in change.add {
        let page = pages.get(line.page).ok_or(PdfError::Page)?;
        let drawn = Drawn::new(line, digits(page)?)?;
        wanted[line.page].lines.push((None, drawn));
    }

    let date = pdf_date(change.when);
    for (index, (page, wanted)) in pages.iter().zip(&mut wanted).enumerate() {
        let here = || stored.iter().filter(|f| f.stored.line.page == index);
        let erased: Vec<usize> = here().filter(|f| is_erased(f)).map(|f| f.at).collect();
        let going: Vec<usize> = if change.permanent {
            here().map(|f| f.at).collect()
        } else {
            erased.clone()
        };
        let has_new = wanted.lines.iter().any(|(id, _)| id.is_none());
        if going.is_empty() && !has_new {
            continue;
        }
        let old: Vec<QPdfObject> = match page.get("/Annots") {
            None => Vec::new(),
            Some(old) => array(old).ok_or(PdfError::Damaged)?.iter().collect(),
        };
        // Never into the list that is there: pages can share one.
        let list = doc.new_array();
        if change.permanent {
            let kept: Vec<usize> = here().filter(|f| !is_erased(f)).map(|f| f.at).collect();
            let is_stamp = fix(&doc, page, &old, &going, &kept, &wanted.lines)?;
            let mut lines = wanted
                .lines
                .iter()
                .map(|(_, d)| d)
                .zip(is_stamp)
                .enumerate();
            let mut put = |list: &QPdfArray, line: Option<(usize, (&Drawn, bool))>| {
                if let Some((i, (drawn, true))) = line {
                    wanted.stamps.push((i, list.len()));
                    let area = doc.parse_object(&drawn.area_list())?;
                    let form = ink_form(&doc, &area, drawn.commands().as_bytes(), None);
                    list.push(stamp(&doc, &form, &area));
                }
                Ok::<(), PdfError>(())
            };
            // A stamp takes the place of its line, between the same notes.
            for (at, note) in old.iter().enumerate() {
                if !going.contains(&at) {
                    list.push(note);
                } else if !erased.contains(&at) {
                    put(&list, lines.next())?;
                }
            }
            for line in lines {
                put(&list, Some(line))?;
            }
        } else {
            for (_, note) in old.iter().enumerate().filter(|(at, _)| !going.contains(at)) {
                list.push(note);
            }
            for (id, drawn) in wanted.lines.iter_mut().filter(|(id, _)| id.is_none()) {
                let (note, new) = annotation(&doc, page, drawn, change.author, &date)?;
                list.push(&note);
                *id = Some(new);
            }
        }
        page.set("/Annots", &list);
        if list.is_empty() {
            page.remove("/Annots");
        }
    }

    let (bytes, is_damaged, check) = write(&doc, pages.len(), password, false)?;
    verify(&pages, &check.get_pages()?, &wanted, change.permanent)?;
    Ok(Redlined {
        bytes,
        is_damaged,
        not_permanent: wanted.iter().map(|w| w.stamps.len()).sum(),
    })
}

/// What a page holds after a change.
#[derive(Default)]
struct Wanted {
    /// How many notes are not ours.
    others: usize,
    lines: Vec<(Option<LineId>, Drawn)>,
    /// Which of the lines became a stamp, and its place in the list of notes.
    stamps: Vec<(usize, usize)>,
}

/// Reads the new file again. A line in the wrong place is the worst that can
/// happen here, so each one is compared with what it should be.
fn verify(
    before: &[QPdfDictionary],
    after: &[QPdfDictionary],
    wanted: &[Wanted],
    permanent: bool,
) -> Result<(), PdfError> {
    let found = find(after);
    let is_good = |index: usize| {
        let (page, wanted) = (&after[index], &wanted[index]);
        if geometry(page) != geometry(&before[index]) {
            return false;
        }
        let here: Vec<&Found> = found
            .iter()
            .filter(|f| f.stored.line.page == index)
            .collect();
        let count = notes(page).map_or(0, |n| n.len());
        if permanent {
            let in_page: Vec<&Drawn> = wanted
                .lines
                .iter()
                .enumerate()
                .filter(|(i, _)| wanted.stamps.iter().all(|(s, _)| s != i))
                .map(|(_, (_, d))| d)
                .collect();
            here.is_empty()
                && count == wanted.others + wanted.stamps.len()
                && ends_with(page, together(&in_page).as_slice())
                && wanted
                    .stamps
                    .iter()
                    .all(|&(i, at)| stamp_at(page, at) == Some(wanted.lines[i].1.look()))
        } else {
            count == wanted.others + wanted.lines.len()
                && here.len() == wanted.lines.len()
                && here
                    .iter()
                    .zip(&wanted.lines)
                    .all(|(f, (id, drawn))| Some(&f.stored.id) == id.as_ref() && f.drawn == *drawn)
        }
    };
    if after.len() == before.len() && (0..after.len()).all(is_good) {
        Ok(())
    } else {
        Err(PdfError::Verify)
    }
}

/// Decimal places that keep a line within a thousandth of a point as shown,
/// also where one unit of the page is many points.
fn digits(page: &QPdfDictionary) -> Result<usize, PdfError> {
    let unit = geometry(page).ok_or(PdfError::Page)?.page_to_view().scale();
    let more = [1.0, 10.0, 100.0].iter().filter(|u| unit > **u).count();
    Ok(3 + more)
}

/// A line in the numbers that are written into the file.
#[derive(Clone, PartialEq)]
struct Drawn {
    color: Color,
    width: f64,
    path: Vec<Point>,
    shapes: Vec<Vec<Point>>,
    /// Left, bottom, right and top, with a margin.
    area: Rect,
    digits: usize,
}

impl Drawn {
    fn new(line: &Line, digits: usize) -> Result<Self, PdfError> {
        let ten = [1e3, 1e4, 1e5, 1e6][digits.clamp(3, 6) - 3];
        let round = |v: f64| {
            let v = (v * ten).round() / ten;
            // No "-0", which is another text for the same number.
            (v.is_finite() && v.abs() <= LIMIT).then_some(v + 0.0)
        };
        let place = |p: &Point| {
            let p = line.to_page.apply(*p);
            Some(Point::new(round(p.x)?, round(p.y)?))
        };
        let drawn = || {
            let path: Vec<Point> = line.path.iter().map(place).collect::<Option<_>>()?;
            let shapes: Vec<Vec<Point>> = line
                .shapes
                .iter()
                .filter(|s| s.len() >= 3)
                .map(|s| s.iter().map(place).collect())
                .collect::<Option<_>>()?;
            let bounds = shapes
                .iter()
                .flatten()
                .map(|p| Rect::from_corners(*p, *p))
                .reduce(|a, b| a.union(&b))?;
            let scale = line.to_page.scale();
            let width = round(line.width * scale).filter(|w| *w > 0.0)?;
            let margin = MARGIN * scale;
            let area = Rect {
                x0: round(bounds.x0 - margin)?,
                y0: round(bounds.y0 - margin)?,
                x1: round(bounds.x1 + margin)?,
                y1: round(bounds.y1 + margin)?,
            };
            (!path.is_empty()).then_some(Self {
                color: line.color,
                width,
                path,
                shapes,
                area,
                digits,
            })
        };
        drawn().ok_or(PdfError::EmptyInk)
    }

    /// The commands that draw the line.
    fn commands(&self) -> String {
        let [r, g, b] = parts(self.color);
        let mut out = format!("{r:.4} {g:.4} {b:.4} rg\n");
        let n = self.digits;
        for shape in &self.shapes {
            for (i, p) in shape.iter().enumerate() {
                let op = if i == 0 { 'm' } else { 'l' };
                let _ = writeln!(out, "{:.n$} {:.n$} {op}", p.x, p.y);
            }
            out.push_str("h\n");
        }
        out.push_str("f\n");
        out
    }

    fn look(&self) -> Look {
        Look {
            commands: self.commands().into_bytes(),
            area: self.area,
            strength: None,
        }
    }

    fn list(&self, values: &[f64]) -> String {
        let text: Vec<String> = values
            .iter()
            .map(|v| format!("{v:.0$}", self.digits))
            .collect();
        format!("[{}]", text.join(" "))
    }

    fn area_list(&self) -> String {
        let a = self.area;
        self.list(&[a.x0, a.y0, a.x1, a.y1])
    }

    /// A checksum of all that makes the line what it is. It finds changes that
    /// other programs make. It is not a protection against forgery.
    fn checksum(&self, author: Option<&str>, date: &str) -> u64 {
        let mut sum = Checksum::default();
        let Color(r, g, b) = self.color;
        sum.add(&[r, g, b]);
        sum.add(author.unwrap_or_default().as_bytes());
        sum.add(date.as_bytes());
        let a = self.area;
        sum.numbers(&[a.x0, a.y0, a.x1, a.y1, self.width]);
        for points in std::iter::once(&self.path).chain(&self.shapes) {
            let flat: Vec<f64> = points.iter().flat_map(|p| [p.x, p.y]).collect();
            sum.numbers(&flat);
        }
        sum.0
    }
}

/// FNV-1a. The same in every version, unlike the hashes of the library.
struct Checksum(u64);

impl Default for Checksum {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Checksum {
    fn add(&mut self, bytes: &[u8]) {
        let length = (bytes.len() as u64).to_le_bytes();
        for b in length.iter().chain(bytes) {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn numbers(&mut self, values: &[f64]) {
        #[allow(clippy::cast_possible_truncation)]
        let bytes: Vec<u8> = values
            .iter()
            .flat_map(|v| ((v * 1e6).round() as i64).to_le_bytes())
            .collect();
        self.add(&bytes);
    }
}

pub(crate) fn parts(Color(r, g, b): Color) -> [f64; 3] {
    [r, g, b].map(|v| f64::from(v) / 255.0)
}

/// `None` for a color that we cannot have written.
fn color(values: &[f64]) -> Option<Color> {
    let part = |v: f64| {
        let whole = (v * 255.0).round();
        let is_ours = (0.0..=255.0).contains(&whole) && (v * 255.0 - whole).abs() < 0.02;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        is_ours.then_some(whole as u8)
    };
    match values {
        [r, g, b] => Some(Color(part(*r)?, part(*g)?, part(*b)?)),
        _ => None,
    }
}

fn annotation(
    doc: &QPdf,
    page: &QPdfDictionary,
    drawn: &Drawn,
    author: Option<&str>,
    date: &str,
) -> Result<(QPdfObject, LineId), PdfError> {
    // A zero would end the text early when it is read again.
    let author = author
        .map(|a| a.replace('\0', ""))
        .filter(|a| !a.is_empty());
    let author = author.as_deref();
    // Different for each line, so that two that look alike can be told apart.
    let unique = RandomState::new().build_hasher().finish();
    let id = format!("{NAME}{unique:016x}-{:016x}", drawn.checksum(author, date));

    let area = doc.parse_object(&drawn.area_list())?;
    let look = doc.new_dictionary();
    look.set(
        "/N",
        ink_form(doc, &area, drawn.commands().as_bytes(), None),
    );
    let points: Vec<f64> = drawn.path.iter().flat_map(|p| [p.x, p.y]).collect();
    let [r, g, b] = parts(drawn.color);
    let private = format!(
        "<< /Color [{r:.4} {g:.4} {b:.4}] /Width {:.*} /Path {} >>",
        drawn.digits,
        drawn.width,
        drawn.list(&points)
    );
    let note = doc.new_dictionary();
    note.set("/Type", doc.new_name("/Annot"));
    note.set("/Subtype", doc.new_name("/Stamp"));
    note.set("/Rect", &area);
    note.set("/P", page);
    note.set("/F", doc.new_integer(FLAGS));
    note.set("/Name", doc.new_name(ICON));
    note.set("/Contents", doc.new_utf8_string(TEXT));
    note.set(PRIVATE, doc.parse_object(&private)?);
    note.set("/NM", doc.new_utf8_string(&id));
    note.set("/M", doc.new_utf8_string(date));
    note.set("/CreationDate", doc.new_utf8_string(date));
    if let Some(author) = author {
        note.set("/T", doc.new_utf8_string(author));
    }
    note.set("/AP", &look);
    Ok((note.into_indirect(), LineId(id)))
}

/// Puts the lines into the page itself. Tells for each one whether it must
/// become a stamp instead. `old` are the notes that are there now, `going` the
/// places of our own among them, and `kept` those of the first `lines`.
fn fix(
    doc: &QPdf,
    page: &QPdfDictionary,
    old: &[QPdfObject],
    going: &[usize],
    kept: &[usize],
    lines: &[(Option<LineId>, Drawn)],
) -> Result<Vec<bool>, PdfError> {
    let is_sound = can_add_to(page);
    let others: Vec<(usize, QPdfDictionary)> = old
        .iter()
        .enumerate()
        .filter(|(at, _)| !going.contains(at))
        .filter_map(|(at, note)| Some((at, dict(note.clone())?)))
        .collect();
    let mut is_stamp: Vec<bool> = Vec::new();
    for (i, (_, drawn)) in lines.iter().enumerate() {
        let place = kept.get(i).copied();
        // Notes are above the page, so a line over one must be above it too,
        // and a later line over that one as well.
        let below = |at: usize| place.is_none_or(|p| at < p);
        let on_note = others
            .iter()
            .any(|(at, note)| below(*at) && reaches(note, &drawn.area));
        let on_stamp = is_stamp
            .iter()
            .zip(lines)
            .any(|(s, (_, d))| *s && d.area.intersects(&drawn.area));
        is_stamp.push(!is_sound || on_note || on_stamp);
    }
    let in_page: Vec<&Drawn> = lines
        .iter()
        .zip(&is_stamp)
        .filter(|(_, s)| !**s)
        .map(|((_, d), _)| d)
        .collect();
    if let Some(Look { commands, area, .. }) = together(&in_page) {
        let digits = in_page[0].digits;
        let text = numbers_of(&area).map(|v| format!("{v:.digits$}"));
        let area = doc.parse_object(&format!("[{}]", text.join(" ")))?;
        let form = ink_form(doc, &area, &commands, None);
        if !add_to_content(doc, page, &[([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], form)]) {
            is_stamp.fill(true);
        }
    }
    Ok(is_stamp)
}

/// True if a note may be painted, on the screen or on paper, where the line is.
fn reaches(note: &QPdfDictionary, line: &Rect) -> bool {
    #[allow(clippy::cast_possible_truncation)]
    let flags = note.get("/F").and_then(number).unwrap_or_default() as i64;
    let paints = !matches!(name(note, "/Subtype").as_deref(), Some("/Link" | "/Popup"));
    let Some(mut place) = note.get("/Rect").and_then(rect) else {
        return false;
    };
    if flags & LOOSE != 0 {
        let more = place.width() + place.height();
        place = Rect {
            x0: place.x0 - more,
            y0: place.y0 - more,
            x1: place.x1 + more,
            y1: place.y1 + more,
        };
    }
    paints && flags & HIDDEN == 0 && place.intersects(line)
}

/// Several lines as one drawing.
fn together(lines: &[&Drawn]) -> Option<Look> {
    Some(Look {
        commands: lines
            .iter()
            .flat_map(|d| d.commands().into_bytes())
            .collect(),
        area: lines.iter().map(|d| d.area).reduce(|a, b| a.union(&b))?,
        strength: None,
    })
}

/// One of our lines in an open file.
struct Found {
    /// Its place in the page's list of notes.
    at: usize,
    stored: StoredLine,
    drawn: Drawn,
}

/// Finds our lines. One that is answered, or whose name is there twice, is not
/// ours any more.
fn find(pages: &[QPdfDictionary]) -> Vec<Found> {
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut answered: HashSet<(u32, u32)> = HashSet::new();
    let mut candidates = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let Some(list) = notes(page) else { continue };
        for (at, note) in list.iter().enumerate() {
            let Some(note) = dict(note) else { continue };
            for key in ["/IRT", "/Parent", "/Popup"] {
                if let Some(other) = note.get(key).filter(|o| o.get_id() != 0) {
                    answered.insert((other.get_id(), other.get_generation()));
                }
            }
            if let Some(name) = text(&note, "/NM").filter(|n| n.starts_with(NAME)) {
                *names.entry(name).or_default() += 1;
                candidates.push((index, at, note));
            }
        }
    }
    candidates
        .into_iter()
        .filter(|(_, _, note)| !answered.contains(&(note.get_id(), note.get_generation())))
        .filter_map(|(index, at, note)| {
            let (id, drawn) = read(&pages[index], &note)?;
            (names.get(&id) == Some(&1)).then(|| Found {
                at,
                stored: StoredLine {
                    id: LineId(id),
                    line: Line {
                        page: index,
                        color: drawn.color,
                        width: drawn.width,
                        path: drawn.path.clone(),
                        shapes: drawn.shapes.clone(),
                        to_page: Matrix::SAME,
                    },
                },
                drawn,
            })
        })
        .collect()
}

/// Reads a note that has a name like ours. `None` if anything in it is not just
/// as we would write it.
fn read(page: &QPdfDictionary, note: &QPdfDictionary) -> Option<(String, Drawn)> {
    let digits = digits(page).ok()?;
    let id = text(note, "/NM")?;
    let checksum = id.rsplit_once('-')?.1;
    let checksum = u64::from_str_radix(checksum, 16).ok()?;
    // Says that it belongs to another page, so somebody moved it here. Without
    // a page that can't be seen, and programs may leave it out, so it stays ours.
    if note
        .get("/P")
        .is_some_and(|p| (p.get_id(), p.get_generation()) != (page.get_id(), page.get_generation()))
    {
        return None;
    }
    let ours = note.keys().iter().all(|k| KEYS.contains(&k.as_str()));
    let private = note.get(PRIVATE).and_then(dict)?;
    let looks = note.get("/AP").and_then(dict)?;
    let is_plain = ours
        && name(note, "/Subtype").as_deref() == Some("/Stamp")
        && note.get("/F").and_then(number) == Some(FLAGS as f64)
        && name(note, "/Name").as_deref() == Some(ICON)
        && text(note, "/Contents").as_deref() == Some(TEXT)
        && private.keys().len() == PRIVATE_KEYS.len()
        && PRIVATE_KEYS.iter().all(|k| private.has(k))
        && looks.keys() == ["/N"];
    is_plain.then_some(())?;
    // Text is read up to a zero only, so somebody's words could come after it.
    (!TEXTS.iter().filter_map(|k| note.get(k)).any(has_zero)).then_some(())?;
    // A name or date of the wrong kind is not the same as none.
    let author = match note.get("/T") {
        Some(_) => Some(text(note, "/T")?),
        None => None,
    };
    let date = text(note, "/M")?;
    (text(note, "/CreationDate")? == date).then_some(())?;

    let values = numbers(private.get("/Path")?)?;
    (values.len() % 2 == 0 && !values.is_empty()).then_some(())?;
    let look = Look::of(looks.get("/N")?)?;
    let (look_color, shapes) = shapes(&look.commands)?;
    let color = color(&numbers(private.get("/Color")?)?)?;
    (color == look_color && numbers(note.get("/Rect")?)? == numbers_of(&look.area)).then_some(())?;
    let drawn = Drawn {
        color,
        width: private.get("/Width").and_then(number)?,
        path: values.chunks(2).map(|v| Point::new(v[0], v[1])).collect(),
        shapes,
        area: look.area,
        digits,
    };
    (drawn.checksum(author.as_deref(), &date) == checksum).then_some((id, drawn))
}

/// True if a text has a character zero in it.
fn has_zero(text: QPdfObject) -> bool {
    if text.get_type() != QPdfObjectType::String {
        return false;
    }
    let bytes = text.as_binary_string();
    match bytes.as_slice() {
        // Two bytes for each character.
        [0xfe, 0xff, rest @ ..] | [0xff, 0xfe, rest @ ..] => {
            rest.chunks(2).any(|c| c.iter().all(|b| *b == 0))
        }
        all => all.contains(&0),
    }
}

/// Reads what [`Drawn::commands`] wrote, and nothing else.
fn shapes(commands: &[u8]) -> Option<(Color, Vec<Vec<Point>>)> {
    let mut words = std::str::from_utf8(commands).ok()?.split_ascii_whitespace();
    let mut next = || words.next();
    let rgb = [
        plain_number(next()?)?,
        plain_number(next()?)?,
        plain_number(next()?)?,
    ];
    (next()? == "rg").then_some(())?;
    let mut shapes = Vec::new();
    let mut shape: Vec<Point> = Vec::new();
    loop {
        match next()? {
            "h" if shape.len() >= 3 => shapes.push(std::mem::take(&mut shape)),
            "f" if shape.is_empty() && !shapes.is_empty() => break,
            x => {
                let p = Point::new(plain_number(x)?, plain_number(next()?)?);
                let op = if shape.is_empty() { "m" } else { "l" };
                (next()? == op).then_some(())?;
                shape.push(p);
            }
        }
    }
    next().is_none().then_some((color(&rgb)?, shapes))
}

/// A date as PDF writes it, in UTC.
fn pdf_date(when: SystemTime) -> String {
    let seconds = when
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        // The end of the year 9999.
        .min(253_402_300_799);
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Counted from March 1 of the year 0, so that a leap day comes last.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    format!(
        "D:{year:04}{month:02}{day:02}{:02}{:02}{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates() {
        for (seconds, text) in [
            (0, "D:19700101000000Z"),
            (951_782_400, "D:20000229000000Z"),
            (1_798_761_599, "D:20261231235959Z"),
            (1_835_438_400, "D:20280229120000Z"),
            (u64::MAX >> 2, "D:99991231235959Z"),
        ] {
            assert_eq!(pdf_date(UNIX_EPOCH + Duration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn colors_survive_and_others_are_refused() {
        for v in 0..=255 {
            let c = Color(v, 255 - v, 7);
            let written = parts(c).map(|p| format!("{p:.4}").parse().unwrap());
            assert_eq!(color(&written), Some(c));
        }
        for bad in [&[0.5, 0.5][..], &[0.5, 0.0, 0.0], &[1.2, 0.0, 0.0], &[]] {
            assert_eq!(color(bad), None);
        }
    }

    #[test]
    fn only_our_own_commands_are_read() {
        let good = "1.0000 0.0000 0.0000 rg\n1 2 m\n3 4 l\n5 6.5 l\nh\nf\n";
        let (c, s) = shapes(good.as_bytes()).unwrap();
        assert_eq!(
            (c, s.len(), s[0][2]),
            (Color(255, 0, 0), 1, Point::new(5.0, 6.5))
        );
        for (from, to) in [
            ("rg", "RG"),
            ("5 6.5 l\n", ""),
            ("h\n", ""),
            ("f\n", ""),
            ("f\n", "f\nq\n"),
            ("3 4 l", "3 4 m"),
            ("3 4", "nan 4"),
            ("3 4", "1e5 4"),
            ("3 4", "99999999 4"),
            ("1 2 m", "/x gs 1 2 m"),
        ] {
            assert_eq!(shapes(good.replacen(from, to, 1).as_bytes()), None, "{to}");
        }
    }
}
