// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Form fields under the ink.
//!
//! Firefox and Chrome paint live form fields above everything else, so ink on
//! top of a field would be hidden. Such a field can be flattened: what it shows
//! becomes page content and the field is removed. That is only done when it is
//! certain what the field shows and that nothing else needs it.

use std::collections::{HashMap, HashSet};

use ink_core::{Point, Rect};
use qpdf::{
    QPdf, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType, QPdfStream, StreamDecodeLevel,
};

use crate::{
    balance::{is_balanced, is_closed, next_token, shown_text},
    insert::{HIDDEN_FLAGS, Mark, add_to_content},
    open::{PdfError, array, dict, inherited, number, open, rect},
};

const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 100_000;
const NO_ROTATE: i64 = 16;
const TOGGLE_NO_VIEW: i64 = 256;
const RADIO: i64 = 1 << 15;
const PUSH_BUTTON: i64 = 1 << 16;
const PASSWORD: i64 = 1 << 13;
const COMBO: i64 = 1 << 17;

/// Identifies a field within one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(u32, u32);

/// Why a field cannot be flattened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// The form contains XFA data, a second copy of the form.
    Xfa,
    /// Scripts or calculations may use the field.
    Scripts,
    /// It is not certain what the field shows.
    Display,
    /// The form is put together in an unexpected way.
    Structure,
    /// The page content cannot be added to safely.
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldState {
    /// Can be flattened.
    Flattens,
    /// Can be removed, but someone may still need it for a certificate.
    EmptySignature,
    /// Holds a digital signature. Never changed.
    Signed,
    Blocked(Blocked),
}

/// A form field that the ink touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoveredField {
    pub id: FieldId,
    /// The name shown to people filling in the form.
    pub name: String,
    /// Zero-based page where the ink touches it.
    pub page: usize,
    /// How many places show this field.
    pub places: usize,
    pub state: FieldState,
}

/// Finds the form fields that the ink touches.
pub fn covered_fields(
    bytes: &[u8],
    password: Option<&str>,
    marks: &[Mark],
) -> Result<Vec<CoveredField>, PdfError> {
    let doc = open(bytes, password)?;
    let pages = doc.get_pages()?;
    Ok(find_covered(&doc, &pages, marks))
}

pub(crate) fn find_covered(
    doc: &QPdf,
    pages: &[QPdfDictionary],
    marks: &[Mark],
) -> Vec<CoveredField> {
    let mut touched: Vec<(usize, QPdfDictionary)> = Vec::new();
    let mut seen = HashSet::new();
    for (index, page) in pages.iter().enumerate() {
        let shapes: Vec<Vec<Point>> = marks
            .iter()
            .filter(|m| m.page == index)
            .flat_map(|m| {
                m.shapes
                    .iter()
                    .filter(|s| s.len() >= 3)
                    .map(|s| s.iter().map(|p| m.to_page.apply(*p)).collect())
            })
            .collect();
        if shapes.is_empty() {
            continue;
        }
        for widget in widgets(page) {
            let under = flags(&widget) & HIDDEN_FLAGS == 0
                && widget
                    .get("/Rect")
                    .and_then(rect)
                    .is_some_and(|r| shapes.iter().any(|s| touches(s, &r)));
            if under {
                touched.push((index, widget));
            }
        }
    }
    if touched.is_empty() {
        return Vec::new();
    }

    let form = Form::read(doc);
    let context = Context::new(doc, pages, &form);
    let mut out = Vec::new();
    for (page, widget) in touched {
        let wanted = id(&widget);
        let field = form
            .fields
            .iter()
            .find(|f| f.widgets.iter().any(|w| id(w) == wanted));
        let found = match field {
            Some(f) => CoveredField {
                id: id(&f.dict),
                name: f.label(),
                page,
                places: f.widgets.len(),
                state: context.state(f),
            },
            None => CoveredField {
                id: wanted,
                name: clean(
                    &text(&widget, "/TU")
                        .or(text(&widget, "/T"))
                        .unwrap_or_default(),
                ),
                page,
                places: 1,
                // A widget outside the form can still claim to be a signature.
                state: match widget.get("/V") {
                    Some(v)
                        if name(&widget, "/FT").as_deref() == Some("/Sig")
                            && v.get_type() != QPdfObjectType::Null =>
                    {
                        FieldState::Signed
                    }
                    _ => FieldState::Blocked(Blocked::Structure),
                },
            },
        };
        if seen.insert(found.id) || found.id.0 == 0 {
            out.push(found);
        }
    }
    out
}

