// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Loading a PDF. The file is read once, so what is shown and what is later
//! saved come from the same bytes. Nothing here logs names or contents.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gtk::glib;

/// How far into a file the PDF header may start.
const HEADER_WINDOW: usize = 1024;

/// US letter, used for a page that reports no usable size.
const FALLBACK_SIZE: (f64, f64) = (612.0, 792.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentError {
    NeedsPassword,
    WrongPassword,
    NotAPdf,
    Unreadable,
}

impl DocumentError {
    pub fn message(self) -> &'static str {
        match self {
            Self::NeedsPassword => "This file needs a password",
            Self::WrongPassword => "Wrong password",
            Self::NotAPdf => "This file is not a PDF",
            Self::Unreadable => "This file cannot be read. It may be damaged.",
        }
    }
}

/// The file as it was on disk when it was read.
#[derive(Clone)]
pub struct SourceFile {
    path: PathBuf,
    bytes: glib::Bytes,
    modified: SystemTime,
}

impl SourceFile {
    pub fn read(path: &Path) -> Result<Self, DocumentError> {
        let unreadable = |_| DocumentError::Unreadable;
        // Checked before opening, because opening a pipe would block.
        if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
            return Err(DocumentError::Unreadable);
        }
        let mut file = File::open(path).map_err(unreadable)?;
        let modified = file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(unreadable)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data).map_err(unreadable)?;
        Ok(Self {
            path: path.to_path_buf(),
            bytes: glib::Bytes::from_owned(data),
            modified,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn modified(&self) -> SystemTime {
        self.modified
    }

    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn has_pdf_header(&self) -> bool {
        let start = &self.bytes[..self.bytes.len().min(HEADER_WINDOW)];
        start.windows(5).any(|w| w == b"%PDF-")
    }
}

/// An opened PDF.
pub struct Document {
    source: SourceFile,
    pdf: poppler::Document,
    password: Option<String>,
    page_sizes: Vec<(f64, f64)>,
}

impl Document {
    pub fn open(source: SourceFile, password: Option<&str>) -> Result<Self, DocumentError> {
        if !source.has_pdf_header() {
            return Err(DocumentError::NotAPdf);
        }
        let pdf = poppler::Document::from_bytes(&source.bytes, password)
            .map_err(|error| classify(&error, password.is_some()))?;
        let page_sizes: Vec<_> = (0..pdf.n_pages())
            .map(|i| usable_size(pdf.page(i).map(|page| page.size())))
            .collect();
        if page_sizes.is_empty() {
            return Err(DocumentError::Unreadable);
        }
        Ok(Self {
            source,
            pdf,
            password: password.map(str::to_owned),
            page_sizes,
        })
    }

    pub fn source(&self) -> &SourceFile {
        &self.source
    }

    pub fn pdf(&self) -> &poppler::Document {
        &self.pdf
    }

    /// Whether the owner allows changes. Always true without protection.
    pub fn may_edit(&self) -> bool {
        self.pdf
            .permissions()
            .contains(poppler::Permissions::OK_TO_MODIFY)
    }

    /// Kept in memory only, so the saved copy can have the same protection.
    pub fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    /// Displayed size of each page in points, after crop and rotation.
    pub fn page_sizes(&self) -> &[(f64, f64)] {
        &self.page_sizes
    }
}

fn classify(error: &glib::Error, had_password: bool) -> DocumentError {
    match (error.kind::<poppler::Error>(), had_password) {
        (Some(poppler::Error::Encrypted), false) => DocumentError::NeedsPassword,
        (Some(poppler::Error::Encrypted), true) => DocumentError::WrongPassword,
        _ => DocumentError::Unreadable,
    }
}

fn usable_size(size: Option<(f64, f64)>) -> (f64, f64) {
    match size {
        Some((w, h)) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => (w, h),
        _ => FALLBACK_SIZE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(data: &[u8]) -> SourceFile {
        SourceFile {
            path: PathBuf::new(),
            bytes: glib::Bytes::from(data),
            modified: SystemTime::UNIX_EPOCH,
        }
    }

    fn open_error(data: &[u8]) -> Option<DocumentError> {
        Document::open(source(data), None).err()
    }

    #[test]
    fn garbage_and_empty_files_are_not_pdfs() {
        assert_eq!(open_error(b"hello"), Some(DocumentError::NotAPdf));
        assert_eq!(open_error(b""), Some(DocumentError::NotAPdf));
    }

    #[test]
    fn a_broken_pdf_is_unreadable() {
        assert_eq!(
            open_error(b"%PDF-1.7\nnothing"),
            Some(DocumentError::Unreadable)
        );
    }

    #[test]
    fn encryption_errors_depend_on_whether_a_password_was_given() {
        let error = glib::Error::new(poppler::Error::Encrypted, "");
        assert_eq!(classify(&error, false), DocumentError::NeedsPassword);
        assert_eq!(classify(&error, true), DocumentError::WrongPassword);
    }

    #[test]
    fn missing_files_and_folders_are_unreadable() {
        for path in ["/nonexistent/inkdock.pdf", "/"] {
            let error = SourceFile::read(Path::new(path)).err();
            assert_eq!(error, Some(DocumentError::Unreadable));
        }
    }

    #[test]
    fn reading_keeps_path_size_and_bytes() {
        let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
        let read = SourceFile::read(path).unwrap();
        assert_eq!(read.path(), path);
        assert_eq!(read.size(), read.bytes().len() as u64);
        assert!(read.size() > 0);
    }

    #[test]
    fn unusable_page_sizes_are_replaced() {
        assert_eq!(usable_size(None), FALLBACK_SIZE);
        assert_eq!(usable_size(Some((0.0, 100.0))), FALLBACK_SIZE);
        assert_eq!(usable_size(Some((f64::NAN, 100.0))), FALLBACK_SIZE);
        assert_eq!(usable_size(Some((200.0, 100.0))), (200.0, 100.0));
    }
}
