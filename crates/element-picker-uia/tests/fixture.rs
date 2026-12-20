//! Picks the fixture window's controls by screen point and compares them
//! with what the window itself reports.
//!
//! These tests open a real (topmost, non-activating) window for a few
//! seconds, so they run only when ELEMENT_PICKER_WINDOW_TESTS is set (CI
//! sets it); otherwise they say they were skipped and pass.

#![cfg(windows)]

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use element_picker_core::{Source, Space};
use element_picker_uia::desktop::{self, fixture};
use element_picker_uia::{Uia, process_name};

fn enabled() -> bool {
    if std::env::var_os("ELEMENT_PICKER_WINDOW_TESTS").is_some() {
        return true;
    }
    eprintln!("skipped: set ELEMENT_PICKER_WINDOW_TESTS=1 to open the fixture window");
    false
}

fn center(r: (i32, i32, i32, i32)) -> (i32, i32) {
    ((r.0 + r.2) / 2, (r.1 + r.3) / 2)
}

#[test]
fn process_name_is_the_file_name_only() {
    let name = process_name(std::process::id());
    assert!(name.ends_with(".exe"), "{name}");
    assert!(!name.contains('\\') && !name.contains('/'), "{name}");
    assert_eq!(process_name(0), "");
}

#[test]
fn picks_the_fixture_controls_by_point() {
    if !enabled() {
        return;
    }
    desktop::set_dpi_aware();
    let (tx, rx) = mpsc::channel();
    let ui = thread::spawn(move || {
        // Closes itself after 10 seconds whatever happens to the test.
        let f = fixture::open(160, 160, 10).expect("fixture window");
        tx.send((f.window, f.controls.clone())).unwrap();
        desktop::run_message_loop();
    });
    let (window, controls) = rx.recv_timeout(Duration::from_secs(5)).expect("the fixture opened");
    thread::sleep(Duration::from_millis(400));
    let uia = Uia::new().expect("UI Automation");
    let get = |name: &str| controls.iter().find(|c| c.name == name).unwrap().clone();
    let pid = std::process::id();

    let save = get("save");
    let (x, y) = center(save.rect);
    let hover = uia.hover_at(x, y).unwrap();
    assert_eq!(hover.label, "Button \"Save\"");
    assert_eq!(hover.rect, save.rect);
    assert_eq!(hover.pid, pid);

    let p = uia.pick_at(x, y).unwrap();
    assert_eq!(p.source, Source::Windows);
    assert_eq!(p.element, "Button");
    assert_eq!(p.name.as_deref(), Some("Save"));
    assert_eq!(p.label, "Button \"Save\"");
    assert_eq!(p.attributes.get("AutomationId"), Some("1001"));
    assert_eq!(p.attributes.get("ClassName"), Some("Button"));
    assert_eq!(p.attributes.get("FrameworkId"), Some("Win32"));
    assert_eq!(p.attributes.get("IsEnabled"), Some("true"));
    assert!(
        p.attributes.get("Patterns").unwrap_or("").contains("Invoke"),
        "{:?}",
        p.attributes
    );
    assert_eq!(p.rect.space, Space::Screen);
    assert_eq!(
        (
            p.rect.left as i32,
            p.rect.top as i32,
            (p.rect.left + p.rect.width) as i32,
            (p.rect.top + p.rect.height) as i32
        ),
        save.rect
    );
    assert_eq!(p.path.last().unwrap(), "Button \"Save\" #1001");
    assert!(
        p.path[0].starts_with(&format!("Window \"{}\"", fixture::TITLE)),
        "{:?}",
        p.path
    );
    assert_eq!(p.context.window_title.as_deref(), Some(fixture::TITLE));
    assert_eq!(p.context.pid, Some(pid));
    assert_eq!(p.context.process.as_deref(), Some(process_name(pid).as_str()));
    assert_eq!(p.context.framework.as_deref(), Some("Win32"));
    assert!(p.styles.is_empty());
    let md = p.to_markdown();
    assert!(md.contains("#### PATH\n`Window \"element-picker fixture\""), "{md}");
    assert!(md.contains("a native control has no CSS"), "{md}");

    let remember = uia
        .pick_at(center(get("remember").rect).0, center(get("remember").rect).1)
        .unwrap();
    assert_eq!(remember.element, "CheckBox");
    assert_eq!(remember.name.as_deref(), Some("Remember me"));
    assert!(
        remember.attributes.get("Patterns").unwrap_or("").contains("Toggle"),
        "{:?}",
        remember.attributes
    );

    let status = uia
        .pick_at(center(get("status").rect).0, center(get("status").rect).1)
        .unwrap();
    assert_eq!(status.element, "Text");
    assert_eq!(status.name.as_deref(), Some("Status: ready"));

    let input = uia
        .pick_at(center(get("input").rect).0, center(get("input").rect).1)
        .unwrap();
    assert_eq!(input.element, "Edit");
    assert_eq!(input.attributes.get("AutomationId"), Some("1004"));
    assert!(
        input.attributes.get("Patterns").unwrap_or("").contains("Value"),
        "{:?}",
        input.attributes
    );

    let delete = uia
        .pick_at(center(get("delete").rect).0, center(get("delete").rect).1)
        .unwrap();
    assert_eq!(delete.name.as_deref(), Some("Delete"));
    assert_eq!(delete.attributes.get("IsEnabled"), Some("false"));

    fixture::Fixture::close_from_anywhere(window);
    ui.join().unwrap();
}