/// Flattens the given fields. All of them must be covered by the ink and safe
/// to flatten, otherwise nothing is done.
pub(crate) fn flatten(
    doc: &QPdf,
    pages: &[QPdfDictionary],
    marks: &[Mark],
    wanted: &[FieldId],
) -> Result<Vec<String>, PdfError> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let covered = find_covered(doc, pages, marks);
    let allowed = |id: &FieldId| {
        covered.iter().any(|c| {
            c.id == *id && matches!(c.state, FieldState::Flattens | FieldState::EmptySignature)
        })
    };
    if !wanted.iter().all(allowed) {
        return Err(PdfError::Field);
    }
    let form = Form::read(doc);
    let (going, staying): (Vec<_>, Vec<_>) = form
        .fields
        .iter()
        .partition(|f| wanted.contains(&id(&f.dict)));

    let mut looks: HashMap<FieldId, Option<Look>> = HashMap::new();
    for field in &going {
        for widget in &field.widgets {
            let look = look(field, widget).map_err(|_| PdfError::Field)?;
            looks.insert(id(widget), look);
        }
    }
    for page in pages {
        let Some(mut list) = page.get("/Annots").and_then(array) else {
            continue;
        };
        let mut draws = Vec::new();
        let mut i = 0;
        while i < list.len() {
            match list.get(i).and_then(|o| looks.remove(&object_id(&o))) {
                Some(look) => {
                    if let Some(look) = look {
                        look.stream
                            .get_dictionary()
                            .set("/Type", doc.new_name("/XObject"));
                        look.stream
                            .get_dictionary()
                            .set("/Subtype", doc.new_name("/Form"));
                        draws.push((look.placed, look.stream.into()));
                    }
                    list.remove(i);
                }
                None => i += 1,
            }
        }
        if !draws.is_empty() && !add_to_content(doc, page, &draws) {
            return Err(PdfError::Field);
        }
    }
    if !looks.is_empty() {
        return Err(PdfError::Field);
    }
    for field in &going {
        remove(doc, field)?;
    }
    Ok(staying.iter().map(|f| f.name.clone()).collect())
}

/// Full names of all fields.
pub(crate) fn names(doc: &QPdf) -> Vec<String> {
    Form::read(doc).fields.into_iter().map(|f| f.name).collect()
}

fn remove(doc: &QPdf, field: &Field) -> Result<(), PdfError> {
    let mut gone = id(&field.dict);
    // A group that has lost its last field goes too.
    for parent in field.parents.iter().rev() {
        let mut kids = parent.get("/Kids").and_then(array).ok_or(PdfError::Field)?;
        take_out(&mut kids, gone)?;
        if !kids.is_empty() {
            return erase(doc, field);
        }
        gone = id(parent);
    }
    let mut top = acroform(doc)
        .and_then(|f| f.get("/Fields"))
        .and_then(array)
        .ok_or(PdfError::Field)?;
    take_out(&mut top, gone)?;
    erase(doc, field)
}

fn take_out(list: &mut qpdf::QPdfArray, gone: FieldId) -> Result<(), PdfError> {
    let at = list
        .iter()
        .position(|o| object_id(&o) == gone)
        .ok_or(PdfError::Field)?;
    list.remove(at);
    Ok(())
}

/// Clears the objects, so nothing of the field stays behind in the file even if
/// something else, such as the accessibility tree, still points to it.
fn erase(doc: &QPdf, field: &Field) -> Result<(), PdfError> {
    for d in field.widgets.iter().chain([&field.dict]) {
        let FieldId(number, generation) = id(d);
        doc.replace_object(number, generation, doc.new_null())?;
    }
    Ok(())
}

/// One field that holds a value, with everything it inherits.
struct Field {
    dict: QPdfDictionary,
    /// Groups above it, outermost first.
    parents: Vec<QPdfDictionary>,
    name: String,
    kind: String,
    flags: i64,
    value: Option<QPdfObject>,
    widgets: Vec<QPdfDictionary>,
    /// Mixes fields and widgets, or has parts that cannot be pointed at.
    odd: bool,
}

