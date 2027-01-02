// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Opens saved files in Firefox and Chrome, with throwaway profiles and no
//! window, and checks that the ink can be seen the right way round.

#![allow(clippy::unwrap_used)]

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use gtk::glib;
use ink_core::{Point, Rect, placement::ink_to_page};
use pdf_ink::{FieldState, Mark, covered_fields, insert, inspect};
use test_pdfs::{FormParts, busy_form};

struct Case {
    name: &'static str,
    pdf: Vec<u8>,
    /// Red text from a flattened field must be visible left of the ink.
    text_beside: bool,
}

const fn spot(x0: f64, y0: f64) -> Rect {
    Rect {
        x0,
        y0,
        x1: x0 + 45.0,
        y1: y0 + 30.0,
    }
}

/// Adds an "L" with proportions 3 to 2. Flattens what is under it if asked to.
fn with_l(bytes: &[u8], target: Rect, flatten: bool) -> Vec<u8> {
    let page = inspect(bytes, None).unwrap().pages[0].unwrap();
    let corners = [(0, 0), (10, 0), (10, 30), (60, 30), (60, 40), (0, 40)];
    let bounds = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 60.0,
        y1: 40.0,
    };
    let marks = [Mark {
        page: 0,
        shapes: vec![
            corners
                .iter()
                .map(|&(x, y)| Point::new(x.into(), y.into()))
                .collect(),
        ],
        to_page: ink_to_page(bounds, target, &page),
        color: pdf_ink::INK,
        darkens: false,
    }];
    let fields = covered_fields(bytes, None, &marks).unwrap();
    assert!(
        fields
            .iter()
            .all(|f| matches!(f.state, FieldState::Flattens | FieldState::EmptySignature))
    );
    let ids: Vec<_> = fields.iter().filter(|_| flatten).map(|f| f.id).collect();
    assert_eq!(ids.len(), usize::from(flatten));
    insert(bytes, None, &marks, &ids).unwrap().bytes
}

fn cases() -> Vec<Case> {
    let form = busy_form(&FormParts::default());
    let case = |name, pdf, text_beside| Case {
        name,
        pdf,
        text_beside,
    };
    let free = spot(40.0, 60.0);
    vec![
        case(
            "turned",
            with_l(&test_pdfs::cropped(90), free, false),
            false,
        ),
        case(
            "unbalanced",
            with_l(&test_pdfs::unbalanced(), free, false),
            false,
        ),
        case("filled-text", with_l(&form, spot(200.0, 157.0), true), true),
        case("tick-box", with_l(&form, spot(95.0, 267.0), true), false),
        case(
            "signature-field-removed",
            with_l(&form, spot(200.0, 640.0), true),
            false,
        ),
        case(
            "signature-field-kept",
            with_l(&form, spot(200.0, 640.0), false),
            false,
        ),
        // Across the lower edge of a cloud that another program drew.
        case(
            "cloud",
            with_l(
                &test_pdfs::drawing_notes(0, true),
                spot(100.0, 335.0),
                false,
            ),
            false,
        ),
        case(
            "cloud-without-look",
            with_l(
                &test_pdfs::drawing_notes(0, false),
                spot(100.0, 335.0),
                false,
            ),
            false,
        ),
    ]
}

fn picture(png: &[u8]) -> cairo::ImageSurface {
    cairo::ImageSurface::create_from_png(&mut &png[..]).unwrap()
}

/// What is wrong with the picture, if anything.
fn problem(case: &Case, surface: cairo::ImageSurface) -> Option<String> {
    let row = surface.stride() as usize / 4;
    let data = surface.take_data().unwrap();
    let pixels = data.as_chunks::<4>().0;
    let is_ink = |x: usize, y: usize| {
        let p = pixels[y * row + x];
        let near = |v: u8, want: i32| (i32::from(v) - want).abs() < 10;
        near(p[0], 41) && near(p[1], 10) && near(p[2], 10)
    };
    let is_red = |x: usize, y: usize| {
        let p = pixels[y * row + x];
        p[2] > 200 && p[1] < 90 && p[0] < 90
    };
    let found: Vec<_> = (0..pixels.len() / row)
        .flat_map(|y| (0..row).map(move |x| (x, y)))
        // Edges of black text can have the same color, so look for solid blocks.
        .filter(|&(x, y)| {
            x + 3 < row
                && (y + 3) * row < pixels.len()
                && (0..16).all(|i| is_ink(x + i % 4, y + i / 4))
        })
        .collect();
    let Some(x0) = found.iter().map(|p| p.0).min() else {
        return Some("no ink visible".into());
    };
    let x1 = found.iter().map(|p| p.0).max().unwrap() + 4;
    let y0 = found.iter().map(|p| p.1).min().unwrap();
    let y1 = found.iter().map(|p| p.1).max().unwrap() + 4;
    let (w, h) = (x1 - x0, y1 - y0);
    if (w as f64 / h as f64 - 1.5).abs() > 0.1 {
        return Some(format!("ink is {w} by {h}"));
    }
    if !is_ink(x0 + w / 12, y0 + h / 8)
        || !is_ink(x0 + w * 9 / 10, y0 + h * 7 / 8)
        || is_ink(x0 + w * 9 / 10, y0 + h / 5)
    {
        return Some("ink is turned or partly hidden".into());
    }
    if case.text_beside && !(y0..y1).any(|y| (0..x0).any(|x| is_red(x, y))) {
        return Some("the field's text is gone".into());
    }
    None
}

