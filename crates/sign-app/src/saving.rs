// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What to tell the user before saving, and the save itself.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use pdf_ink::{Blocked, CoveredField, FieldId, FieldState, Mark, PdfError, PdfInfo, SaveError};
use rustix::{
    fs::{CWD, RenameFlags, renameat_with},
    io::Errno,
};

#[derive(Debug, PartialEq, Eq)]
pub struct Warning {
    pub heading: &'static str,
    pub body: String,
    /// Also ask whether empty signature fields should be removed.
    pub signature_choice: bool,
}

/// `None` when there is nothing to warn about.
pub fn warning(info: &PdfInfo, may_edit: bool, fields: &[CoveredField]) -> Option<Warning> {
    let mut parts: Vec<String> = Vec::new();
    if info.digitally_signed {
        parts.push(
            "This file has a digital signature. The saved copy will no longer verify.".into(),
        );
    }
    if !may_edit {
        parts.push("The owner of this file does not allow changes to it.".into());
    }
    if info.xfa {
        parts.push("This form uses XFA. It may not display fully.".into());
    }
    if info.repaired {
        parts.push("This file has errors that were repaired. Check the saved copy.".into());
    }
    let is = |state: FieldState| fields.iter().any(move |f| f.state == state);
    parts.extend(about_fields(fields));
    if parts.is_empty() {
        return None;
    }
    parts.push("The original is not changed.".into());
    Some(Warning {
        heading: if info.digitally_signed {
            "Digital signature will break"
        } else if is(FieldState::EmptySignature) {
            "Remove the signature field?"
        } else if fields
            .iter()
            .any(|f| matches!(f.state, FieldState::Signed | FieldState::Blocked(_)))
        {
            "Your ink may be hidden"
        } else if is(FieldState::Flattens) {
            "Make part of the form fixed?"
        } else {
            "Save a copy?"
        },
        body: parts.join("\n\n"),
        signature_choice: is(FieldState::EmptySignature),
    })
}

fn list<'a>(fields: impl Iterator<Item = &'a CoveredField>) -> String {
    let lines: Vec<String> = fields
        .map(|f| {
            let name = if f.name.is_empty() {
                "A field without a name".to_owned()
            } else {
                format!("\"{}\"", f.name)
            };
            let places = if f.places > 1 {
                format!(", shown in {} places", f.places)
            } else {
                String::new()
            };
            format!("{name} (page {}{places})", f.page + 1)
        })
        .collect();
    lines.join("\n")
}

/// One paragraph for each thing that can happen to the fields under the ink.
fn about_fields(fields: &[CoveredField]) -> Vec<String> {
    let with = |state: FieldState| {
        let found: Vec<_> = fields.iter().filter(|f| f.state == state).collect();
        (!found.is_empty()).then(|| list(found.into_iter()))
    };
    let mut parts = Vec::new();
    if let Some(names) = with(FieldState::Flattens) {
        parts.push(format!(
            "Your ink covers these form fields. In the saved copy they will stop being \
             fillable. What they show now stays on the page:\n{names}"
        ));
    }
    if let Some(names) = with(FieldState::EmptySignature) {
        parts.push(format!(
            "Your ink covers an empty digital signature field. The recipient may need it to \
             sign with a certificate:\n{names}"
        ));
    }
    if let Some(names) = with(FieldState::Signed) {
        parts.push(format!(
            "Your ink covers a field that holds a digital signature. The field stays as it is, \
             and some viewers may hide your ink there:\n{names}"
        ));
    }
    for (why, reason) in [
        (Blocked::Xfa, "the form contains XFA data"),
        (Blocked::Scripts, "scripts in the form may use it"),
        (Blocked::Display, "it is not certain what it shows"),
        (Blocked::Structure, "the form is built in an unusual way"),
        (Blocked::Page, "the page is built in an unusual way"),
    ] {
        if let Some(names) = with(FieldState::Blocked(why)) {
            parts.push(format!(
                "A field under your ink cannot be changed safely, because {reason}. It stays \
                 fillable, and Firefox and Chrome may hide your ink there:\n{names}"
            ));
        }
    }
    parts
}

/// The fields to flatten once the user has agreed.
pub fn to_flatten(fields: &[CoveredField], remove_signature_fields: bool) -> Vec<FieldId> {
    fields
        .iter()
        .filter(|f| match f.state {
            FieldState::Flattens => true,
            FieldState::EmptySignature => remove_signature_fields,
            FieldState::Signed | FieldState::Blocked(_) => false,
        })
        .map(|f| f.id)
        .collect()
}

/// A copy that was written.
#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub is_damaged: bool,
}