impl Field {
    fn label(&self) -> String {
        let label = text(&self.dict, "/TU").map(|t| clean(&t));
        label
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| clean(&self.name))
    }
}

struct Form {
    fields: Vec<Field>,
    /// Too large, too deep or circular, so not fully read.
    incomplete: bool,
}

#[derive(Clone, Default)]
struct Inherited {
    parents: Vec<QPdfObject>,
    name: String,
    kind: String,
    flags: i64,
    value: Option<QPdfObject>,
}

impl Form {
    fn read(doc: &QPdf) -> Self {
        let mut form = Self {
            fields: Vec::new(),
            incomplete: false,
        };
        let mut seen = HashSet::new();
        if let Some(top) = acroform(doc).and_then(|f| f.get("/Fields")).and_then(array) {
            for field in top.iter() {
                form.visit(field, &Inherited::default(), &mut seen);
            }
        }
        form
    }

    fn visit(&mut self, node: QPdfObject, above: &Inherited, seen: &mut HashSet<FieldId>) {
        let Some(node) = dict(node) else {
            self.incomplete = true;
            return;
        };
        let direct = id(&node).0 == 0;
        if above.parents.len() > MAX_DEPTH
            || seen.len() > MAX_NODES
            || (!direct && !seen.insert(id(&node)))
        {
            self.incomplete = true;
            return;
        }
        let mut here = above.clone();
        if let Some(part) = text(&node, "/T") {
            if !here.name.is_empty() {
                here.name.push('.');
            }
            here.name.push_str(&part);
        }
        if let Some(kind) = name(&node, "/FT") {
            here.kind = kind;
        }
        if node.has("/Ff") {
            here.flags = int(&node, "/Ff");
        }
        if let Some(v) = node.get("/V") {
            here.value = Some(v).filter(|v| v.get_type() != QPdfObjectType::Null);
        }

        let kids: Vec<QPdfObject> = node
            .get("/Kids")
            .and_then(array)
            .map(|k| k.iter().collect())
            .unwrap_or_default();
        let is_field = |o: &QPdfObject| dict(o.clone()).is_some_and(|d| d.has("/T"));
        let fields_below = kids.iter().filter(|k| is_field(k)).count();
        if fields_below > 0 && fields_below == kids.len() {
            here.parents.push(node.as_object().clone());
            for kid in kids {
                self.visit(kid, &here, seen);
            }
            return;
        }
        let mut odd = direct || fields_below > 0 || here.name.is_empty();
        let widgets: Vec<QPdfDictionary> = if kids.is_empty() {
            vec![node.as_object().clone().into()]
        } else {
            kids.into_iter()
                .filter_map(|k| {
                    let k = dict(k);
                    odd |= k
                        .as_ref()
                        .is_none_or(|k| id(k).0 == 0 || k.has("/Kids") || !seen.insert(id(k)));
                    k
                })
                .collect()
        };
        self.fields.push(Field {
            dict: node,
            parents: here.parents.into_iter().map(Into::into).collect(),
            name: here.name,
            kind: here.kind,
            flags: here.flags,
            value: here.value,
            widgets,
            odd,
        });
    }
}

/// Facts about the whole file that decide whether a field is safe to flatten.
struct Context<'a> {
    form: &'a Form,
    pages: &'a [QPdfDictionary],
    /// The page or pages that list each widget.
    homes: HashMap<FieldId, Vec<usize>>,
    xfa: bool,
    scripts: bool,
    /// Viewers draw the fields themselves and ignore the stored look.
    redrawn: bool,
}

impl<'a> Context<'a> {
    fn new(doc: &QPdf, pages: &'a [QPdfDictionary], form: &'a Form) -> Self {
        let mut homes: HashMap<FieldId, Vec<usize>> = HashMap::new();
        for (index, page) in pages.iter().enumerate() {
            for widget in widgets(page) {
                homes.entry(id(&widget)).or_default().push(index);
            }
        }
        let acroform = acroform(doc);
        let has = |key: &str| {
            acroform
                .as_ref()
                .and_then(|f| f.get(key))
                .filter(|v| v.get_type() != QPdfObjectType::Null)
        };
        Self {
            form,
            pages,
            homes,
            xfa: has("/XFA").is_some(),
            scripts: has("/CO").is_some_and(|c| array(c).is_none_or(|c| !c.is_empty()))
                || has_scripts(doc, pages, form),
            redrawn: has("/NeedAppearances")
                .is_some_and(|v| v.get_type() != QPdfObjectType::Boolean || v.as_bool()),
        }
    }

