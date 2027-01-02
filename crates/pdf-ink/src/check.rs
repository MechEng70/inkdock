// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks on a page that was just written that the ink is there, and where it
//! should be. Used for signatures and for redlines.

use std::collections::VecDeque;

use ink_core::Rect;
use qpdf::{
    QPdfArray, QPdfDictionary, QPdfObject, QPdfObjectLike, QPdfObjectType, QPdfStream,
    StreamDecodeLevel,
};

use crate::{
    balance::{is_balanced, is_closed, next_token},
    fields::name,
    insert::HIGHLIGHTER_MULTIPLIES,
    open::{array, dict, inherited, number},
};

/// Larger numbers are nonsense, and some programs cannot read them.
pub(crate) const LIMIT: f64 = 1e7;
/// All that a drawing of ours has. Anything else could move or hide it.
const LOOK_KEYS: [&str; 7] = [
    "/Type",
    "/Subtype",
    "/BBox",
    "/Resources",
    "/Length",
    "/Filter",
    "/DecodeParms",
];
/// How many words show one drawing: `q 1 0 0 1 0 0 cm /Name Do Q`.
const WORDS: usize = 11;

/// The name of the one setting that a drawing of ours can have.
pub(crate) const DARKENS: &str = "/G";

/// The commands of something drawn, and the box around it.
#[derive(PartialEq)]
pub(crate) struct Look {
    pub(crate) commands: Vec<u8>,
    pub(crate) area: Rect,
    /// How strong it is, if it darkens what is below.
    pub(crate) strength: Option<f64>,
}

impl Look {
    pub(crate) fn of(form: QPdfObject) -> Option<Self> {
        if form.get_type() != QPdfObjectType::Stream {
            return None;
        }
        let form = QPdfStream::from(form);
        let info = form.get_dictionary();
        let [x0, y0, x1, y1] = numbers(info.get("/BBox")?)?[..] else {
            return None;
        };
        let is_plain = info.keys().iter().all(|k| LOOK_KEYS.contains(&k.as_str()));
        is_plain.then_some(())?;
        let data = form.get_data(StreamDecodeLevel::Generalized).ok()?;
        Some(Self {
            commands: data.as_ref().to_vec(),
            area: Rect { x0, y0, x1, y1 },
            strength: strength(info.get("/Resources"))?,
        })
    }
}

/// The strength of a drawing that darkens, and `Some(None)` for one that only
/// covers. `None` for anything that we do not write. A highlighter that is not
/// see-through would hide the text below it.
#[allow(clippy::option_option)]
fn strength(resources: Option<QPdfObject>) -> Option<Option<f64>> {
    let settings = resources.and_then(dict).and_then(|r| r.get("/ExtGState"));
    let Some(settings) = settings else {
        return Some(None);
    };
    let settings = dict(settings)?;
    if settings.keys().iter().any(|k| k != DARKENS) {
        return None;
    }
    let Some(darkens) = settings.get(DARKENS) else {
        return Some(None);
    };
    let darkens = dict(darkens)?;
    let is_ours = darkens
        .keys()
        .iter()
        .all(|k| matches!(k.as_str(), "/Type" | "/BM" | "/ca"));
    let blend = darkens.get("/BM").map(|_| name(&darkens, "/BM"));
    let wanted = HIGHLIGHTER_MULTIPLIES.then_some(Some("/Multiply".to_owned()));
    (is_ours && blend == wanted).then_some(())?;
    Some(Some(number(darkens.get("/ca")?)?))
}

/// True if the page content ends with exactly these drawings, and nothing
/// before them swallows, moves or cuts them.
///
/// Reads the whole content of the page, because what comes before decides
/// whether the last commands are commands at all.
pub(crate) fn ends_with(page: &QPdfDictionary, looks: &[Look]) -> bool {
    if looks.is_empty() {
        return true;
    }
    let Ok(data) = page.get_page_content_data() else {
        return false;
    };
    let content = data.as_ref();
    let forms = inherited(page, "/Resources")
        .and_then(dict)
        .and_then(|r| r.get("/XObject"))
        .and_then(dict);
    let (Some(forms), Some(names)) = (forms, last_names(content, looks.len())) else {
        return false;
    };
    is_balanced(content)
        && is_closed(content)
        && names
            .iter()
            .zip(looks)
            .all(|(n, look)| forms.get(n).and_then(Look::of).as_ref() == Some(look))
}

