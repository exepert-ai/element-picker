//! `uia-fixture [--at X Y] [--seconds N]`: opens a small window with known
//! Win32 controls (topmost, without taking focus), prints their screen
//! rectangles as one JSON line, and closes itself after N seconds (10 by
//! default).

#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use element_picker_uia::desktop;
    use std::io::Write;

    desktop::attach_parent_console();
    desktop::set_dpi_aware();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut at = (120, 120);
    let mut seconds = 10;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--at" if i + 2 < args.len() => {
                at = (args[i + 1].parse().unwrap_or(at.0), args[i + 2].parse().unwrap_or(at.1));
                i += 2;
            }
            "--seconds" if i + 1 < args.len() => {
                seconds = args[i + 1].parse().unwrap_or(seconds);
                i += 1;
            }
            other => {
                eprintln!("uia-fixture: unknown argument {other}");
                std::process::exit(64);
            }
        }
        i += 1;
    }
    let fixture = match desktop::fixture::open(at.0, at.1, seconds) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("uia-fixture: {e}");
            std::process::exit(1);
        }
    };
    let rects: Vec<String> = fixture
        .controls
        .iter()
        .map(|c| format!("\"{}\":[{},{},{},{}]", c.name, c.rect.0, c.rect.1, c.rect.2, c.rect.3))
        .collect();
    let w = fixture.window.rect();
    println!(
        "{{\"pid\":{},\"window\":[{},{},{},{}],\"controls\":{{{}}}}}",
        std::process::id(),
        w.0,
        w.1,
        w.2,
        w.3,
        rects.join(",")
    );
    let _ = std::io::stdout().flush();
    std::process::exit(desktop::run_message_loop());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("uia-fixture runs on Windows only.");
    std::process::exit(1);
}
