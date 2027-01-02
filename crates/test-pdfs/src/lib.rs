// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Builds small PDFs for tests. Never shipped.
//!
//! The files are written byte by byte so each test controls exactly what is in
//! them. Encryption and signing use the qpdf and openssl commands.

use std::fmt::Write as _;
use std::io;
use std::process::Command;

const LETTER: &str = "/MediaBox [0 0 612 792]";
const FONT: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
const RESOURCES: &str =
    "/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>";
const PAGE_CONTENT: &str =
    "BT /F1 24 Tf 120 600 Td (Test page) Tj ET\n0.2 0.4 0.8 rg\n150 300 200 100 re\nf";

/// Objects 1 and 2 are always the catalog and the page tree.
struct Doc {
    objects: Vec<Vec<u8>>,
}

impl Doc {
    fn new() -> Self {
        Self {
            objects: vec![Vec::new(), Vec::new()],
        }
    }

    /// Reserves an object number to be filled in later.
    fn reserve(&mut self) -> usize {
        self.objects.push(Vec::new());
        self.objects.len()
    }

    fn set(&mut self, id: usize, body: impl Into<Vec<u8>>) {
        self.objects[id - 1] = body.into();
    }

    fn add(&mut self, body: impl Into<Vec<u8>>) -> usize {
        let id = self.reserve();
        self.set(id, body);
        id
    }

    fn stream(&mut self, dict: &str, data: &str) -> usize {
        let len = data.len();
        self.add(format!(
            "<< {dict} /Length {len} >>\nstream\n{data}\nendstream"
        ))
    }

    /// Adds a page with its own content stream. `extra` goes in the page dictionary.
    fn page(&mut self, extra: &str, content: &str) -> usize {
        let contents = self.stream("", content);
        self.add(format!(
            "<< /Type /Page /Parent 2 0 R /Contents {contents} 0 R {extra} >>"
        ))
    }

    fn finish(mut self, pages: &[usize], catalog: &str, tree: &str) -> Vec<u8> {
        let kids: Vec<String> = pages.iter().map(|id| format!("{id} 0 R")).collect();
        self.set(1, format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"));
        self.set(
            2,
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} {tree} >>",
                kids.join(" "),
                pages.len()
            ),
        );
        // The comment with high bytes marks the file as binary.
        let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (index, body) in self.objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let size = self.objects.len() + 1;
        out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        let id = "<0123456789abcdef0123456789abcdef>";
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {size} /Root 1 0 R /ID [{id} {id}] >>\nstartxref\n{xref}\n%%EOF\n"
            )
            .as_bytes(),
        );
        out
    }
}

fn one_page(extra: &str, content: &str) -> Vec<u8> {
    let mut doc = Doc::new();
    let page = doc.page(&format!("{extra} {RESOURCES}"), content);
    doc.finish(&[page], "", "")
}

fn assert_right_angle(degrees: u16) {
    assert!(
        matches!(degrees, 0 | 90 | 180 | 270),
        "rotation must be 0, 90, 180 or 270"
    );
}

/// One 612x792 page with some text and a coloured rectangle.
pub fn simple() -> Vec<u8> {
    one_page(LETTER, PAGE_CONTENT)
}

/// A 612x792 page with `/Rotate`. Panics unless `degrees` is 0, 90, 180 or 270.
pub fn rotated(degrees: u16) -> Vec<u8> {
    assert_right_angle(degrees);
    one_page(&format!("{LETTER} /Rotate {degrees}"), PAGE_CONTENT)
}

/// A page whose offset CropBox is inside an offset MediaBox, with `/Rotate`.
pub fn cropped(degrees: u16) -> Vec<u8> {
    assert_right_angle(degrees);
    one_page(
        &format!("/MediaBox [-50 -20 700 900] /CropBox [100 150 500 650] /Rotate {degrees}"),
        PAGE_CONTENT,
    )
}

/// `/Rotate 90`, MediaBox and Resources only on the parent page tree node.
pub fn inherited_rotate() -> Vec<u8> {
    let mut doc = Doc::new();
    let page = doc.page("", PAGE_CONTENT);
    doc.finish(&[page], "", &format!("{LETTER} /Rotate 90 {RESOURCES}"))
}

/// Four pages: A4, Letter landscape, A3 rotated 90, and 200x200.
pub fn mixed_sizes() -> Vec<u8> {
    let mut doc = Doc::new();
    let pages: Vec<usize> = [
        "/MediaBox [0 0 595.28 841.89]",
        "/MediaBox [0 0 792 612]",
        "/MediaBox [0 0 841.89 1190.55] /Rotate 90",
        "/MediaBox [0 0 200 200]",
    ]
    .iter()
    .map(|extra| {
        doc.page(
            &format!("{extra} {RESOURCES}"),
            "BT /F1 12 Tf 20 100 Td (Test page) Tj ET",
        )
    })
    .collect();
    doc.finish(&pages, "", "")
}

/// `n` Letter pages, each showing its number.
pub fn many_pages(n: usize) -> Vec<u8> {
    let mut doc = Doc::new();
    let pages: Vec<usize> = (1..=n)
        .map(|number| {
            doc.page(
                &format!("{LETTER} {RESOURCES}"),
                &format!("BT /F1 24 Tf 72 700 Td (Page {number}) Tj ET"),
            )
        })
        .collect();
    doc.finish(&pages, "", "")
}