    fn state(&self, field: &Field) -> FieldState {
        let signature = field.kind == "/Sig";
        let has_value = |d: &QPdfDictionary| {
            d.get("/V")
                .is_some_and(|v| v.get_type() != QPdfObjectType::Null)
        };
        if signature && (field.value.is_some() || field.widgets.iter().any(has_value)) {
            return FieldState::Signed;
        }
        match self.check(field) {
            Err(why) => FieldState::Blocked(why),
            Ok(()) if signature => FieldState::EmptySignature,
            Ok(()) => FieldState::Flattens,
        }
    }

    fn check(&self, field: &Field) -> Result<(), Blocked> {
        if self.xfa {
            return Err(Blocked::Xfa);
        }
        let same_name = |f: &&Field| f.name == field.name;
        if self.form.incomplete
            || field.odd
            || self.form.fields.iter().filter(same_name).count() != 1
        {
            return Err(Blocked::Structure);
        }
        if self.scripts {
            return Err(Blocked::Scripts);
        }
        for widget in &field.widgets {
            let home = match self.homes.get(&id(widget)).map(Vec::as_slice) {
                Some([page]) => &self.pages[*page],
                _ => return Err(Blocked::Structure),
            };
            if !can_add_to(home) {
                return Err(Blocked::Page);
            }
            let turned = inherited(home, "/Rotate")
                .and_then(number)
                .is_some_and(|r| r % 360.0 != 0.0);
            let flags = flags(widget);
            if flags & (HIDDEN_FLAGS | TOGGLE_NO_VIEW) != 0
                || (turned && flags & NO_ROTATE != 0)
                || widget.has("/OC")
            {
                return Err(Blocked::Display);
            }
            look(field, widget)?;
        }
        self.check_value(field)
    }

    /// Makes sure the stored look agrees with the stored value. When they differ,
    /// viewers show different things and there is no right answer.
    fn check_value(&self, field: &Field) -> Result<(), Blocked> {
        let unless = |ok: bool| if ok { Ok(()) } else { Err(Blocked::Display) };
        match field.kind.as_str() {
            "/Sig" => Ok(()),
            "/Btn" if field.flags & PUSH_BUTTON != 0 => {
                let drawn_by_viewer = |w: &QPdfDictionary| {
                    !w.has("/AP") && w.get("/MK").and_then(dict).is_some_and(|m| m.has("/CA"))
                };
                unless(!self.redrawn && !field.widgets.iter().any(drawn_by_viewer))
            }
            "/Btn" => {
                let on = match &field.value {
                    None => None,
                    Some(v) if v.get_type() == QPdfObjectType::Name => {
                        Some(v.as_name()).filter(|v| v != "/Off")
                    }
                    Some(_) => return Err(Blocked::Display),
                };
                let shown: Vec<String> = field
                    .widgets
                    .iter()
                    .filter_map(|w| name(w, "/AS"))
                    .filter(|s| s != "/Off")
                    .collect();
                let radio_ok = field.flags & RADIO == 0 || shown.len() <= 1;
                unless(
                    radio_ok
                        && shown.iter().all(|s| Some(s) == on.as_ref())
                        && on.is_some() != shown.is_empty(),
                )
            }
            "/Tx" | "/Ch" => {
                if field.kind == "/Ch" && field.flags & COMBO == 0 {
                    return Err(Blocked::Display);
                }
                let value = match &field.value {
                    None => String::new(),
                    Some(v) if v.get_type() == QPdfObjectType::String => {
                        shown_choice(&field.dict, v.as_string())
                    }
                    Some(_) => return Err(Blocked::Display),
                };
                let value = without_spaces(&value);
                let hidden = field.flags & PASSWORD != 0 && field.kind == "/Tx";
                unless(value.is_empty() || !(self.redrawn || hidden))?;
                for widget in &field.widgets {
                    let shown = match look(field, widget)? {
                        None => String::new(),
                        Some(l) => without_spaces(&shown_text(&l.data).ok_or(Blocked::Display)?),
                    };
                    unless(shown == value)?;
                }
                Ok(())
            }
            _ => Err(Blocked::Structure),
        }
    }
}