impl Saved {
    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

/// What to say after saving, if the original turned out to be damaged and the
/// user was not told before.
pub fn damage(saved: &Saved, was_told: bool) -> Option<String> {
    (saved.is_damaged && !was_told).then(|| {
        format!(
            "Saved as {}. The original file is damaged, which showed only while saving. \
             Something may be missing in the copy. Compare the two before you use it.\n\n\
             The original is not changed.",
            saved.name()
        )
    })
}

#[derive(Debug)]
pub enum Failure {
    Pdf(PdfError),
    Save(SaveError),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Pdf(e) => e.to_string(),
            Self::Save(e) => e.to_string(),
        }
    }

    /// Another folder could solve it.
    pub fn is_folder_problem(&self) -> bool {
        use std::io::ErrorKind::{PermissionDenied, ReadOnlyFilesystem};
        matches!(self, Self::Save(SaveError::Io(e))
            if matches!(e.kind(), PermissionDenied | ReadOnlyFilesystem))
    }
}

/// Everything a save needs. Can be moved to another thread.
pub struct Job {
    pub original: PathBuf,
    pub bytes: Vec<u8>,
    pub password: Option<String>,
    pub marks: Vec<Mark>,
    /// Without one the copy is called a redline.
    pub has_signature: bool,
}

impl Job {
    /// The form fields under the ink.
    pub fn fields(&self) -> Result<Vec<CoveredField>, Failure> {
        pdf_ink::covered_fields(&self.bytes, self.password.as_deref(), &self.marks)
            .map_err(Failure::Pdf)
    }

    /// Writes the copy next to the original, or into `folder`.
    pub fn run(&self, flatten: &[FieldId], folder: Option<&Path>) -> Result<Saved, Failure> {
        let new = pdf_ink::insert(&self.bytes, self.password.as_deref(), &self.marks, flatten)
            .map_err(Failure::Pdf)?;
        let path = match folder {
            Some(f) => pdf_ink::save_copy_in(f, &self.original, &self.bytes, &new.bytes),
            None => pdf_ink::save_copy(&self.original, &self.bytes, &new.bytes),
        }
        .map_err(Failure::Save)?;
        let path = if self.has_signature {
            path
        } else {
            call_redline(path, &self.original)
        };
        Ok(Saved {
            path,
            is_damaged: new.is_damaged,
        })
    }
}