/// A Letter page with `/UserUnit`.
pub fn user_unit(unit: f64) -> Vec<u8> {
    one_page(&format!("{LETTER} /UserUnit {unit}"), PAGE_CONTENT)
}

/// Content that leaves a `q` unrestored and a scale and shift active.
pub fn unbalanced() -> Vec<u8> {
    one_page(LETTER, &format!("q\n0.5 0 0 0.5 30 40 cm\n{PAGE_CONTENT}"))
}

/// Content that stops in the middle of `tail`, as in a file that was cut off.
pub fn cut_content(tail: &str) -> Vec<u8> {
    one_page(LETTER, &format!("{PAGE_CONTENT}\n{tail}"))
}

/// Packed content that stops in the middle of a text, before its packing says
/// that it ends. This is what an interrupted download or a bad disk leaves.
pub fn cut_packed_content() -> Vec<u8> {
    let text = format!("{PAGE_CONTENT}\nBT /F1 12 Tf 72 72 Td (The end is mis");
    // One block that is stored as it is, and says that it is longer.
    let length = (text.len() as u16) + 400;
    let mut data = vec![0x78, 0x01, 0x01];
    data.extend(length.to_le_bytes());
    data.extend((!length).to_le_bytes());
    data.extend(text.as_bytes());
    let mut doc = Doc::new();
    let mut stream = format!(
        "<< /Filter /FlateDecode /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    stream.extend(data);
    stream.extend(b"\nendstream");
    let contents = doc.add(stream);
    let page = doc.add(format!(
        "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Contents {contents} 0 R >>"
    ));
    doc.finish(&[page], "", "")
}

/// Two pages that share one list of notes, with a gray box at [100 600 400 640].
pub fn shared_box() -> Vec<u8> {
    let mut doc = Doc::new();
    let look = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [100 600 400 640]",
        "0.7 g 100 600 300 40 re f",
    );
    let note = doc.add(format!(
        "<< /Type /Annot /Subtype /Square /Rect [100 600 400 640] /F 4 /AP << /N {look} 0 R >> >>"
    ));
    let list = doc.add(format!("[{note} 0 R]"));
    let pages = [1, 2].map(|_| {
        doc.page(
            &format!("{LETTER} {RESOURCES} /Annots {list} 0 R"),
            PAGE_CONTENT,
        )
    });
    doc.finish(&pages, "", "")
}

/// `/Contents` is three streams, with one rectangle's operands split across two.
pub fn content_array() -> Vec<u8> {
    let mut doc = Doc::new();
    let parts = [
        "BT /F1 24 Tf 120 600 Td (Test page) Tj ET",
        "0.8 0.2 0.2 rg\n100 500",
        "200 50 re\nf",
    ]
    .map(|data| format!("{} 0 R", doc.stream("", data)));
    let page = doc.add(format!(
        "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Contents [{}] >>",
        parts.join(" ")
    ));
    doc.finish(&[page], "", "")
}

/// Two pages sharing one indirect `/Resources` that already has an `/XObject`.
pub fn shared_resources() -> Vec<u8> {
    let mut doc = Doc::new();
    // Reserved first so that it is always object 3.
    let resources = doc.reserve();
    let square = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 50 50]",
        "0 0.6 0.3 rg\n0 0 50 50 re\nf",
    );
    doc.set(
        resources,
        format!("<< /Font << /F1 {FONT} >> /XObject << /Sq {square} 0 R >> >>"),
    );
    let pages = [1, 2].map(|number| {
        doc.page(
            &format!("{LETTER} /Resources {resources} 0 R"),
            &format!("BT /F1 24 Tf 72 700 Td (Page {number}) Tj ET\nq 1 0 0 1 100 100 cm /Sq Do Q"),
        )
    });
    doc.finish(&pages, "", "")
}

/// A page with no `/Resources` and no `/Contents`. `qpdf --check` warns about
/// the missing `/Resources`.
pub fn no_resources() -> Vec<u8> {
    let mut doc = Doc::new();
    let page = doc.add(format!("<< /Type /Page /Parent 2 0 R {LETTER} >>"));
    doc.finish(&[page], "", "")
}