/// For a list, the text that belongs to the stored value.
fn shown_choice(field: &QPdfDictionary, value: String) -> String {
    let options = field.get("/Opt").and_then(array);
    let pairs = options.iter().flat_map(|o| o.iter()).filter_map(array);
    for pair in pairs {
        if let (Some(export), Some(label)) = (pair.get(0), pair.get(1))
            && export.get_type() == QPdfObjectType::String
            && label.get_type() == QPdfObjectType::String
            && export.as_string() == value
        {
            return label.as_string();
        }
    }
    value
}

fn without_spaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// What a widget shows, ready to be drawn on the page.
struct Look {
    stream: QPdfStream,
    data: Vec<u8>,
    /// Puts the look where the widget is.
    placed: [f64; 6],
}

/// `None` if the widget shows nothing.
fn look(field: &Field, widget: &QPdfDictionary) -> Result<Option<Look>, Blocked> {
    let unclear = Blocked::Display;
    let Some(normal) = widget
        .get("/AP")
        .and_then(dict)
        .and_then(|ap| ap.get("/N"))
        .filter(|n| n.get_type() != QPdfObjectType::Null)
    else {
        return Ok(None);
    };
    let has_states = field.kind == "/Btn" && field.flags & PUSH_BUTTON == 0;
    let stream = match (normal.get_type(), has_states) {
        (QPdfObjectType::Stream, false) => normal,
        (QPdfObjectType::Dictionary, true) => {
            let state = name(widget, "/AS").ok_or(unclear)?;
            match dict(normal).and_then(|n| n.get(&state)) {
                Some(s) if s.get_type() == QPdfObjectType::Stream => s,
                _ if state == "/Off" => return Ok(None),
                _ => return Err(unclear),
            }
        }
        _ => return Err(unclear),
    };
    let stream: QPdfStream = stream.into();
    let data = stream
        .get_data(StreamDecodeLevel::Generalized)
        .map_err(|_| unclear)?
        .as_ref()
        .to_vec();
    let info = stream.get_dictionary();
    // Old files may lean on resources stored elsewhere, and viewers then differ.
    if !info.has("/Resources") && uses_resources(&data) {
        return Err(unclear);
    }
    let area = widget.get("/Rect").and_then(rect).ok_or(unclear)?;
    let bbox = info.get("/BBox").and_then(rect).ok_or(unclear)?;
    let m = match info.get("/Matrix") {
        None => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        Some(m) => {
            let v: Vec<f64> = array(m).ok_or(unclear)?.iter().filter_map(number).collect();
            <[f64; 6]>::try_from(v).map_err(|_| unclear)?
        }
    };
    let corners = [
        (bbox.x0, bbox.y0),
        (bbox.x1, bbox.y0),
        (bbox.x0, bbox.y1),
        (bbox.x1, bbox.y1),
    ]
    .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
    let min = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
    let max = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (x0, y0) = (min(corners.map(|c| c.0)), min(corners.map(|c| c.1)));
    let (x1, y1) = (max(corners.map(|c| c.0)), max(corners.map(|c| c.1)));
    let (sx, sy) = (area.width() / (x1 - x0), area.height() / (y1 - y0));
    let placed = [sx, 0.0, 0.0, sy, area.x0 - x0 * sx, area.y0 - y0 * sy];
    if !(placed.iter().all(|v| v.is_finite()) && sx > 0.0 && sy > 0.0) {
        return Err(unclear);
    }
    Ok(Some(Look {
        stream,
        data,
        placed,
    }))
}

fn uses_resources(content: &[u8]) -> bool {
    let mut rest = content;
    while let Some((token, after)) = next_token(rest) {
        if matches!(
            token,
            b"Tf" | b"Do" | b"gs" | b"cs" | b"CS" | b"scn" | b"SCN" | b"sh" | b"BDC" | b"BI"
        ) {
            return true;
        }
        rest = after;
    }
    false
}