/// The names of the last `count` drawings, if nothing else follows the first of
/// them and each is drawn in the unchanged space of the page.
fn last_names(content: &[u8], count: usize) -> Option<Vec<String>> {
    // Between two drawings is the `Q` that `add_to_content` puts there.
    let wanted = count * (WORDS + 1) - 1;
    // For each `q` that is open: has anything been done since the page began
    // that a later drawing would still feel?
    let mut changed = vec![false];
    let mut last: VecDeque<(&[u8], bool)> = VecDeque::new();
    let mut rest = content;
    while let Some((word, after)) = next_token(rest) {
        rest = after;
        if word[0] == b'%' {
            continue;
        }
        let now = *changed.last()?;
        if last.len() == wanted {
            last.pop_front();
        }
        last.push_back((word, now));
        match word {
            b"q" => changed.push(now),
            b"Q" => {
                changed.pop();
            }
            _ => *changed.last_mut()? = true,
        }
    }
    if last.len() != wanted {
        return None;
    }
    let words: Vec<(&[u8], bool)> = last.into();
    words
        .chunks(WORDS + 1)
        .map(|part| {
            if part.get(WORDS).is_some_and(|(word, _)| *word != b"Q") || part[0].1 {
                return None;
            }
            let text: Vec<&str> = part[..WORDS]
                .iter()
                .map(|(word, _)| std::str::from_utf8(word).ok())
                .collect::<Option<_>>()?;
            let ["q", matrix @ .., "cm", name, "Do", "Q"] = &text[..] else {
                return None;
            };
            let matrix: Option<Vec<f64>> = matrix.iter().map(|w| plain_number(w)).collect();
            (matrix? == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]).then(|| (*name).to_owned())
        })
        .collect()
}

/// The look of a stamp, if it is shown just where it was drawn.
pub(crate) fn stamp_at(page: &QPdfDictionary, at: usize) -> Option<Look> {
    let note = notes(page)?.get(at).and_then(dict)?;
    let look = Look::of(note.get("/AP").and_then(dict)?.get("/N")?)?;
    (name(&note, "/Subtype")? == "/Stamp" && numbers(note.get("/Rect")?)? == numbers_of(&look.area))
        .then_some(look)
}

pub(crate) fn numbers_of(r: &Rect) -> [f64; 4] {
    [r.x0, r.y0, r.x1, r.y1]
}

pub(crate) fn notes(page: &QPdfDictionary) -> Option<QPdfArray> {
    page.get("/Annots").and_then(array)
}

/// Reads a number as PDF writes it. Rust would also take "nan" and "1e5".
pub(crate) fn plain_number(word: &str) -> Option<f64> {
    word.bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'.' | b'-'))
        .then(|| word.parse().ok())?
        .filter(|v: &f64| v.abs() <= LIMIT)
}