/// A text field "name" with an opaque white appearance, a checkbox "agree" and
/// an unsigned signature field "sig".
pub fn form() -> Vec<u8> {
    let mut doc = Doc::new();
    let font = doc.add(FONT);
    let white = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 300 40]",
        "1 g\n0 0 300 40 re\nf",
    );
    let off = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "1 g\n0 0 20 20 re\nf\n0 G\n0.5 0.5 19 19 re\nS",
    );
    let on = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
        "1 g\n0 0 20 20 re\nf\n0 G\n0.5 0.5 19 19 re\nS\n4 4 m 16 16 l 4 16 m 16 4 l S",
    );
    let page = doc.reserve();
    let widget = format!("/Type /Annot /Subtype /Widget /F 4 /P {page} 0 R");
    let name = doc.add(format!(
        "<< {widget} /FT /Tx /T (name) /Rect [100 600 400 640] /DA (/Helv 12 Tf 0 g) \
         /MK << /BG [1] >> /AP << /N {white} 0 R >> >>"
    ));
    let agree = doc.add(format!(
        "<< {widget} /FT /Btn /T (agree) /Rect [100 550 120 570] /V /Off /AS /Off \
         /AP << /N << /Off {off} 0 R /Yes {on} 0 R >> >> >>"
    ));
    let sig = doc.add(format!(
        "<< {widget} /FT /Sig /T (sig) /Rect [100 100 300 160] >>"
    ));
    let contents = doc.stream("", "BT /F1 18 Tf 100 700 Td (Test form) Tj ET");
    let fields = format!("{name} 0 R {agree} 0 R {sig} 0 R");
    doc.set(
        page,
        format!(
            "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Contents {contents} 0 R \
             /Annots [{fields}] >>"
        ),
    );
    let acroform = format!(
        "/AcroForm << /Fields [{fields}] /DR << /Font << /Helv {font} 0 R >> >> \
         /DA (/Helv 0 Tf 0 g) >>"
    );
    doc.finish(&[page], &acroform, "")
}

/// Changes to `busy_form`, written as raw PDF.
#[derive(Clone, Copy)]
pub struct FormParts<'a> {
    pub rotate: u16,
    /// Added to the form dictionary. `NAME` stands for the name field's object.
    pub acroform: &'a str,
    /// Added to the catalog. `NAME` works here too.
    pub catalog: &'a str,
    /// What the name field holds, and what it shows.
    pub name_value: &'a str,
    pub name_shows: &'a str,
    /// Added to the name field.
    pub name_extra: &'a str,
    pub name_flags: u32,
    /// Added to the signature field.
    pub sig_extra: &'a str,
    /// Added to the content of page 1.
    pub content: &'a str,
}

impl Default for FormParts<'_> {
    fn default() -> Self {
        Self {
            rotate: 0,
            acroform: "",
            catalog: "",
            name_value: "(Ada Lovelace)",
            name_shows: "(Ada Lovelace) Tj",
            name_extra: "",
            name_flags: 4,
            sig_extra: "",
            content: "",
        }
    }
}

/// Two pages with a filled-in form. In page coordinates:
/// - person.name "Full name" [100 600 400 640], filled in
/// - person.city [100 540 400 580], empty
/// - agree [100 500 120 520], ticked
/// - color [100 460 120 480] on both pages, the first one chosen
/// - plan [100 400 250 430], a list showing "Pro"
/// - sig [100 100 300 160], not signed
///
/// What the fields show is red or green, so it cannot be mistaken for ink.
pub fn busy_form(parts: &FormParts) -> Vec<u8> {
    let mut doc = Doc::new();
    let font = doc.add(FONT);
    let form = |w: u32, h: u32| {
        format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 {w} {h}] \
             /Resources << /Font << /Helv {font} 0 R >> >>"
        )
    };
    let boxed = |w: u32, h: u32| format!("0.9 1 0.9 rg 0 0 {w} {h} re f");
    let written = |w: u32, h: u32, shows: &str| {
        format!(
            "{}\n/Tx BMC q BT /Helv 14 Tf 1 0 0 rg 4 12 Td {shows} ET Q EMC",
            boxed(w, h)
        )
    };
    let name_look = doc.stream(&form(300, 40), &written(300, 40, parts.name_shows));
    let empty_look = doc.stream(&form(300, 40), &written(300, 40, ""));
    let plan_look = doc.stream(&form(150, 30), &written(150, 30, "(Pro) Tj"));
    let off = doc.stream(&form(20, 20), &boxed(20, 20));
    let on = doc.stream(
        &form(20, 20),
        &format!("{} 1 0 0 RG 2 w 4 4 m 16 16 l S", boxed(20, 20)),
    );

    let (first, second) = (doc.reserve(), doc.reserve());
    let (person, color) = (doc.reserve(), doc.reserve());
    let widget =
        |page: usize, flags: u32| format!("/Type /Annot /Subtype /Widget /F {flags} /P {page} 0 R");
    let da = "/DA (1 0 0 rg /Helv 14 Tf)";
    let name = doc.add(format!(
        "<< {} /Parent {person} 0 R /FT /Tx /T (name) /TU (Full name) /V {} {da} \
         /Rect [100 600 400 640] /AP << /N {name_look} 0 R >> {} >>",
        widget(first, parts.name_flags),
        parts.name_value,
        parts.name_extra
    ));
    let city = doc.add(format!(
        "<< {} /Parent {person} 0 R /FT /Tx /T (city) {da} \
         /Rect [100 540 400 580] /AP << /N {empty_look} 0 R >> >>",
        widget(first, 4)
    ));
    doc.set(
        person,
        format!("<< /T (person) /Kids [{name} 0 R {city} 0 R] >>"),
    );
    let states = |yes: &str| format!("/AP << /N << /Off {off} 0 R /{yes} {on} 0 R >> >>");
    let agree = doc.add(format!(
        "<< {} /FT /Btn /T (agree) /V /Yes /AS /Yes /Rect [100 500 120 520] {} >>",
        widget(first, 4),
        states("Yes")
    ));
    let red = doc.add(format!(
        "<< {} /Parent {color} 0 R /AS /red /Rect [100 460 120 480] {} >>",
        widget(first, 4),
        states("red")
    ));
    let blue = doc.add(format!(
        "<< {} /Parent {color} 0 R /AS /Off /Rect [100 460 120 480] {} >>",
        widget(second, 4),
        states("blue")
    ));
    doc.set(
        color,
        format!("<< /FT /Btn /Ff 32768 /T (color) /V /red /Kids [{red} 0 R {blue} 0 R] >>"),
    );
    let plan = doc.add(format!(
        "<< {} /FT /Ch /Ff 131072 /T (plan) /Opt [[(b) (Basic)] [(p) (Pro)]] /V (p) {da} \
         /Rect [100 400 250 430] /AP << /N {plan_look} 0 R >> >>",
        widget(first, 4)
    ));
    let sig = doc.add(format!(
        "<< {} /FT /Sig /T (sig) /Rect [100 100 300 160] {} >>",
        widget(first, 4),
        parts.sig_extra
    ));

    let title = doc.stream(
        "",
        &format!(
            "BT /F1 18 Tf 100 700 Td (Busy form) Tj ET {}",
            parts.content
        ),
    );
    let page = format!(
        "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Rotate {}",
        parts.rotate
    );
    doc.set(
        first,
        format!(
            "{page} /Contents {title} 0 R /Annots [{name} 0 R {city} 0 R {agree} 0 R \
             {red} 0 R {plan} 0 R {sig} 0 R] >>"
        ),
    );
    doc.set(second, format!("{page} /Annots [{blue} 0 R] >>"));
    let fill = |s: &str| s.replace("NAME", &format!("{name} 0 R"));
    let catalog = format!(
        "/AcroForm << /Fields [{person} 0 R {agree} 0 R {color} 0 R {plan} 0 R {sig} 0 R] \
         /DR << /Font << /Helv {font} 0 R >> >> {da} {} >> {}",
        fill(parts.acroform),
        fill(parts.catalog)
    );
    doc.finish(&[first, second], &catalog, "")
}

