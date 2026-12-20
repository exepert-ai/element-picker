//! `schema/pick.schema.json` against the Rust type: the golden records and a
//! fully filled record are valid, the schema names exactly the fields the
//! type writes (at every level), and its `required` lists exactly the fields
//! that are never left out.

use std::collections::BTreeSet;
use std::path::Path;

use element_picker_core::{Component, Context, Pairs, Pick, Rect, Size, Source, Space};
use serde_json::Value;

fn schema() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/pick.schema.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn full_pick() -> Pick {
    let mut p = Pick::new(
        Source::Web,
        "button",
        Rect {
            top: 1.0,
            left: 2.0,
            width: 3.0,
            height: 4.0,
            space: Space::Viewport,
        },
    );
    p.name = Some("n".into());
    p.role = Some("button".into());
    p.text = Some("t".into());
    p.path = vec!["html".into(), "body".into(), "button".into()];
    p.attributes = Pairs::from_iter([("id", "x")]);
    p.styles = Pairs::from_iter([("color", "red")]);
    p.context = Context {
        url: Some("http://127.0.0.1/".into()),
        title: Some("t".into()),
        frame_url: Some("http://127.0.0.1/f".into()),
        viewport: Some(Size {
            width: 800.0,
            height: 600.0,
        }),
        device_pixel_ratio: Some(1.0),
        window_title: Some("w".into()),
        process: Some("p.exe".into()),
        pid: Some(1),
        framework: Some("react".into()),
    };
    p.component = Some(Component {
        framework: "react".into(),
        name: Some("C".into()),
        file: Some("c.jsx".into()),
        line: Some(1),
        column: Some(2),
    });
    p.html = Some("<button></button>".into());
    p.notes = vec!["note".into()];
    p
}

fn minimal_pick() -> Pick {
    Pick::new(
        Source::Windows,
        "Pane",
        Rect {
            top: 0.0,
            left: 0.0,
            width: 0.0,
            height: 0.0,
            space: Space::Screen,
        },
    )
}

fn keys(v: &Value) -> BTreeSet<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

fn schema_keys(s: &Value) -> BTreeSet<String> {
    keys(&s["properties"])
}

#[test]
fn records_are_valid() {
    let schema = schema();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let errors: Vec<String> = validator.iter_errors(&v).map(|e| e.to_string()).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", path.display());
            checked += 1;
        }
    }
    assert!(checked >= 4);
    for p in [full_pick(), minimal_pick()] {
        let v: Value = serde_json::from_str(&p.to_json()).unwrap();
        let errors: Vec<String> = validator.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{errors:?}");
    }
}

#[test]
fn schema_names_exactly_the_written_fields() {
    let schema = schema();
    let full: Value = serde_json::from_str(&full_pick().to_json()).unwrap();
    assert_eq!(schema_keys(&schema), keys(&full));
    for nested in ["rect", "context", "component"] {
        assert_eq!(
            schema_keys(&schema["properties"][nested]),
            keys(&full[nested]),
            "{nested}"
        );
    }
    assert_eq!(
        schema_keys(&schema["properties"]["context"]["properties"]["viewport"]),
        keys(&full["context"]["viewport"])
    );
}

#[test]
fn required_is_exactly_what_is_never_left_out() {
    let schema = schema();
    let minimal: Value = serde_json::from_str(&minimal_pick().to_json()).unwrap();
    let required: BTreeSet<String> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(required, keys(&minimal));
    assert!(keys(&minimal["context"]).is_empty());
}

#[test]
fn schema_enums_match_the_rust_enums() {
    let schema = schema();
    let sources: Vec<&str> = schema["properties"]["source"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        sources,
        [Source::Web.as_str(), Source::Windows.as_str(), Source::Rune.as_str()]
    );
    for s in &sources {
        let parsed: Source = serde_json::from_value(Value::from(*s)).unwrap();
        assert_eq!(parsed.as_str(), *s);
    }
    let spaces = &schema["properties"]["rect"]["properties"]["space"]["enum"];
    for s in spaces.as_array().unwrap() {
        let _: Space = serde_json::from_value(s.clone()).unwrap();
    }
}

#[test]
fn schema_refuses_what_serde_refuses() {
    let validator = jsonschema::validator_for(&schema()).unwrap();
    let mut v: Value = serde_json::from_str(&full_pick().to_json()).unwrap();
    v["rect"]["depth"] = Value::from(1);
    assert!(!validator.is_valid(&v));
    assert!(serde_json::from_value::<Pick>(v).is_err());
    let mut v: Value = serde_json::from_str(&minimal_pick().to_json()).unwrap();
    v["source"] = Value::from("mac");
    assert!(!validator.is_valid(&v));
    assert!(serde_json::from_value::<Pick>(v).is_err());
}

#[test]
fn the_schema_states_the_record_limits() {
    let validator = jsonschema::validator_for(&schema()).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/limits");
    let over: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("over-input.json")).unwrap()).unwrap();
    let cut: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("over-output.json")).unwrap()).unwrap();
    assert!(
        !validator.is_valid(&over),
        "the over-limit record is refused by the schema"
    );
    let errors: Vec<String> = validator.iter_errors(&cut).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
}