/// True if new content can go on the page without being affected by what is there.
pub(crate) fn can_add_to(page: &QPdfDictionary) -> bool {
    match page.get("/Contents") {
        Some(_) => page
            .get_page_content_data()
            .is_ok_and(|data| is_balanced(data.as_ref()) && is_closed(data.as_ref())),
        None => true,
    }
}

/// Built-in scripts that only look at their own field.
const LOCAL_SCRIPTS: [&str; 6] = [
    "AFNumber_",
    "AFPercent_",
    "AFDate_",
    "AFTime_",
    "AFSpecial_",
    "AFRange_Validate",
];

/// True if any script could use another field.
fn has_scripts(doc: &QPdf, pages: &[QPdfDictionary], form: &Form) -> bool {
    let mut roots: Vec<QPdfObject> = Vec::new();
    let mut add = |d: &QPdfDictionary| {
        roots.extend(["/A", "/AA"].iter().filter_map(|k| d.get(k)));
    };
    if let Some(root) = doc.get_root() {
        add(&root);
        // This can also be a list with a page to go to.
        roots.extend(
            root.get("/OpenAction")
                .filter(|o| dict(o.clone()).is_some()),
        );
        if let Some(scripts) = root
            .get("/Names")
            .and_then(dict)
            .and_then(|n| n.get("/JavaScript"))
        {
            roots.push(scripts);
        }
    }
    let mut add = |d: &QPdfDictionary| {
        roots.extend(["/A", "/AA"].iter().filter_map(|k| d.get(k)));
    };
    for page in pages {
        add(page);
        if let Some(list) = page.get("/Annots").and_then(array) {
            list.iter().filter_map(dict).for_each(|a| add(&a));
        }
    }
    for field in &form.fields {
        field.parents.iter().for_each(&mut add);
        add(&field.dict);
    }
    let mut budget = MAX_NODES;
    roots.into_iter().any(|r| any_script(r, 0, &mut budget))
}

fn any_script(o: QPdfObject, depth: usize, budget: &mut usize) -> bool {
    if depth > MAX_DEPTH || *budget == 0 {
        return true;
    }
    *budget -= 1;
    match o.get_type() {
        QPdfObjectType::Array => {
            array(o).is_some_and(|a| a.iter().any(|i| any_script(i, depth + 1, budget)))
        }
        QPdfObjectType::Dictionary => dict(o).is_some_and(|d| {
            d.keys().into_iter().any(|key| match key.as_str() {
                // These lead back to pages and fields, not to more actions.
                "/Parent" | "/P" | "/Dest" | "/T" | "/Fields" => false,
                // A place to go to, or what happens when the mouse is pressed.
                "/D" if d.get(&key).and_then(dict).is_none() => false,
                "/JS" => d.get(&key).is_some_and(|s| {
                    // Longer scripts are kept in streams and are never just a built-in.
                    s.get_type() != QPdfObjectType::String || !is_local(&s.as_string())
                }),
                _ => d
                    .get(&key)
                    .is_some_and(|v| any_script(v, depth + 1, budget)),
            })
        }),
        _ => false,
    }
}

fn is_local(script: &str) -> bool {
    script.split(';').map(str::trim).all(|s| {
        s.is_empty()
            || (LOCAL_SCRIPTS.iter().any(|l| s.starts_with(l))
                && s.matches('(').count() == 1
                && s.ends_with(')'))
    })
}

fn acroform(doc: &QPdf) -> Option<QPdfDictionary> {
    doc.get_root()?.get("/AcroForm").and_then(dict)
}

fn widgets(page: &QPdfDictionary) -> Vec<QPdfDictionary> {
    page.get("/Annots")
        .and_then(array)
        .map(|list| {
            list.iter()
                .filter_map(dict)
                .filter(|a| name(a, "/Subtype").as_deref() == Some("/Widget"))
                .collect()
        })
        .unwrap_or_default()
}

fn id(d: &QPdfDictionary) -> FieldId {
    FieldId(d.get_id(), d.get_generation())
}

fn object_id(o: &QPdfObject) -> FieldId {
    FieldId(o.get_id(), o.get_generation())
}