/// An AcroForm with a minimal `/XFA` entry.
pub fn xfa_form() -> Vec<u8> {
    let mut doc = Doc::new();
    let xfa = doc.stream(
        "",
        "<?xml version=\"1.0\"?><xdp:xdp xmlns:xdp=\"http://ns.adobe.com/xdp/\"></xdp:xdp>",
    );
    let page = doc.page(&format!("{LETTER} {RESOURCES}"), PAGE_CONTENT);
    doc.finish(
        &[page],
        &format!("/AcroForm << /Fields [] /XFA {xfa} 0 R >>"),
        "",
    )
}

/// A page with one web link annotation and no JavaScript.
pub fn javascript_free_links() -> Vec<u8> {
    let mut doc = Doc::new();
    let link = doc.add(
        "<< /Type /Annot /Subtype /Link /Rect [120 590 250 625] /Border [0 0 0] \
         /A << /S /URI /URI (https://example.invalid/) >> >>",
    );
    let page = doc.page(
        &format!("{LETTER} {RESOURCES} /Annots [{link} 0 R]"),
        PAGE_CONTENT,
    );
    doc.finish(&[page], "", "")
}

/// [`simple`] with a wrong `startxref` offset, which qpdf can repair.
pub fn damaged() -> Vec<u8> {
    let mut pdf = simple();
    let marker = b"startxref\n";
    if let Some(at) = pdf.windows(marker.len()).rposition(|w| w == marker) {
        pdf.truncate(at + marker.len());
        pdf.extend_from_slice(b"7\n%%EOF\n");
    }
    pdf
}

/// Opens without a complaint, but an image on the page is broken. qpdf only
/// notices that while writing.
pub fn broken_image() -> Vec<u8> {
    let mut doc = Doc::new();
    let image = doc.add("<< /Type /XObject /Subtype /Image /Width 4 ) /Height >>");
    let page = doc.page(
        &format!("{LETTER} /Resources << /XObject << /Im1 {image} 0 R >> >>"),
        PAGE_CONTENT,
    );
    doc.finish(&[page], "", "")
}

/// A page that is cropped, turned and has a large `/UserUnit`, all at once.
pub fn cropped_unit(degrees: u16, unit: f64) -> Vec<u8> {
    assert_right_angle(degrees);
    one_page(
        &format!(
            "/MediaBox [-50 -20 700 900] /CropBox [100.25 150.5 500 650] /Rotate {degrees} \
             /UserUnit {unit}"
        ),
        PAGE_CONTENT,
    )
}

