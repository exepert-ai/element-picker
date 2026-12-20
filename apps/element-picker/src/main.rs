//! element-picker: pick any UI element and hand an AI coding agent its
//! exact facts. See the README for the tray app, the command line and the
//! web picker.

#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
mod cli;
mod config;
mod hotkey;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod worker;

use cli::{Command, Format};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
fn main() {
    use element_picker_uia::desktop;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match cli::parse(&args) {
        Ok(c) => c,
        Err(e) => {
            desktop::attach_parent_console();
            eprintln!("element-picker: {e}\n\n{}", cli::USAGE);
            std::process::exit(64);
        }
    };
    if !matches!(command, Command::Tray { .. }) {
        desktop::attach_parent_console();
    }
    desktop::set_dpi_aware();
    let (config, problem) = config::Config::load();
    if let Some(p) = &problem {
        eprintln!("element-picker: {p}");
    }
    let code = match command {
        Command::Version => {
            println!("element-picker {VERSION}");
            0
        }
        Command::Help => {
            println!("{}", cli::USAGE);
            0
        }
        Command::At { x, y, format, panel } => {
            // On its own thread, so an app that never answers UI Automation
            // cannot hang the command: it gives up after 10 seconds.
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(
                    element_picker_uia::Uia::new()
                        .and_then(|u| u.pick_at(x, y))
                        .map_err(|e| e.to_string()),
                );
            });
            let pick = rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap_or_else(|_| Err("UI Automation did not answer within 10 s".to_string()));
            match pick {
                Ok(pick) => {
                    print_pick(&pick, format);
                    if panel {
                        match app::show_one(pick, &config) {
                            Ok(()) => desktop::run_message_loop(),
                            Err(e) => {
                                eprintln!("element-picker: {e}");
                                1
                            }
                        }
                    } else {
                        0
                    }
                }
                Err(e) => {
                    eprintln!("element-picker: {e}");
                    1
                }
            }
        }
        Command::Pick { format, timeout_s } => {
            let config = app::once_config(config, timeout_s);
            match app::start(app::Mode::Once(format), config, None) {
                Ok(()) => desktop::run_message_loop(),
                Err(e) => {
                    eprintln!("element-picker: {e}");
                    1
                }
            }
        }
        Command::Tray { hotkey } => {
            // One tray copy per session: a second start shows the first one's panel.
            match desktop::SingleInstance::acquire("Local\\element-picker-tray") {
                None => {
                    if let Some(first) = desktop::find_app_window(app::MAIN_TITLE) {
                        first.post(app::SHOW_PANEL, 0, 0);
                    } else {
                        desktop::message_box("element-picker", "element-picker is already running in the tray.");
                    }
                    0
                }
                Some(_instance) => match app::start(app::Mode::Tray, config, hotkey) {
                    Ok(()) => desktop::run_message_loop(),
                    Err(e) => {
                        desktop::message_box("element-picker", &e);
                        1
                    }
                },
            }
        }
    };
    std::process::exit(code);
}

#[cfg(windows)]
fn print_pick(pick: &element_picker_core::Pick, format: Format) {
    use std::io::Write;
    let text = match format {
        Format::Markdown => pick.to_markdown(),
        Format::Json => pick.to_json() + "\n",
    };
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

#[cfg(not(windows))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        Ok(Command::Version) => println!("element-picker {VERSION}"),
        Ok(Command::Help) => println!("{}", cli::USAGE),
        _ => {
            eprintln!(
                "element-picker picks Windows controls and runs on Windows only. For web pages, use js/picker.js or the extension."
            );
            std::process::exit(1);
        }
    }
    let _ = Format::Json;
    let _ = config::Config::default();
    let _ = hotkey::Hotkey::parse(hotkey::DEFAULT);
}