fn keep(browser: &str, case: &Case, png: &[u8]) {
    if let Some(dir) = std::env::var_os("INKDOCK_UI_SHOTS") {
        std::fs::write(
            Path::new(&dir).join(format!("{browser}-{}.png", case.name)),
            png,
        )
        .unwrap();
    }
}

fn assert_all_good(browser: &str, results: Vec<(&str, Option<String>)>) {
    let bad: Vec<_> = results.iter().filter(|r| r.1.is_some()).collect();
    assert!(bad.is_empty(), "{browser}: {bad:?}");
}

#[test]
fn firefox_shows_the_ink() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases();
    let results = std::thread::scope(|s| {
        let running: Vec<_> = cases
            .iter()
            .map(|case| {
                let dir = dir.path();
                s.spawn(move || {
                    let png = firefox(dir, case);
                    keep("firefox", case, &png);
                    (case.name, problem(case, picture(&png)))
                })
            })
            .collect();
        running.into_iter().map(|r| r.join().unwrap()).collect()
    });
    assert_all_good("Firefox", results);
}

fn firefox(dir: &Path, case: &Case) -> Vec<u8> {
    let file = dir.join(format!("{}.pdf", case.name));
    std::fs::write(&file, &case.pdf).unwrap();
    let profile = dir.join(format!("{}-profile", case.name));
    std::fs::create_dir(&profile).unwrap();
    let png = dir.join(format!("{}.png", case.name));
    let out = Command::new("timeout")
        .args(["40", "firefox", "--headless", "--no-remote"])
        .arg("--window-size=900,1400")
        .arg("--profile")
        .arg(&profile)
        .arg("--screenshot")
        .arg(&png)
        .arg(format!("file://{}", file.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}: Firefox failed", case.name);
    std::fs::read(png).unwrap()
}

/// Chrome, driven through a private pipe.
struct Chrome {
    process: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    count: u32,
}

impl Chrome {
    fn start(profile: &Path) -> Self {
        // Chrome reads commands from file 3 and answers on file 4.
        let mut process = Command::new("bash")
            .arg("-c")
            .arg(
                "exec timeout 50 google-chrome --headless=new --user-data-dir=\"$0\" \
                 --no-first-run --disable-gpu --window-size=1000,1400 \
                 --remote-debugging-pipe about:blank 3<&0 4>&1 >/dev/null 2>&1",
            )
            .arg(profile)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            to: process.stdin.take().unwrap(),
            from: BufReader::new(process.stdout.take().unwrap()),
            process,
            count: 0,
        }
    }

    /// Sends a command and returns the raw answer.
    fn ask(&mut self, method: &str, params: &str, session: Option<&str>) -> String {
        self.count += 1;
        let id = self.count;
        let session = session.map_or(String::new(), |s| format!(",\"sessionId\":\"{s}\""));
        let message =
            format!("{{\"id\":{id},\"method\":\"{method}\",\"params\":{params}{session}}}\0");
        self.to.write_all(message.as_bytes()).unwrap();
        loop {
            let mut answer = Vec::new();
            self.from.read_until(0, &mut answer).unwrap();
            assert!(
                !answer.is_empty(),
                "Chrome stopped. Is google-chrome installed?"
            );
            let answer = String::from_utf8_lossy(&answer).into_owned();
            if answer.starts_with(&format!("{{\"id\":{id},")) {
                assert!(!answer.contains("\"error\":"), "{method}: {answer}");
                return answer;
            }
        }
    }

    fn open(&mut self, file: &Path) -> String {
        let url = format!("file://{}#toolbar=0&navpanes=0", file.display());
        let target = value(
            &self.ask(
                "Target.createTarget",
                &format!("{{\"url\":\"{url}\"}}"),
                None,
            ),
            "targetId",
        );
        let params = format!("{{\"targetId\":\"{target}\",\"flatten\":true}}");
        value(
            &self.ask("Target.attachToTarget", &params, None),
            "sessionId",
        )
    }

    fn screenshot(&mut self, session: &str) -> Vec<u8> {
        let answer = self.ask("Page.captureScreenshot", "{}", Some(session));
        glib::base64_decode(&value(&answer, "data"))
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self
            .to
            .write_all(b"{\"id\":9999,\"method\":\"Browser.close\"}\0");
        let _ = self.process.wait();
    }
}

fn value(answer: &str, key: &str) -> String {
    let start = format!("\"{key}\":\"");
    let rest = &answer[answer.find(&start).unwrap() + start.len()..];
    rest[..rest.find('"').unwrap()].to_owned()
}

#[test]
fn chrome_shows_the_ink() {
    let dir = tempfile::tempdir().unwrap();
    let mut chrome = Chrome::start(&dir.path().join("profile"));
    let cases = cases();
    let results = cases
        .iter()
        .map(|case| {
            let file = dir.path().join(format!("{}.pdf", case.name));
            std::fs::write(&file, &case.pdf).unwrap();
            let session = chrome.open(&file);
            // The page appears a moment after the viewer does.
            let end = Instant::now() + Duration::from_secs(5);
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let png = chrome.screenshot(&session);
                let problem = problem(case, picture(&png));
                if problem.is_none() || Instant::now() > end {
                    keep("chrome", case, &png);
                    return (case.name, problem);
                }
            }
        })
        .collect();
    assert_all_good("Chrome", results);
}