/// A page with notes by other people, in page coordinates:
/// - a yellow highlight [100 590 300 630], with its own look
/// - a green line made by another program [350 500 450 560]
/// - a text note [500 700 520 720] with its window
/// - two entries that are no notes at all
pub fn notes() -> Vec<u8> {
    let mut doc = Doc::new();
    let page = doc.reserve();
    let yellow = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [100 590 300 630]",
        "1 1 0 rg 100 590 200 40 re f",
    );
    let green = doc.stream(
        "/Type /XObject /Subtype /Form /BBox [350 500 450 560]",
        "0 0.6 0.2 RG 4 w 355 505 m 445 555 l S",
    );
    let highlight = doc.add(format!(
        "<< /Type /Annot /Subtype /Highlight /P {page} 0 R /Rect [100 590 300 630] /F 4 \
         /QuadPoints [100 630 300 630 100 590 300 590] /C [1 1 0] /T (Reviewer) \
         /Contents (Check this \\(twice\\)) /NM (other-1) /AP << /N {yellow} 0 R >> >>"
    ));
    let ink = doc.add(format!(
        "<< /Type /Annot /Subtype /Ink /P {page} 0 R /Rect [350 500 450 560] /F 4 \
         /InkList [[355 505 445 555]] /C [0 0.6 0.2] /BS << /W 4.0 >> /NM (other-2) \
         /AP << /N {green} 0 R >> >>"
    ));
    let window = doc.reserve();
    let note = doc.add(format!(
        "<< /Type /Annot /Subtype /Text /P {page} 0 R /Rect [500 700 520 720] /F 28 \
         /Contents (A note) /T (Reviewer) /NM (other-3) /Popup {window} 0 R >>"
    ));
    doc.set(
        window,
        format!(
            "<< /Type /Annot /Subtype /Popup /P {page} 0 R /Rect [400 600 600 700] \
             /Parent {note} 0 R /Open false >>"
        ),
    );
    let contents = doc.stream("", PAGE_CONTENT);
    doc.set(
        page,
        format!(
            "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Contents {contents} 0 R \
             /Annots [{highlight} 0 R null {ink} 0 R 7 {note} 0 R {window} 0 R] >>"
        ),
    );
    doc.finish(&[page], "", "")
}

/// Two pages that share one list of notes, which holds one link.
pub fn shared_notes() -> Vec<u8> {
    let mut doc = Doc::new();
    let link = doc.add(
        "<< /Type /Annot /Subtype /Link /Rect [120 590 250 625] /Border [0 0 0] \
         /A << /S /URI /URI (https://example.invalid/) >> >>",
    );
    let list = doc.add(format!("[{link} 0 R]"));
    let pages = [1, 2].map(|_| {
        doc.page(
            &format!("{LETTER} {RESOURCES} /Annots {list} 0 R"),
            PAGE_CONTENT,
        )
    });
    doc.finish(&pages, "", "")
}

/// A cloud as drawing programs make it: half circles along a box, outwards.
fn cloud([x0, y0, x1, y1]: [f64; 4], bumps: [u32; 2]) -> String {
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
    let mut out = format!("{x0:.2} {y0:.2} m\n");
    for (side, ends) in corners.windows(2).enumerate() {
        let count = f64::from(bumps[side % 2]);
        // Half a bump along the side, and the same outwards.
        let (dx, dy) = (
            (ends[1].0 - ends[0].0) / count / 2.0,
            (ends[1].1 - ends[0].1) / count / 2.0,
        );
        let (ox, oy) = (dy, -dx);
        let k = 0.5523;
        for i in 0..bumps[side % 2] {
            let (x, y) = (
                ends[0].0 + dx * 2.0 * f64::from(i),
                ends[0].1 + dy * 2.0 * f64::from(i),
            );
            let p = |along: f64, out: f64| {
                format!(
                    "{:.2} {:.2}",
                    x + dx * along + ox * out,
                    y + dy * along + oy * out
                )
            };
            let _ = writeln!(
                out,
                "{} {} {} c\n{} {} {} c",
                p(0.0, k),
                p(1.0 - k, 1.0),
                p(1.0, 1.0),
                p(1.0 + k, 1.0),
                p(2.0, k),
                p(2.0, 0.0),
            );
        }
    }
    out + "h\n"
}

/// What a program for drawings adds to a page: each with its `/Rect` in page
/// coordinates and its color from 0 to 255, in the order of [`drawing_notes`].
pub const DRAWING_NOTES: [(&str, [u32; 4], [u8; 3]); 4] = [
    ("Polygon", [60, 430, 260, 560], [204, 0, 153]),
    ("Square", [330, 430, 530, 560], [0, 153, 153]),
    ("Line", [60, 190, 540, 250], [255, 128, 0]),
    ("FreeText", [330, 640, 530, 720], [0, 128, 0]),
];

/// Where a point of a page of 612 x 792 is shown, from its upper left corner, if the
/// page has this `/Rotate`.
pub fn shown_at(degrees: u16, x: f64, y: f64) -> (f64, f64) {
    assert_right_angle(degrees);
    match degrees {
        0 => (x, 792.0 - y),
        90 => (y, x),
        180 => (612.0 - x, y),
        _ => (792.0 - y, 612.0 - x),
    }
}

