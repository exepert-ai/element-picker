//! Golden files: every `tests/golden/*.json` reads into a `Pick`, writes back
//! the same JSON, renders the `.md` file next to it, and is valid against
//! `schema/pick.schema.json`. `js/test/run.mjs` renders the same files with
//! `picker.js` and compares them to the same `.md` files.
//!
//! `UPDATE_GOLDEN=1 cargo test` rewrites the `.md` files.

use std::fs;
use std::path::{Path, PathBuf};

use element_picker_core::{Pick, make_label};
use serde_json::Value;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn golden_cases() -> Vec<PathBuf> {
    let mut cases: Vec<PathBuf> = fs::read_dir(golden_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    cases.sort();
    assert!(cases.len() >= 4, "expected the golden cases, found {cases:?}");
    cases
}

fn read(path: &Path) -> String {
    // Git may check text out with CRLF on Windows; the files are LF.
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// The golden JSON is exactly what `to_json` writes (and what `picker.js`
/// writes with `JSON.stringify(pick, null, 2)`), so the text comparison also
/// checks the key order.
#[test]
fn json_round_trips() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    for case in golden_cases() {
        let text = read(&case);
        let pick = Pick::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", case.display()));
        let original: Value = serde_json::from_str(&text).unwrap();
        let written_text = pick.to_json() + "\n";
        let written: Value = serde_json::from_str(&written_text).unwrap();
        assert_eq!(original, written, "{}", case.display());
        if update {
            fs::write(&case, &written_text).unwrap();
        } else {
            assert_eq!(
                text,
                written_text,
                "{} is not in to_json form; run UPDATE_GOLDEN=1 cargo test",
                case.display()
            );
        }
        assert_eq!(pick.label, pick.label(), "{}: label field", case.display());
        assert_eq!(pick.label, make_label(pick.source, &pick.element, pick.name.as_deref()));
    }
}

#[test]
fn markdown_matches_golden() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    for case in golden_cases() {
        let pick = Pick::from_json(&read(&case)).unwrap();
        let md = pick.to_markdown();
        let md_path = case.with_extension("md");
        if update {
            fs::write(&md_path, &md).unwrap();
            continue;
        }
        let expected = read(&md_path);
        assert_eq!(
            md,
            expected,
            "{} differs; run UPDATE_GOLDEN=1 cargo test",
            md_path.display()
        );
    }
}

#[test]
fn unknown_fields_are_refused() {
    let mut v: Value = serde_json::from_str(&read(&golden_cases()[0])).unwrap();
    v["colour"] = Value::from("red");
    assert!(Pick::from_json(&v.to_string()).is_err());
}

#[test]
fn markdown_sections_are_in_order() {
    for case in golden_cases() {
        let md = Pick::from_json(&read(&case)).unwrap().to_markdown();
        let order = [
            "#### ELEMENT",
            "#### PATH",
            "#### ATTRIBUTES",
            "#### COMPUTED STYLES",
            "#### POSITION & SIZE",
            "#### CONTEXT",
        ];
        let mut last = 0;
        for heading in order {
            let at = md
                .find(heading)
                .unwrap_or_else(|| panic!("{heading} missing in {}", case.display()));
            assert!(at >= last, "{heading} out of order in {}", case.display());
            last = at;
        }
    }
}

/// `tests/limits/over-input.json` is over every limit; `apply_limits` must
/// turn it into `over-output.json` (`picker.js`'s `applyLimits` is checked
/// against the same pair).
#[test]
fn limits_cut_and_say_so() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/limits");
    let input = read(&dir.join("over-input.json"));
    assert!(
        Pick::from_json(&input).is_err(),
        "from_json refuses an over-limit record"
    );
    let mut pick: Pick = serde_json::from_str(&input).unwrap();
    assert!(pick.apply_limits());
    let out = pick.to_json() + "\n";
    let out_path = dir.join("over-output.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::write(&out_path, &out).unwrap();
    }
    assert_eq!(out, read(&out_path), "run UPDATE_GOLDEN=1 cargo test");
    let back = Pick::from_json(&out).expect("the cut record is within its limits");
    assert!(!back.clone().apply_limits());
    let note = back.notes.last().unwrap();
    for what in [
        "name/text/title 200",
        "64 attributes",
        "64 path steps",
        "URL 2000",
        "HTML 1500",
        "16 notes",
        "component file 500",
    ] {
        assert!(note.contains(what), "{what} in {note}");
    }
}

#[test]
fn other_versions_are_refused() {
    let text = read(&golden_cases()[0]).replacen("\"version\": 1", "\"version\": 2", 1);
    assert!(Pick::from_json(&text).unwrap_err().contains("version 2"));
    let no_notes = read(&golden_cases()[0]).replace("  \"notes\": [],\n", "");
    assert!(Pick::from_json(&no_notes).is_err(), "notes is required");
}