/// `None` if it is not a list, or if anything else than a number is in it.
pub(crate) fn numbers(o: QPdfObject) -> Option<Vec<f64>> {
    array(o)?
        .iter()
        .map(|v| number(v).filter(|v| v.abs() <= LIMIT))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        insert::{add_to_content, ink_form},
        open::open,
    };

    const PLAIN: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    /// Adds drawings to the page without asking whether it is well made, as
    /// beta 1 did, and then looks for them.
    fn found(bytes: &[u8], matrix: [f64; 6], drawn: &[&str], wanted: &[&str]) -> bool {
        let doc = open(bytes, None).unwrap();
        let page = doc.get_pages().unwrap().remove(0);
        let area = doc.parse_object("[10 10 60 60]").unwrap();
        for commands in drawn {
            let form = ink_form(&doc, &area, commands.as_bytes(), None);
            assert!(add_to_content(&doc, &page, &[(matrix, form)]));
        }
        let looks: Vec<Look> = wanted
            .iter()
            .map(|w| Look {
                commands: w.as_bytes().to_vec(),
                area: Rect {
                    x0: 10.0,
                    y0: 10.0,
                    x1: 60.0,
                    y1: 60.0,
                },
                strength: None,
            })
            .collect();
        ends_with(&page, &looks)
    }

    const A: &str = "10 10 50 50 re f\n";
    const B: &str = "20 20 30 30 re f\n";

    #[test]
    fn finds_ink_that_is_there() {
        for bytes in [
            test_pdfs::simple(),
            test_pdfs::content_array(),
            test_pdfs::no_resources(),
            test_pdfs::shared_resources(),
        ] {
            assert!(found(&bytes, PLAIN, &[A], &[A]));
            assert!(found(&bytes, PLAIN, &[A, B, A], &[A, B, A]));
        }
    }

    #[test]
    fn notices_ink_that_the_page_swallows() {
        for tail in [
            "(abc",
            "(a\\)",
            "[ (a) 3",
            "/P << /A 1",
            "<41",
            "{ 1",
            "q",
            "BT",
        ] {
            let bytes = test_pdfs::cut_content(tail);
            assert!(!found(&bytes, PLAIN, &[A], &[A]), "{tail}");
            assert!(!found(&bytes, PLAIN, &[A, B], &[A, B]), "{tail}");
        }
    }

    #[test]
    fn notices_ink_that_is_missing_moved_or_different() {
        let bytes = test_pdfs::simple();
        assert!(!found(&bytes, PLAIN, &[], &[A]));
        assert!(!found(&bytes, PLAIN, &[B], &[A]));
        assert!(!found(&bytes, PLAIN, &[A], &[A, B]));
        assert!(!found(&bytes, PLAIN, &[A, B], &[B, A]));
        assert!(!found(&bytes, [1.0, 0.0, 0.0, 1.0, 5.0, 0.0], &[A], &[A]));
        // A page that closes more than it opens moves what comes later.
        let bytes = test_pdfs::cut_content("Q 2 0 0 2 0 0 cm q");
        assert!(!found(&bytes, PLAIN, &[A], &[A]));
    }

    #[test]
    fn notices_a_highlighter_that_is_not_see_through() {
        let doc = open(&test_pdfs::simple(), None).unwrap();
        let area = doc.parse_object("[10 10 60 60]").unwrap();
        let strength = |resources: &str| {
            let form = ink_form(&doc, &area, A.as_bytes(), Some(0.5));
            if !resources.is_empty() {
                QPdfStream::from(form.clone())
                    .get_dictionary()
                    .set("/Resources", doc.parse_object(resources).unwrap());
            }
            Look::of(form).map(|l| l.strength)
        };
        assert_eq!(strength(""), Some(Some(0.5)));
        assert_eq!(strength("<< >>"), Some(None));
        assert_eq!(strength("<< /ExtGState << >> >>"), Some(None));
        let with = |g: &str| strength(&format!("<< /ExtGState << /G << {g} >> >> >>"));
        assert_eq!(with("/ca 0.4"), Some(Some(0.4)));
        for lost in [
            "",
            "/BM /Normal",
            "/BM /Multiply /ca 0.5",
            "/ca /Half",
            "/ca 0.5 /SMask << >>",
        ] {
            assert_eq!(with(lost), None, "{lost}");
        }
        let other = "<< /ExtGState << /H << /ca 0.5 >> >> >>";
        assert_eq!(strength(other), None);
    }

    #[test]
    fn the_space_of_the_page_must_be_unchanged() {
        let draw = "q 1 0 0 1 0 0 cm /A Do Q";
        let names = |s: String| last_names(s.as_bytes(), 1);
        assert_eq!(names(format!("q 2 0 0 2 0 0 cm Q {draw}")).unwrap(), ["/A"]);
        assert_eq!(names(format!("q q 1 w Q {draw} Q")), None);
        assert_eq!(names(format!("q q 1 w Q {draw} % end")).unwrap(), ["/A"]);
        assert_eq!(names(format!("2 0 0 2 0 0 cm {draw}")), None);
        assert_eq!(names(format!("q 1 w {draw}")), None);
    }
}