/// A page with `/Rotate` and the marks that programs for drawings make: a cloud of
/// many corners, a box with a cloudy border, a line with an arrow, and text.
/// With `have_looks` each has a look of its own. Without, the PDF program has to
/// draw it from the other entries.
pub fn drawing_notes(degrees: u16, have_looks: bool) -> Vec<u8> {
    assert_right_angle(degrees);
    let mut doc = Doc::new();
    let page = doc.reserve();
    let drawn = [
        cloud([72.0, 442.0, 248.0, 548.0], [8, 5]) + "S",
        cloud([342.0, 442.0, 518.0, 548.0], [8, 5]) + "S",
        "70 200 m 530 240 l S 518 232 m 530 240 l 516 245 l S".to_owned(),
        "331.5 641.5 197 77 re S 0 0.502 0 rg BT /F1 16 Tf 342 690 Td (Hole 12 mm) Tj \
         0 -24 Td (see sheet 2) Tj ET"
            .to_owned(),
    ];
    let more = [
        "/Vertices [72 442 248 442 248 548 72 548] /BE << /S /C /I 2 >> /IT /PolygonCloud",
        "/BE << /S /C /I 2 >> /RD [12 12 12 12]",
        "/L [70 200 530 240] /LE [/None /OpenArrow]",
        "/DA (0 0.502 0 rg /Helv 16 Tf) /DS (font: 16pt Helvetica; color: #008000)",
    ];
    let notes: Vec<String> = DRAWING_NOTES
        .iter()
        .zip(drawn)
        .zip(more)
        .enumerate()
        .map(|(i, (((kind, [x0, y0, x1, y1], color), commands), more))| {
            let rect = format!("[{x0} {y0} {x1} {y1}]");
            let [r, g, b] = color.map(|v| f64::from(v) / 255.0);
            let color = format!("{r:.3} {g:.3} {b:.3}");
            let look = if have_looks {
                let form = doc.stream(
                    &format!("/Type /XObject /Subtype /Form /BBox {rect} {RESOURCES}"),
                    &format!("{color} RG 3 w {commands}"),
                );
                format!("/AP << /N {form} 0 R >>")
            } else {
                String::new()
            };
            // The color of a text is that of its paper.
            let paint = if *kind == "FreeText" { "1 1 1" } else { &color };
            let note = doc.add(format!(
                "<< /Type /Annot /Subtype /{kind} /P {page} 0 R /Rect {rect} /F 4 /C [{paint}] \
                 /BS << /W 3 /S /S >> /T (Reviewer) /Contents (Hole 12 mm) /NM (drawing-{i}) \
                 /M (D:20270101120000Z) {more} {look} >>"
            ));
            format!("{note} 0 R")
        })
        .collect();
    let contents = doc.stream("", PAGE_CONTENT);
    doc.set(
        page,
        format!(
            "<< /Type /Page /Parent 2 0 R {LETTER} /Rotate {degrees} {RESOURCES} \
             /Contents {contents} 0 R /Annots [{}] >>",
            notes.join(" ")
        ),
    );
    doc.finish(&[page], "", "")
}

/// A place on [`sheet`] for one mark, in points of the page as shown.
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The twelve empty frames on [`sheet`], row by row.
pub fn sheet_places() -> Vec<Place> {
    (0..12)
        .map(|i| Place {
            x: 72.0 + f64::from(i % 4) * 276.0,
            y: 340.0 + f64::from(i / 4) * 116.0,
            width: 252.0,
            height: 84.0,
        })
        .collect()
}

/// A made-up drawing on one B-size sheet, 17 x 11 inches as shown. The page is
/// stored upright and turned with `/Rotate 90`, as many drawing programs do.
/// Each of `labels` is printed below its frame of [`sheet_places`].
pub fn sheet(labels: &[&str]) -> Vec<u8> {
    let mut c = String::from("0 1 -1 0 792 0 cm\n0 G 0 g 1.5 w 36 36 1152 720 re S\n");
    let mut text = |size: f64, x: f64, y: f64, what: &str| {
        let what = what
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        c.push_str(&format!(
            "BT /F1 {size} Tf {x:.2} {:.2} Td ({what}) Tj ET\n",
            792.0 - y
        ));
    };
    text(16.0, 72.0, 72.0, "EXAMPLE PLATE");
    text(
        10.0,
        72.0,
        90.0,
        "Made-up drawing for a test. Not a real part.",
    );
    text(9.0, 262.0, 118.0, "120.0");
    text(9.0, 480.0, 205.0, "60.0");
    text(9.0, 560.0, 150.0, "4 x 6.5 THRU");
    text(9.0, 560.0, 166.0, "Material: aluminum, 5 mm");
    text(9.0, 560.0, 182.0, "Break sharp edges");
    text(9.0, 940.0, 716.0, "TEST-001   REV A   SCALE 1:1");
    for (place, label) in sheet_places().iter().zip(labels) {
        text(9.0, place.x, place.y + place.height + 13.0, label);
    }
    // The plate with four holes, its dimensions, and the title block.
    c.push_str("1 w 132 540 330 124 re S\n0.4 w\n");
    for (x, y) in [(156, 564), (438, 564), (156, 640), (438, 640)] {
        c.push_str(&format!(
            "{} {y} m {} {y} l S {x} {} m {x} {} l S {} {} 12 12 re S\n",
            x - 12,
            x + 12,
            y - 12,
            y + 12,
            x - 6,
            y - 6
        ));
    }
    c.push_str("132 670 m 462 670 l S 470 540 m 470 664 l S 900 60 264 40 re S\n0.6 G\n");
    for p in sheet_places() {
        c.push_str(&format!(
            "{} {} {} {} re S\n",
            p.x,
            792.0 - p.y - p.height,
            p.width,
            p.height
        ));
    }
    one_page("/MediaBox [0 0 792 1224] /Rotate 90", &c)
}

