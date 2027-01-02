// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK switches the whole program to the region of the desktop. Where a comma
//! is the decimal sign, the C library then reads "595.28" as 595. A file of its
//! own, because this changes the whole test program.

#![allow(clippy::unwrap_used, unsafe_code)]

use std::ffi::{CStr, c_char, c_int};

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
}
const LC_ALL: c_int = 6;

fn use_a_decimal_comma() -> bool {
    let names: [&CStr; 4] = [
        c"de_DE.UTF-8",
        c"de_AT.UTF-8",
        c"fr_FR.UTF-8",
        c"es_ES.UTF-8",
    ];
    // SAFETY: The names end with a zero, and no other thread runs yet.
    names
        .iter()
        .any(|n| !unsafe { setlocale(LC_ALL, n.as_ptr()) }.is_null())
}

#[test]
fn sizes_and_ink_do_not_depend_on_the_region() {
    let bytes = test_pdfs::mixed_sizes();
    if !use_a_decimal_comma() {
        eprintln!("not tested: no region with a decimal comma is installed");
        return;
    }
    let info = pdf_ink::inspect(&bytes, None).unwrap();
    assert_eq!(info.pages[0].unwrap().view_size(), (595.28, 841.89));
    assert_eq!(info.pages[2].unwrap().view_size(), (1190.55, 841.89));

    // The strength of the highlighter is a number with a decimal point too.
    let p = ink_core::Point::new;
    let mark = pdf_ink::Mark {
        page: 0,
        shapes: vec![vec![p(20.5, 20.5), p(99.5, 20.5), p(99.5, 40.5)]],
        to_page: info.pages[0].unwrap().view_to_page(),
        color: pdf_ink::HIGHLIGHTER,
        darkens: true,
    };
    let out = pdf_ink::insert(&bytes, None, &[mark], &[]).unwrap().bytes;
    let found = |text: &str| out.windows(text.len()).any(|w| w == text.as_bytes());
    assert!(found("/ca 0.4") && !found("0,4"));
}