/// Gives a copy without a signature the name `<name>-redline.pdf`, or one with a
/// number if that is taken. Never replaces a file. Where the folder can't do that,
/// as on some network folders, the copy keeps the name it has.
fn call_redline(saved: PathBuf, original: &Path) -> PathBuf {
    let is_pdf = original
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let stem = if is_pdf {
        original.file_stem()
    } else {
        original.file_name()
    };
    for n in 1..=10_000 {
        let mut name = OsString::from(stem.unwrap_or_default());
        name.push("-redline");
        if n > 1 {
            name.push(format!("-{n}"));
        }
        name.push(".pdf");
        let new = saved.with_file_name(name);
        match renameat_with(CWD, &saved, CWD, &new, RenameFlags::NOREPLACE) {
            Ok(()) => {
                // The copy is written already. Only its new name could be lost.
                if let Some(Ok(folder)) = new.parent().map(std::fs::File::open) {
                    let _ = folder.sync_all();
                }
                return new;
            }
            Err(Errno::EXIST) => {}
            Err(_) => break,
        }
    }
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_signature_makes_a_signed_copy() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("plan.PDF");
        let bytes = test_pdfs::simple();
        std::fs::write(&original, &bytes).unwrap();
        // Somebody else's file, and a link that leads nowhere.
        std::fs::write(dir.path().join("plan-redline.pdf"), "mine").unwrap();
        std::os::unix::fs::symlink("/nowhere", dir.path().join("plan-redline-2.pdf")).unwrap();
        let job = |has_signature| Job {
            original: original.clone(),
            bytes: bytes.clone(),
            password: None,
            marks: vec![Mark {
                page: 0,
                shapes: vec![
                    [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0)]
                        .map(|(x, y)| ink_core::Point::new(x, y))
                        .to_vec(),
                ],
                to_page: pdf_ink::inspect(&bytes, None).unwrap().pages[0]
                    .unwrap()
                    .view_to_page(),
                color: pdf_ink::INK,
                darkens: false,
            }],
            has_signature,
        };
        let name = |has| job(has).run(&[], None).unwrap().name();
        assert_eq!(name(false), "plan-redline-3.pdf");
        assert_eq!(name(false), "plan-redline-4.pdf");
        assert_eq!(name(true), "plan-signed.pdf");
        let read = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
        assert_eq!(read("plan-redline.pdf"), b"mine");
        assert_eq!(read("plan.PDF"), bytes);
        // And nothing is left over.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
    }

    fn info() -> PdfInfo {
        PdfInfo {
            pages: Vec::new(),
            digitally_signed: false,
            encrypted: false,
            xfa: false,
            repaired: false,
        }
    }

    #[test]
    fn damage_found_while_saving_is_told_once() {
        let saved = |is_damaged| Saved {
            path: "/tmp/Order-signed.pdf".into(),
            is_damaged,
        };
        let text = damage(&saved(true), false).unwrap();
        assert!(text.contains("Order-signed.pdf") && text.contains("damaged"));
        assert_eq!(damage(&saved(false), false), None);
        // The warning before saving has already said so.
        assert_eq!(damage(&saved(true), true), None);
    }

    #[test]
    fn plain_files_have_no_warning() {
        assert_eq!(warning(&info(), true, &[]), None);
    }

    #[test]
    fn a_digital_signature_is_named_first() {
        let w = warning(
            &PdfInfo {
                digitally_signed: true,
                repaired: true,
                ..info()
            },
            false,
            &[],
        )
        .unwrap();
        assert!(w.body.starts_with("This file has a digital signature."));
        assert!(w.body.contains("owner") && w.body.contains("repaired"));
        assert!(w.body.ends_with("The original is not changed."));
    }

    #[test]
    fn each_problem_warns_by_itself() {
        assert!(warning(&info(), false, &[]).is_some());
        assert!(
            warning(
                &PdfInfo {
                    xfa: true,
                    ..info()
                },
                true,
                &[]
            )
            .is_some()
        );
        assert!(
            warning(
                &PdfInfo {
                    repaired: true,
                    ..info()
                },
                true,
                &[]
            )
            .is_some()
        );
    }

    /// The covered fields of a real form, with their states replaced.
    fn fields(states: &[FieldState]) -> Vec<CoveredField> {
        let bytes = test_pdfs::busy_form(&test_pdfs::FormParts::default());
        let page = pdf_ink::inspect(&bytes, None).unwrap().pages[0].unwrap();
        let p = ink_core::Point::new;
        let everything = Mark {
            page: 0,
            shapes: vec![vec![
                p(0.0, 0.0),
                p(612.0, 0.0),
                p(612.0, 792.0),
                p(0.0, 792.0),
            ]],
            to_page: page.view_to_page(),
            color: pdf_ink::INK,
            darkens: false,
        };
        let found = pdf_ink::covered_fields(&bytes, None, &[everything]).unwrap();
        found
            .into_iter()
            .zip(states)
            .map(|(f, state)| CoveredField { state: *state, ..f })
            .collect()
    }

    #[test]
    fn names_the_field_that_stops_being_fillable() {
        let f = fields(&[FieldState::Flattens]);
        let w = warning(&info(), true, &f).unwrap();
        assert!(w.body.contains("\"Full name\" (page 1)"), "{}", w.body);
        assert!(w.body.contains("stop being fillable") && !w.signature_choice);
        assert_eq!(to_flatten(&f, false), [f[0].id]);
    }

    #[test]
    fn an_empty_signature_field_is_the_users_choice() {
        let f = fields(&[FieldState::Flattens, FieldState::EmptySignature]);
        let w = warning(&info(), true, &f).unwrap();
        assert!(w.signature_choice && w.body.contains("certificate"));
        assert_eq!(to_flatten(&f, false), [f[0].id]);
        assert_eq!(to_flatten(&f, true), [f[0].id, f[1].id]);
    }

    #[test]
    fn signed_and_unsafe_fields_are_named_and_left_alone() {
        for (state, reason) in [
            (FieldState::Signed, "holds a digital signature"),
            (FieldState::Blocked(Blocked::Xfa), "XFA"),
            (FieldState::Blocked(Blocked::Scripts), "scripts"),
            (FieldState::Blocked(Blocked::Display), "not certain"),
            (FieldState::Blocked(Blocked::Structure), "form is built"),
            (FieldState::Blocked(Blocked::Page), "page is built"),
        ] {
            let f = fields(&[state]);
            let w = warning(&info(), true, &f).unwrap();
            assert!(w.body.contains(reason) && w.body.contains("Full name"));
            assert_eq!(w.heading, "Your ink may be hidden");
            assert!(to_flatten(&f, true).is_empty());
        }
    }

    #[test]
    fn only_folder_problems_offer_another_folder() {
        let io = |k: std::io::ErrorKind| Failure::Save(SaveError::Io(k.into()));
        assert!(io(std::io::ErrorKind::PermissionDenied).is_folder_problem());
        assert!(!io(std::io::ErrorKind::StorageFull).is_folder_problem());
        assert!(!Failure::Save(SaveError::OriginalChanged).is_folder_problem());
    }
}