#[allow(clippy::cast_possible_truncation)]
fn int(d: &QPdfDictionary, key: &str) -> i64 {
    d.get(key).and_then(number).unwrap_or_default() as i64
}

fn flags(widget: &QPdfDictionary) -> i64 {
    int(widget, "/F")
}

pub(crate) fn name(d: &QPdfDictionary, key: &str) -> Option<String> {
    d.get(key)
        .filter(|v| v.get_type() == QPdfObjectType::Name)
        .map(|v| v.as_name())
}

pub(crate) fn text(d: &QPdfDictionary, key: &str) -> Option<String> {
    d.get(key)
        .filter(|v| v.get_type() == QPdfObjectType::String)
        .map(|v| v.as_string())
}

/// Makes text from the file safe to show in a question. Invisible characters
/// could otherwise change how the question reads.
fn clean(s: &str) -> String {
    let visible: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .collect();
    let visible = visible.trim();
    if visible.chars().count() > 60 {
        visible.chars().take(57).chain("...".chars()).collect()
    } else {
        visible.to_owned()
    }
}

/// True if the filled shape and the rectangle share any area or edge.
fn touches(shape: &[Point], r: &Rect) -> bool {
    let edges = || {
        shape
            .iter()
            .zip(shape.iter().cycle().skip(1))
            .take(shape.len())
    };
    if edges().any(|(a, b)| crosses(*a, *b, r)) {
        return true;
    }
    // No edge inside: either apart, or the shape is all around the rectangle.
    let mut winding = 0;
    for (a, b) in edges() {
        let side = (b.x - a.x) * (r.y0 - a.y) - (r.x0 - a.x) * (b.y - a.y);
        if a.y <= r.y0 && b.y > r.y0 && side > 0.0 {
            winding += 1;
        } else if a.y > r.y0 && b.y <= r.y0 && side < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

/// True if any part of the line from `a` to `b` is in the rectangle.
fn crosses(a: Point, b: Point, r: &Rect) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, delta, low, high) in [(a.x, b.x - a.x, r.x0, r.x1), (a.y, b.y - a.y, r.y0, r.y1)] {
        if delta == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (t0, t1) = ((low - start) / delta, (high - start) / delta);
            from = from.max(t0.min(t1));
            to = to.min(t0.max(t1));
        }
    }
    from <= to
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect {
        x0: 10.0,
        y0: 10.0,
        x1: 20.0,
        y1: 20.0,
    };

    fn shape(points: &[(f64, f64)]) -> Vec<Point> {
        points.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    #[test]
    fn touching_means_real_ink_not_its_bounding_box() {
        // Inside, across, and all around.
        assert!(touches(
            &shape(&[(12.0, 12.0), (14.0, 12.0), (13.0, 14.0)]),
            &R
        ));
        assert!(touches(
            &shape(&[(0.0, 14.0), (30.0, 14.0), (30.0, 15.0), (0.0, 15.0)]),
            &R
        ));
        assert!(touches(
            &shape(&[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)]),
            &R
        ));
        // The bounding box overlaps, the ink does not.
        assert!(!touches(
            &shape(&[(0.0, 18.0), (0.0, 40.0), (12.0, 40.0)]),
            &R
        ));
        assert!(!touches(
            &shape(&[(30.0, 0.0), (40.0, 0.0), (40.0, 40.0)]),
            &R
        ));
    }

    #[test]
    fn only_built_in_formatting_scripts_are_trusted() {
        for s in [
            "",
            "AFDate_FormatEx(\"dd/mm/yyyy\");",
            "AFNumber_Keystroke(2, 0, 0, 0, \"\", true); ",
        ] {
            assert!(is_local(s), "{s}");
        }
        for s in [
            "AFSimple_Calculate(\"SUM\", new Array(\"a\"));",
            "getField(\"a\").value = 1",
            "AFNumber_Format(getField(\"a\").value)",
            "AFDate_Format(1); x()",
        ] {
            assert!(!is_local(s), "{s}");
        }
    }

    #[test]
    fn names_from_the_file_cannot_disturb_the_question() {
        assert_eq!(clean(" a\n\u{202e}b\u{0} "), "a b");
        assert_eq!(clean(&"x".repeat(500)).chars().count(), 60);
    }
}
