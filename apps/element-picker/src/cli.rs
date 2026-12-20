//! The command line.

pub const USAGE: &str = "\
element-picker: pick a UI element and hand an AI coding agent its exact facts.

Usage:
  element-picker                       run in the tray; the hotkey starts a pick
  element-picker pick [--format md|json] [--timeout <s>]
                                       pick one element now and print it
  element-picker at <x> <y> [--format md|json] [--panel]
                                       print the element at a screen point (physical
                                       pixels), with no interaction; --panel shows it
  element-picker --version

Tray options:
  --hotkey <keys>   the hotkey: Ctrl+Alt+Shift+F12 by default, or for example Ctrl+Alt+P

While picking: click picks (that click does not reach the app), Esc or a right
click cancels, and picking stops by itself after the timeout (30 s by default).

Exit codes: 0 picked, 2 cancelled or timed out, 1 error, 64 bad arguments.";

/// How a pick is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Json,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Tray {
        hotkey: Option<String>,
    },
    Pick {
        format: Format,
        timeout_s: u32,
    },
    At {
        x: i32,
        y: i32,
        format: Format,
        panel: bool,
    },
    Version,
    Help,
}

/// The longest a pick may wait, in seconds.
pub const MAX_TIMEOUT_S: u32 = 120;
pub const DEFAULT_TIMEOUT_S: u32 = 30;

fn format_arg(v: Option<&String>) -> Result<Format, String> {
    match v.map(String::as_str) {
        Some("md" | "markdown") => Ok(Format::Markdown),
        Some("json") => Ok(Format::Json),
        Some(other) => Err(format!("unknown format {other:?} (use md or json)")),
        None => Err("--format needs md or json".into()),
    }
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut it = args.iter().peekable();
    let Some(first) = it.next() else {
        return Ok(Command::Tray { hotkey: None });
    };
    match first.as_str() {
        "--version" | "-V" | "version" => Ok(Command::Version),
        "--help" | "-h" | "help" => Ok(Command::Help),
        "--hotkey" => {
            let keys = it.next().ok_or("--hotkey needs keys, such as Ctrl+Shift+C")?;
            if let Some(extra) = it.next() {
                return Err(format!("unexpected argument {extra:?}"));
            }
            Ok(Command::Tray {
                hotkey: Some(keys.clone()),
            })
        }
        "pick" => {
            let mut format = Format::Markdown;
            let mut timeout_s = DEFAULT_TIMEOUT_S;
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--format" => format = format_arg(it.next())?,
                    "--timeout" => {
                        let v = it.next().ok_or("--timeout needs seconds")?;
                        timeout_s = v
                            .parse()
                            .map_err(|_| format!("--timeout: {v:?} is not a number of seconds"))?;
                        if timeout_s == 0 || timeout_s > MAX_TIMEOUT_S {
                            return Err(format!("--timeout must be 1 to {MAX_TIMEOUT_S} seconds"));
                        }
                    }
                    other => return Err(format!("unexpected argument {other:?}")),
                }
            }
            Ok(Command::Pick { format, timeout_s })
        }
        "at" => {
            let x = it.next().ok_or("at needs <x> <y>")?;
            let y = it.next().ok_or("at needs <x> <y>")?;
            let x: i32 = x.parse().map_err(|_| format!("{x:?} is not a pixel position"))?;
            let y: i32 = y.parse().map_err(|_| format!("{y:?} is not a pixel position"))?;
            let mut format = Format::Markdown;
            let mut panel = false;
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--format" => format = format_arg(it.next())?,
                    "--panel" => panel = true,
                    other => return Err(format!("unexpected argument {other:?}")),
                }
            }
            Ok(Command::At { x, y, format, panel })
        }
        other => Err(format!("unknown command {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Command, String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        assert_eq!(p(""), Ok(Command::Tray { hotkey: None }));
        assert_eq!(
            p("--hotkey Ctrl+Alt+P"),
            Ok(Command::Tray {
                hotkey: Some("Ctrl+Alt+P".into())
            })
        );
        assert_eq!(
            p("pick"),
            Ok(Command::Pick {
                format: Format::Markdown,
                timeout_s: 30
            })
        );
        assert_eq!(
            p("pick --format json --timeout 5"),
            Ok(Command::Pick {
                format: Format::Json,
                timeout_s: 5
            })
        );
        assert_eq!(
            p("at 10 -20"),
            Ok(Command::At {
                x: 10,
                y: -20,
                format: Format::Markdown,
                panel: false
            })
        );
        assert_eq!(
            p("at 1 2 --format json --panel"),
            Ok(Command::At {
                x: 1,
                y: 2,
                format: Format::Json,
                panel: true
            })
        );
        assert_eq!(p("--version"), Ok(Command::Version));
    }

    #[test]
    fn mistakes() {
        assert!(p("pick --timeout 0").is_err());
        assert!(p("pick --timeout 500").is_err());
        assert!(p("pick --format yaml").is_err());
        assert!(p("at 1").is_err());
        assert!(p("at x 2").is_err());
        assert!(p("frobnicate").is_err());
    }
}
