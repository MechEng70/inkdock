// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks whether page content cleans up after itself.
//!
//! Content that leaves a graphics state open would move or hide anything drawn
//! after it. When this check says no, ink is attached as an annotation instead,
//! which page content cannot affect. So a wrong "no" does not hurt the ink, but
//! then no field on the page can be flattened.

/// True when every save, text block and marked section is closed.
pub(crate) fn is_balanced(content: &[u8]) -> bool {
    let mut depth = Depth::default();
    let mut rest = content;
    while let Some((token, after)) = next_token(rest) {
        rest = after;
        let ok = match token {
            b"q" => depth.open(0),
            b"Q" => depth.close(0),
            b"BT" => depth.open(1),
            b"ET" => depth.close(1),
            b"BMC" | b"BDC" => depth.open(2),
            b"EMC" => depth.close(2),
            // Binary data follows. Finding its end reliably needs a full decoder.
            b"BI" => false,
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    depth.0 == [0; 3]
}

/// Every command that page content can have.
const COMMANDS: &[&[u8]] = &[
    b"b", b"B", b"b*", b"B*", b"BDC", b"BI", b"BMC", b"BT", b"BX", b"c", b"cm", b"CS", b"cs", b"d",
    b"d0", b"d1", b"Do", b"DP", b"EI", b"EMC", b"ET", b"EX", b"f", b"F", b"f*", b"G", b"g", b"gs",
    b"h", b"i", b"ID", b"j", b"J", b"K", b"k", b"l", b"m", b"M", b"MP", b"n", b"q", b"Q", b"re",
    b"RG", b"rg", b"ri", b"s", b"S", b"SC", b"sc", b"SCN", b"scn", b"sh", b"T*", b"Tc", b"Td",
    b"TD", b"Tf", b"Tj", b"TJ", b"TL", b"Tm", b"Tr", b"Ts", b"Tw", b"Tz", b"v", b"w", b"W", b"W*",
    b"y", b"'", b"\"",
];

/// True when the content does not stop in the middle of something, and has no
/// fault at which some programs stop reading. An open text, list or dictionary
/// would swallow whatever is added after it. What programs do after a shape
/// that is never drawn is not certain.
pub(crate) fn is_closed(content: &[u8]) -> bool {
    let mut open: Vec<u8> = Vec::new();
    let mut last: Option<&[u8]> = None;
    let mut has_shape = false;
    // Between BX and EX, unknown commands are allowed.
    let mut knows_all = true;
    let mut rest = content;
    while let Some((token, after)) = next_token(rest) {
        rest = after;
        if token[0] == b'%' {
            // Ends with the line, and a new line comes before what is added.
            continue;
        }
        last = Some(token);
        match token {
            b"<<" => open.push(b'>'),
            b"[" => open.push(b']'),
            b"{" => open.push(b'}'),
            b"]" | b"}" | b">>" => {
                if open.pop() != Some(token[0]) {
                    return false;
                }
            }
            b")" | b">" => return false,
            [b'(', ..] if !has_end(token) => return false,
            [b'<', ..] if !token.ends_with(b">") => return false,
            b"m" | b"re" => has_shape = true,
            b"b" | b"b*" | b"B" | b"B*" | b"f" | b"F" | b"f*" | b"s" | b"S" | b"n" => {
                has_shape = false;
            }
            b"BX" => knows_all = false,
            b"EX" => knows_all = true,
            b"true" | b"false" | b"null" => {}
            // Some programs take "QQ" for two commands, others for none.
            [b'A'..=b'Z' | b'a'..=b'z' | b'\'' | b'"', ..]
                if knows_all && !COMMANDS.contains(&token) =>
            {
                return false;
            }
            [b'0'..=b'9' | b'.' | b'+' | b'-', ..] if !is_number(token) => return false,
            _ => {}
        }
    }
    open.is_empty() && !has_shape && last.is_none_or(|l| COMMANDS.contains(&l))
}

/// Takes odd signs too, such as "--5", because programs do.
fn is_number(word: &[u8]) -> bool {
    word.iter()
        .all(|b| matches!(b, b'0'..=b'9' | b'.' | b'+' | b'-'))
        && word.iter().filter(|b| **b == b'.').count() < 2
}

/// True if the round bracket that opens the text is closed again.
fn has_end(text: &[u8]) -> bool {
    let (mut depth, mut bytes) = (0_usize, text.iter());
    while let Some(b) = bytes.next() {
        match b {
            b'\\' => {
                bytes.next();
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct Depth([u32; 3]);

impl Depth {
    fn open(&mut self, kind: usize) -> bool {
        self.0[kind] = self.0[kind].saturating_add(1);
        true
    }
    fn close(&mut self, kind: usize) -> bool {
        match self.0[kind].checked_sub(1) {
            Some(n) => {
                self.0[kind] = n;
                true
            }
            None => false,
        }
    }
}

fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delimiter(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

/// Returns the next token and what follows it. Strings and comments are one
/// token each, with their brackets or percent sign.
pub(crate) fn next_token(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let start = input.iter().position(|&b| !is_space(b))?;
    let input = &input[start..];
    let end = match input[0] {
        b'(' => string_len(input),
        b'%' => input
            .iter()
            .position(|b| matches!(b, b'\r' | b'\n'))
            .unwrap_or(input.len()),
        b'<' if input.get(1) == Some(&b'<') => 2,
        b'>' if input.get(1) == Some(&b'>') => 2,
        b'<' => input
            .iter()
            .position(|&b| b == b'>')
            .map_or(input.len(), |i| i + 1),
        // A lone delimiter is a token by itself, a name runs to its end.
        b if is_delimiter(b) && b != b'/' => 1,
        _ => {
            1 + input[1..]
                .iter()
                .position(|&c| is_space(c) || is_delimiter(c))
                .unwrap_or(input.len() - 1)
        }
    };
    Some(input.split_at(end))
}

/// The text that content draws, one character per byte. `None` if it cannot be
/// known, because the content draws other objects.
pub(crate) fn shown_text(content: &[u8]) -> Option<String> {
    let (mut shown, mut pending) = (String::new(), String::new());
    let mut rest = content;
    while let Some((token, after)) = next_token(rest) {
        rest = after;
        match token {
            [b'(', ..] => pending.extend(literal(token).into_iter().map(char::from)),
            b"<<" => {}
            [b'<', ..] => pending.extend(hex(token).into_iter().map(char::from)),
            b"Do" | b"BI" => return None,
            b"Tj" | b"TJ" | b"'" | b"\"" => shown.push_str(&std::mem::take(&mut pending)),
            // Brackets and numbers inside a TJ list.
            [b'[' | b']' | b'0'..=b'9' | b'-' | b'+' | b'.', ..] => {}
            _ => pending.clear(),
        }
    }
    Some(shown)
}

/// Decodes a string in round brackets.
fn literal(token: &[u8]) -> Vec<u8> {
    let inner = token.get(1..token.len().max(2) - 1).unwrap_or_default();
    let mut out = Vec::new();
    let mut bytes = inner.iter().copied().peekable();
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        match bytes.next() {
            Some(b'n') => out.push(b'\n'),
            Some(b'r') => out.push(b'\r'),
            Some(b't') => out.push(b'\t'),
            Some(b'b') => out.push(8),
            Some(b'f') => out.push(12),
            Some(b'\r') => {
                bytes.next_if_eq(&b'\n');
            }
            Some(b'\n') | None => {}
            Some(d @ b'0'..=b'7') => {
                let mut code = u32::from(d - b'0');
                for _ in 0..2 {
                    if let Some(d) = bytes.next_if(|d| (b'0'..=b'7').contains(d)) {
                        code = code * 8 + u32::from(d - b'0');
                    }
                }
                out.push((code & 0xff) as u8);
            }
            Some(other) => out.push(other),
        }
    }
    out
}

/// Decodes a string in angle brackets.
fn hex(token: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = token
        .iter()
        .filter_map(|&b| char::from(b).to_digit(16))
        .map(|d| d as u8)
        .collect();
    digits
        .chunks(2)
        .map(|c| c[0] * 16 + c.get(1).copied().unwrap_or(0))
        .collect()
}

fn string_len(input: &[u8]) -> usize {
    let (mut depth, mut i) = (0_usize, 0);
    while i < input.len() {
        match input[i] {
            b'\\' => i += 1,
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    input.len()
}

#[cfg(test)]
mod tests {
    use super::{is_balanced, is_closed, shown_text};

    #[test]
    fn finds_what_is_left_open() {
        for good in [
            "",
            "q (a(b)c\\)) Tj [ (x) 3 <41> ] TJ Q",
            "/P << /A [1 2] /B << >> >> BDC EMC % (open",
            "1 2 m 3 4 l S",
            "1 2 3 4 re W n",
            "% only a remark",
            "(a) '",
            "/P << /A true /B null /C << /D <41>>>>> BDC EMC",
            "BX 1 new EX",
            "-.5 +3 --5 12-3 0. re f",
        ] {
            assert!(is_closed(good.as_bytes()), "{good}");
        }
        let bad = [
            "(abc",
            "(a\\)",
            "(a(b)",
            "[ (a) 3",
            "<< /A 1",
            "<< /A 1 >",
            "<41",
            "<",
            "{ 1",
            "]",
            "(a)) Tj",
            "/P << /A 1 > > BDC EMC",
            "q QQ Q",
            "BX 1 new EX q QQ Q",
            "1 g > 0 g",
            "..5 w",
            "1 2m 3 4l 1 g",
            "()",
            "1 0 0",
            "1 0 0 r",
            "1 2 m 3 4 l",
            "1 2 3 4 re W",
            ">>",
            "[ << ] >>",
        ];
        let wrong: Vec<&str> = bad
            .into_iter()
            .filter(|b| is_closed(b.as_bytes()))
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn reads_the_text_that_is_drawn() {
        for (content, want) in [
            (&b"BT /F 1 Tf (Ada) Tj ET"[..], "Ada"),
            (b"[(A) -20 (d) 3 <61>] TJ", "Ada"),
            (b"(a\\(\\101\\)\\\\) Tj", "a(A)\\"),
            (b"/Tx <</A (no)>> BDC EMC", ""),
            (b"1 g 0 0 9 9 re f", ""),
        ] {
            assert_eq!(shown_text(content).as_deref(), Some(want));
        }
        assert_eq!(shown_text(b"/X Do"), None);
        for cut in [&b"("[..], b"(a\\", b"<", b"<4", b"<<"] {
            let _ = shown_text(cut);
        }
    }

    #[test]
    fn accepts_closed_content() {
        for c in [
            &b""[..],
            b"q 1 0 0 1 0 0 cm Q",
            b"BT (hi) Tj ET",
            b"/P <</MCID 0>> BDC q Q EMC",
            b"q\nQ\nq\nQ",
        ] {
            assert!(is_balanced(c), "{:?}", String::from_utf8_lossy(c));
        }
    }

    #[test]
    fn rejects_open_content() {
        for c in [
            &b"q"[..],
            b"Q",
            b"Q q",
            b"q q Q",
            b"BT",
            b"/P BMC",
            b"BI /W 1 ID x EI",
        ] {
            assert!(!is_balanced(c), "{:?}", String::from_utf8_lossy(c));
        }
    }

    #[test]
    fn ignores_operators_inside_strings_names_and_comments() {
        for c in [
            &b"(q (nested q) \\) q) Tj"[..],
            b"% q q q\n",
            b"/q gs /Q gs",
            b"[(q) 12 (Q)] TJ",
            b"<71> Tj",
        ] {
            assert!(is_balanced(c), "{:?}", String::from_utf8_lossy(c));
        }
    }

    #[test]
    fn survives_cut_off_input() {
        for c in [&b"(abc"[..], b"(abc\\", b"<12", b"%", b"<<", b"/", b")"] {
            let _ = is_balanced(c);
        }
    }
}