/// Bytes that are not a PDF.
pub fn garbage() -> Vec<u8> {
    b"This is a plain text file, not a PDF.\n".to_vec()
}

fn run(command: &mut Command) -> io::Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let out = command.output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{name} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// [`simple`] encrypted with 256 bit AES by the `qpdf` command.
pub fn encrypted(user: &str, owner: &str, allow_modify: bool) -> io::Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("in.pdf"), simple())?;
    let modify = if allow_modify { "all" } else { "none" };
    run(Command::new("qpdf")
        .current_dir(dir.path())
        .arg("--encrypt")
        .arg(format!("--user-password={user}"))
        .arg(format!("--owner-password={owner}"))
        .args(["--bits=256", &format!("--modify={modify}"), "--"])
        .args(["in.pdf", "out.pdf"]))?;
    std::fs::read(dir.path().join("out.pdf"))
}

/// Width of each number in the `/ByteRange` placeholder.
const RANGE_WIDTH: usize = 10;
/// Hex digits reserved for the signature.
const SIGNATURE_HEX: usize = 8192;

/// A one page PDF with a real signature by a throwaway self-signed certificate.
///
/// The key and certificate come from `openssl` and are deleted afterwards. No
/// certificate database is opened.
pub fn signed() -> io::Result<Vec<u8>> {
    let blank = "0".repeat(RANGE_WIDTH);
    let hole = "0".repeat(SIGNATURE_HEX);
    let mut doc = Doc::new();
    let value = doc.add(format!(
        "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached \
         /ByteRange [0 {blank} {blank} {blank}] /Contents <{hole}> >>"
    ));
    let page = doc.reserve();
    let field = doc.add(format!(
        "<< /Type /Annot /Subtype /Widget /F 132 /P {page} 0 R /FT /Sig /T (sig) \
         /Rect [0 0 0 0] /V {value} 0 R >>"
    ));
    let contents = doc.stream("", PAGE_CONTENT);
    doc.set(
        page,
        format!(
            "<< /Type /Page /Parent 2 0 R {LETTER} {RESOURCES} /Contents {contents} 0 R \
             /Annots [{field} 0 R] >>"
        ),
    );
    let acroform = format!("/AcroForm << /Fields [{field} 0 R] /SigFlags 3 >>");
    let mut pdf = doc.finish(&[page], &acroform, "");

    // Everything except the `<...>` of /Contents is signed.
    let find = |needle: &[u8]| {
        pdf.windows(needle.len())
            .position(|w| w == needle)
            .ok_or_else(|| io::Error::other("placeholder not found"))
    };
    let start = find(b"/Contents <")? + b"/Contents ".len();
    let end = start + SIGNATURE_HEX + 2;
    let range = find(b"/ByteRange [0 ")? + b"/ByteRange [0 ".len();
    let numbers = format!(
        "{start:<RANGE_WIDTH$} {end:<RANGE_WIDTH$} {:<RANGE_WIDTH$}",
        pdf.len() - end
    );
    pdf[range..range + numbers.len()].copy_from_slice(numbers.as_bytes());

    let signature = sign(&[&pdf[..start], &pdf[end..]].concat())?;
    let hex: String = signature.iter().map(|b| format!("{b:02x}")).collect();
    if hex.len() > SIGNATURE_HEX {
        return Err(io::Error::other("signature larger than the space for it"));
    }
    pdf[start + 1..start + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(pdf)
}

/// A detached DER CMS signature over `data`.
fn sign(data: &[u8]) -> io::Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("data"), data)?;
    run(Command::new("openssl")
        .current_dir(dir.path())
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-noenc", "-days", "2",
        ])
        .args(["-subj", "/CN=InkDock test signer"])
        .args(["-keyout", "key.pem", "-out", "cert.pem"]))?;
    run(Command::new("openssl")
        .current_dir(dir.path())
        .args([
            "cms", "-sign", "-binary", "-md", "sha256", "-outform", "DER",
        ])
        .args(["-signer", "cert.pem", "-inkey", "key.pem"])
        .args(["-in", "data", "-out", "sig.der"]))?;
    std::fs::read(dir.path().join("sig.der"))
}

/// One way to draw the highlighter on [`highlighters`].
pub struct Way<'a> {
    pub title: &'a str,
    /// From 0 to 255.
    pub color: (u8, u8, u8),
    /// From 0 to 1.
    pub strength: f64,
    pub multiply: bool,
}

/// The size of each line of text on [`highlighters`], how far its bar is from
/// the top of the page as shown, and how high the bar is. All in points.
pub const BARS: [(u32, f64, f64); 8] = [
    (8, 196.0, 14.0),
    (9, 226.0, 14.0),
    (10, 256.0, 14.0),
    (11, 286.0, 14.0),
    (12, 316.0, 14.0),
    (13, 350.0, 18.0),
    (14, 384.0, 18.0),
    (15, 418.0, 18.0),
];

/// Where column `i` of [`highlighters`] begins. It is 160 points wide.
#[must_use]
pub fn column(i: usize) -> f64 {
    [48.0, 226.0, 404.0][i]
}

