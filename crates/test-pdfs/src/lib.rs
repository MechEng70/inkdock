// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Builds small PDFs for tests. Never shipped.
//!
//! The files are written byte by byte so each test controls exactly what is in
//! them. Encryption and signing use the qpdf and openssl commands.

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
