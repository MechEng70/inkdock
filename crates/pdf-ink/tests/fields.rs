// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Ink on top of form fields: which fields stop being fillable, what stays
//! visible, and when the app must refuse.

#![allow(clippy::unwrap_used)]

mod support;

use std::process::Command;

use ink_core::Rect;
use pdf_ink::{Blocked, CoveredField, FieldId, FieldState, Mark, PdfError, covered_fields, insert};
use support::*;
use test_pdfs::{FormParts, busy_form};

/// A spot as seen on the unturned page, 45 by 30 points.
const fn spot(x: f64, y: f64) -> Rect {
    Rect {
        x0: x,
        y0: y,
        x1: x + 45.0,
        y1: y + 30.0,
    }
}
const ON_NAME: Rect = spot(200.0, 157.0);
const ON_CITY: Rect = spot(200.0, 217.0);
const ON_AGREE: Rect = spot(95.0, 267.0);
const ON_COLOR: Rect = spot(95.0, 307.0);
const ON_PLAN: Rect = spot(200.0, 362.0);
const ON_SIG: Rect = spot(200.0, 640.0);

fn covered(bytes: &[u8], marks: &[Mark]) -> Vec<CoveredField> {
    covered_fields(bytes, None, marks).unwrap()
}

fn only(bytes: &[u8], target: Rect) -> CoveredField {
    let mut found = covered(bytes, &[mark(bytes, None, 0, target)]);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

fn json(bytes: &[u8], key: &str) -> String {
    let dir = Temp::new();
    let file = dir.write("a.pdf", bytes);
    let out = Command::new("qpdf")
        .args(["--json", &format!("--json-key={key}")])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// Full names of the fields that are left, without repeats.
fn left(bytes: &[u8]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    json(bytes, "acroform")
        .lines()
        .filter_map(|l| l.trim().strip_prefix("\"fullname\": \""))
        .map(|l| l.trim_end_matches(['"', ',']).to_owned())
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

/// Everything outside the ink must look as it did before.
fn assert_rest_unchanged(before: &[u8], after: &[u8], page: usize, ink: Option<Rect>) {
    let (a, b) = (draw(before, None, page), draw(after, None, page));
    assert_eq!((a.width, a.pixels.len()), (b.width, b.pixels.len()));
    let different = a
        .pixels
        .chunks(3)
        .zip(b.pixels.chunks(3))
        .enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8))
        .filter(|(i, _)| {
            let at = |v: usize| (v as f64 + 0.5) * 72.0 / DPI;
            let (x, y) = (at(i % a.width), at(i / a.width));
            ink.is_none_or(|r| x < r.x0 - 1.0 || x > r.x1 + 1.0 || y < r.y0 - 1.0 || y > r.y1 + 1.0)
        })
        .count();
    assert_eq!(different, 0, "page {page} changed outside the ink");
}

fn flatten(bytes: &[u8], target: Rect, id: FieldId) -> Vec<u8> {
    let out = insert(bytes, None, &[mark(bytes, None, 0, target)], &[id])
        .unwrap()
        .bytes;
    qpdf_ok(&out, "");
    assert_landed(&draw(&out, None, 0), target, "flattened");
    assert_rest_unchanged(bytes, &out, 0, Some(target));
    assert_rest_unchanged(bytes, &out, 1, None);
    // Page content, not an annotation that a viewer could put below fields.
    assert!(!json(&out, "qpdf").contains("/Stamp"));
    out
}

#[test]
fn every_kind_of_field_keeps_its_look_and_the_others_stay() {
    let bytes = busy_form(&FormParts::default());
    let all = [
        "person.name",
        "person.city",
        "agree",
        "color",
        "plan",
        "sig",
    ];
    assert_eq!(left(&bytes), all);
    for (gone, label, target, places, state) in [
        ("person.name", "Full name", ON_NAME, 1, FieldState::Flattens),
        (
            "person.city",
            "person.city",
            ON_CITY,
            1,
            FieldState::Flattens,
        ),
        ("agree", "agree", ON_AGREE, 1, FieldState::Flattens),
        ("color", "color", ON_COLOR, 2, FieldState::Flattens),
        ("plan", "plan", ON_PLAN, 1, FieldState::Flattens),
        ("sig", "sig", ON_SIG, 1, FieldState::EmptySignature),
    ] {
        let field = only(&bytes, target);
        assert_eq!(
            (field.name.as_str(), field.page, field.places, field.state),
            (label, 0, places, state)
        );
        let out = flatten(&bytes, target, field.id);
        let want: Vec<_> = all.into_iter().filter(|n| *n != gone).collect();
        assert_eq!(left(&out), want);
        assert_eq!(
            json(&out, "qpdf").contains("u:Full name"),
            gone != "person.name"
        );
    }
}

#[test]
fn turned_pages() {
    let bytes = busy_form(&FormParts {
        rotate: 90,
        ..FormParts::default()
    });
    // Seen from the turned page, the name field is at x 600 to 640, y 100 to 400.
    let target = spot(597.0, 200.0);
    let field = only(&bytes, target);
    assert_eq!(field.name, "Full name");
    flatten(&bytes, target, field.id);
}

#[test]
fn two_fields_at_once_and_an_empty_group_goes_too() {
    let bytes = busy_form(&FormParts::default());
    let marks = [
        mark(&bytes, None, 0, ON_NAME),
        mark(&bytes, None, 0, ON_CITY),
    ];
    let ids: Vec<_> = covered(&bytes, &marks).iter().map(|f| f.id).collect();
    assert_eq!(ids.len(), 2);
    let out = insert(&bytes, None, &marks, &ids).unwrap().bytes;
    qpdf_ok(&out, "");
    assert_eq!(left(&out), ["agree", "color", "plan", "sig"]);
    assert!(!json(&out, "qpdf").contains("u:person"));

    // Only one of them approved: the other stays a field.
    let out = insert(&bytes, None, &marks, &ids[..1]).unwrap().bytes;
    assert!(left(&out).contains(&"person.city".to_owned()));
}

#[test]
fn ink_beside_a_field_touches_nothing() {
    let bytes = busy_form(&FormParts::default());
    assert!(covered(&bytes, &[mark(&bytes, None, 0, spot(450.0, 157.0))]).is_empty());
    // The gap in the "L" is over the field's corner, the ink itself is not.
    assert!(covered(&bytes, &[mark(&bytes, None, 0, spot(80.0, 172.0))]).is_empty());
    assert_eq!(only(&bytes, spot(85.0, 160.0)).name, "Full name");
}

#[test]
fn a_signed_field_is_never_flattened() {
    let signed = FormParts {
        sig_extra: "/V << /Type /Sig /Filter /Adobe.PPKLite /Contents <00> >>",
        ..FormParts::default()
    };
    let bytes = busy_form(&signed);
    let field = only(&bytes, ON_SIG);
    assert_eq!(field.state, FieldState::Signed);
    let marks = [mark(&bytes, None, 0, ON_SIG)];
    assert_eq!(
        insert(&bytes, None, &marks, &[field.id]).unwrap_err(),
        PdfError::Field
    );
    // It stays signed even when nothing else about the form is safe.
    let xfa = busy_form(&FormParts {
        acroform: "/XFA (x)",
        ..signed
    });
    assert_eq!(only(&xfa, ON_SIG).state, FieldState::Signed);
    let out = insert(&bytes, None, &marks, &[]).unwrap().bytes;
    assert!(left(&out).contains(&"sig".to_owned()));
}

#[test]
fn refuses_when_it_is_not_certain() {
    let d = FormParts::default();
    let action = "/AA << /F << /S /JavaScript /JS (AFDate_FormatEx\\(\"yyyy\"\\);) >> >>";
    let cases = [
        (
            "xfa",
            Blocked::Xfa,
            FormParts {
                acroform: "/XFA (x)",
                ..d
            },
        ),
        (
            "calculation",
            Blocked::Scripts,
            FormParts {
                acroform: "/CO [NAME]",
                ..d
            },
        ),
        (
            "script when opened",
            Blocked::Scripts,
            FormParts {
                catalog: "/OpenAction << /S /JavaScript /JS (this.getField\\(\"person.name\"\\)) >>",
                ..d
            },
        ),
        (
            "script when pressed",
            Blocked::Scripts,
            FormParts {
                sig_extra: "/AA << /D << /S /JavaScript /JS (x\\(\\)) >> >>",
                ..d
            },
        ),
        (
            "redrawn by viewers",
            Blocked::Display,
            FormParts {
                acroform: "/NeedAppearances true",
                ..d
            },
        ),
        (
            "shows something else",
            Blocked::Display,
            FormParts {
                name_shows: "(Bob) Tj",
                ..d
            },
        ),
        (
            "shows nothing",
            Blocked::Display,
            FormParts {
                name_shows: "",
                ..d
            },
        ),
        (
            "text without a value",
            Blocked::Display,
            FormParts {
                name_value: "()",
                ..d
            },
        ),
        (
            "rotates by itself",
            Blocked::Display,
            FormParts {
                rotate: 90,
                name_flags: 20,
                ..d
            },
        ),
        (
            "password",
            Blocked::Display,
            FormParts {
                name_extra: "/Ff 8192",
                ..d
            },
        ),
        (
            "layer",
            Blocked::Display,
            FormParts {
                name_extra: "/OC << /Type /OCG /Name (x) >>",
                ..d
            },
        ),
        (
            "listed twice",
            Blocked::Structure,
            FormParts {
                acroform: "/Fields [NAME NAME]",
                ..d
            },
        ),
        (
            "not in the form",
            Blocked::Structure,
            FormParts {
                acroform: "/Fields []",
                ..d
            },
        ),
        ("messy page", Blocked::Page, FormParts { content: "q", ..d }),
        (
            "cut-off page",
            Blocked::Page,
            FormParts {
                content: "(abc",
                ..d
            },
        ),
    ];
    for (what, why, parts) in cases {
        let bytes = busy_form(&parts);
        let target = if parts.rotate == 90 {
            spot(597.0, 200.0)
        } else {
            ON_NAME
        };
        let field = only(&bytes, target);
        assert_eq!(field.state, FieldState::Blocked(why), "{what}");
        let marks = [mark(&bytes, None, 0, target)];
        assert_eq!(
            insert(&bytes, None, &marks, &[field.id]).unwrap_err(),
            PdfError::Field,
            "{what}"
        );
        // Without flattening, saving still works and the ink is in the file.
        assert_landed(
            &draw(&insert(&bytes, None, &marks, &[]).unwrap().bytes, None, 0),
            target,
            what,
        );
    }
    // Harmless versions of the same things.
    for parts in [
        FormParts {
            name_extra: action,
            ..d
        },
        FormParts {
            acroform: "/CO [] /NeedAppearances false",
            ..d
        },
        FormParts {
            catalog: "/OpenAction [NAME /Fit]",
            ..d
        },
        FormParts {
            acroform: "/NeedAppearances true",
            name_value: "()",
            name_shows: "",
            ..d
        },
    ] {
        assert_eq!(
            only(&busy_form(&parts), ON_NAME).state,
            FieldState::Flattens
        );
    }
}

#[test]
fn only_covered_fields_can_be_flattened() {
    let bytes = busy_form(&FormParts::default());
    let city = only(&bytes, ON_CITY).id;
    let marks = [mark(&bytes, None, 0, ON_NAME)];
    assert_eq!(
        insert(&bytes, None, &marks, &[city]).unwrap_err(),
        PdfError::Field
    );
}

/// The accessibility tree may still point to the field.
#[test]
fn nothing_of_the_field_stays_behind() {
    let bytes = busy_form(&FormParts {
        catalog: "/StructTreeRoot << /Type /StructTreeRoot /K << /Type /StructElem /S /Form \
                  /K << /Type /OBJR /Obj NAME >> >> >>",
        ..FormParts::default()
    });
    assert!(json(&bytes, "qpdf").contains("u:Ada Lovelace"));
    let out = flatten(&bytes, ON_NAME, only(&bytes, ON_NAME).id);
    assert!(!json(&out, "qpdf").contains("u:Ada Lovelace"));
}