/// One Letter page with the same made-up text in three columns, each with the
/// highlighter drawn in another way. For a look in different PDF programs.
#[must_use]
pub fn highlighters(ways: &[Way; 3]) -> Vec<u8> {
    fn say(c: &mut String, size: u32, x: f64, y: f64, what: &str) {
        c.push_str(&format!(
            "BT /F1 {size} Tf {x:.1} {:.1} Td ({what}) Tj ET\n",
            792.0 - y
        ));
    }
    let mut c = String::from("0 g\n");
    say(&mut c, 16, 48.0, 60.0, "Highlighter test");
    for (i, line) in [
        "Made-up text. Please look at this page in each PDF program.",
        "In which column is the yellow strong enough, and the text below it easy to read?",
        "Is a crossing darker than the rest? It should not be.",
    ]
    .iter()
    .enumerate()
    {
        #[allow(clippy::cast_precision_loss)]
        say(&mut c, 10, 48.0, 80.0 + 14.0 * i as f64, line);
    }
    let mut doc = Doc::new();
    let mut forms = String::new();
    for (i, way) in ways.iter().enumerate() {
        let x = column(i);
        say(&mut c, 12, x, 146.0, &format!("Column {}", i + 1));
        say(&mut c, 9, x, 162.0, way.title);
        for (size, y, high) in BARS {
            // The small letters are in the middle of the bar.
            let base = y + high / 2.0 + f64::from(size) * 0.26;
            let what = format!("{size} pt: torque 9 Nm");
            say(&mut c, size, x + 8.0, base, &what);
        }
        // Below: a drawing in color, a gray area and white text on black.
        say(&mut c, 9, x, 462.0, "On a drawing:");
        c.push_str(&format!(
            "q 1 w 0.11 0.37 0.84 RG {x} 262 70 50 re S 0.88 0.11 0.14 RG {} 262 m {} 312 l S\n",
            x + 80.0,
            x + 150.0
        ));
        c.push_str(&format!(
            "0.8 g {x} 190 70 50 re f 0 g {} 190 70 50 re f 1 g\n",
            x + 80.0
        ));
        say(&mut c, 11, x + 88.0, 581.0, "White");
        c.push_str("0 g\n");
        say(&mut c, 11, x + 8.0, 581.0, "On gray");
        c.push_str("Q\n");
        say(&mut c, 9, x, 630.0, "Two lines that cross:");

        let mut bars = String::new();
        for (_, y, high) in BARS {
            bars.push_str(&bar(x, 792.0 - y - high / 2.0, 156.0, high));
        }
        bars.push_str(&bar(x, 287.0, 156.0, 14.0));
        bars.push_str(&bar(x, 215.0, 156.0, 14.0));
        bars.push_str(&bar(x, 126.0, 156.0, 14.0));
        bars.push_str(&format!(
            "{} 90 m {} 90 l {} 152 l {} 152 l h\n",
            x + 70.0,
            x + 84.0,
            x + 84.0,
            x + 70.0
        ));
        let part = |v: u8| f64::from(v) / 255.0;
        let (r, g, b) = way.color;
        let blend = if way.multiply { "/BM /Multiply " } else { "" };
        let form = doc.stream(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [{} 80 {} 620] /Resources << /ExtGState << /G << /Type /ExtGState {blend}/ca {} >> >> >>",
                x - 8.0,
                x + 170.0,
                way.strength
            ),
            &format!(
                "/G gs\n{:.4} {:.4} {:.4} rg\n{bars}f",
                part(r),
                part(g),
                part(b)
            ),
        );
        forms.push_str(&format!("/H{i} {form} 0 R "));
        c.push_str(&format!("q /H{i} Do Q\n"));
    }
    // Pen lines are above the highlighter.
    for i in 0..3 {
        let x = column(i);
        say(&mut c, 9, x, 720.0, "The red line is above the yellow.");
        c.push_str(&format!(
            "q 2 w 0.88 0.11 0.14 RG {} 104 m {} 148 l S Q\n",
            x + 100.0,
            x + 140.0
        ));
    }
    let font = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";
    let page = doc.page(
        &format!("/MediaBox [0 0 612 792] /Resources << {font} /XObject << {forms}>> >>"),
        &c,
    );
    doc.finish(&[page], "", "")
}

/// A straight line of a highlighter with round ends, from left to right.
/// It turns the same way as the upright one, so that both fill together.
fn bar(x: f64, middle: f64, width: f64, high: f64) -> String {
    let r = high / 2.0;
    let k = r * 0.5523;
    let (low, top, right) = (middle - r, middle + r, x + width);
    format!(
        "{:.2} {low:.2} m {:.2} {low:.2} l {:.2} {low:.2} {right:.2} {:.2} {right:.2} {middle:.2} c \
         {right:.2} {:.2} {:.2} {top:.2} {:.2} {top:.2} c {:.2} {top:.2} l \
         {:.2} {top:.2} {x:.2} {:.2} {x:.2} {middle:.2} c {x:.2} {:.2} {:.2} {low:.2} {:.2} {low:.2} c h\n",
        x + r,
        right - r,
        right - r + k,
        middle - k,
        middle + k,
        right - r + k,
        right - r,
        x + r,
        x + r - k,
        middle + k,
        middle - k,
        x + r - k,
        x + r
    )
}
