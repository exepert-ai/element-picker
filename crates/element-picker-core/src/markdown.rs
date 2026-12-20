//! The Markdown rendering. `js/picker.js` has the same rules in
//! `toMarkdown`; keep the two in step (the golden files test both).

use std::fmt::Write;

use crate::{Pick, Source, Space};

/// Values (attributes, styles, names, path steps…) longer than this many
/// characters are cut and end with `…`.
pub const VALUE_LIMIT: usize = 200;
/// The HTML section is cut at this many characters.
pub const HTML_LIMIT: usize = 1500;

/// Collapses runs of whitespace to one space and trims the ends.
pub(crate) fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cuts `s` to at most `limit` characters (Unicode scalar values), the last
/// being `…` when anything was cut.
pub(crate) fn cut(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s.to_string();
    }
    let mut out: String = s.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// An inline code span that survives backticks in the value.
fn code(s: &str) -> String {
    if s.contains('`') {
        format!("`` {s} ``")
    } else {
        format!("`{s}`")
    }
}

fn value(s: &str) -> String {
    code(&cut(&collapse(s), VALUE_LIMIT))
}

/// Shortest round-trip form, the same as JavaScript's `String(number)` for
/// the values a pick holds.
fn num(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

pub(crate) fn render(p: &Pick) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "### Picked element: {}", code(&p.label));

    s.push_str("\n#### ELEMENT\n");
    let kind = if p.source == Source::Web { "tag" } else { "control type" };
    let _ = writeln!(s, "- {kind}: {}", value(&p.element));
    if let Some(name) = &p.name {
        let _ = writeln!(s, "- name: {}", value(name));
    }
    if let Some(role) = &p.role {
        let _ = writeln!(s, "- role: {}", value(role));
    }
    if let Some(text) = &p.text {
        let _ = writeln!(s, "- text: {}", value(text));
    }
    let source = match p.source {
        Source::Web => "web page",
        Source::Windows => "Windows app (UI Automation)",
        Source::Rune => "Rune app (UI Automation)",
    };
    let _ = writeln!(s, "- source: {source}");

    s.push_str("\n#### PATH\n");
    if p.path.is_empty() {
        s.push_str("- none\n");
    } else {
        let steps: Vec<String> = p.path.iter().map(|step| cut(&collapse(step), VALUE_LIMIT)).collect();
        let _ = writeln!(s, "{}", code(&steps.join(" > ")));
    }

    s.push_str("\n#### ATTRIBUTES\n");
    if p.attributes.is_empty() {
        s.push_str("- none\n");
    }
    for (k, v) in p.attributes.iter() {
        let _ = writeln!(s, "- {}: {}", value(k), value(v));
    }

    s.push_str("\n#### COMPUTED STYLES\n");
    if p.styles.is_empty() {
        if p.source == Source::Web {
            s.push_str("- none\n");
        } else {
            s.push_str("- none: a native control has no CSS, and UI Automation reports no styles. For page content, use the web picker.\n");
        }
    }
    for (k, v) in p.styles.iter() {
        let _ = writeln!(s, "- {}: {}", value(k), value(v));
    }

    s.push_str("\n#### POSITION & SIZE\n");
    let space = match p.rect.space {
        Space::Viewport => "CSS px, relative to the viewport",
        Space::Screen => "physical px, relative to the screen",
    };
    let _ = writeln!(
        s,
        "- top: {}, left: {}, width: {}, height: {} ({space})",
        num(p.rect.top),
        num(p.rect.left),
        num(p.rect.width),
        num(p.rect.height)
    );

    if let Some(c) = &p.component {
        s.push_str("\n#### COMPONENT\n");
        let _ = writeln!(s, "- framework: {}", value(&c.framework));
        if let Some(name) = &c.name {
            let _ = writeln!(s, "- name: {}", value(name));
        }
        if let Some(file) = &c.file {
            let mut at = file.clone();
            if let Some(line) = c.line {
                let _ = write!(at, ":{line}");
                if let Some(col) = c.column {
                    let _ = write!(at, ":{col}");
                }
            }
            let _ = writeln!(s, "- file: {}", value(&at));
        }
    }

    s.push_str("\n#### CONTEXT\n");
    let c = &p.context;
    if let Some(title) = &c.title {
        let _ = writeln!(s, "- page title: {}", value(title));
    }
    if let Some(url) = &c.url {
        let _ = writeln!(s, "- url: {}", value(url));
    }
    if let Some(frame) = &c.frame_url {
        let _ = writeln!(s, "- frame url: {}", value(frame));
    }
    if let Some(vp) = &c.viewport {
        let _ = write!(s, "- viewport: {} × {} CSS px", num(vp.width), num(vp.height));
        if let Some(dpr) = c.device_pixel_ratio {
            let _ = write!(s, ", device pixel ratio {}", num(dpr));
        }
        s.push('\n');
    }
    if let Some(title) = &c.window_title {
        let _ = writeln!(s, "- window: {}", value(title));
    }
    if let Some(process) = &c.process {
        match c.pid {
            Some(pid) => {
                let _ = writeln!(s, "- process: {} (pid {pid})", value(process));
            }
            None => {
                let _ = writeln!(s, "- process: {}", value(process));
            }
        }
    }
    if let Some(fw) = &c.framework {
        let _ = writeln!(s, "- framework: {}", value(fw));
    }
    let _ = writeln!(s, "- picked at: {}", p.picked_at);

    if let Some(html) = &p.html {
        s.push_str("\n#### HTML\n");
        let fence = if html.contains("```") { "~~~~" } else { "```" };
        let _ = writeln!(s, "{fence}html\n{}\n{fence}", cut(html.trim(), HTML_LIMIT));
    }

    if !p.notes.is_empty() {
        s.push_str("\n#### NOTES\n");
        for note in &p.notes {
            let _ = writeln!(s, "- {}", collapse(note));
        }
    }

    let _ = writeln!(
        s,
        "\n_Values over {VALUE_LIMIT} characters are cut and end with …; HTML is cut at {HTML_LIMIT} characters._"
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_counts_characters_not_bytes() {
        assert_eq!(cut("héllo", 5), "héllo");
        assert_eq!(cut("héllo!", 5), "héll…");
        assert_eq!(cut("", 3), "");
    }

    #[test]
    fn code_spans_survive_backticks() {
        assert_eq!(code("a`b"), "`` a`b ``");
        assert_eq!(code("ab"), "`ab`");
    }

    #[test]
    fn numbers_print_like_javascript() {
        assert_eq!(num(12.0), "12");
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(-0.25), "-0.25");
        assert_eq!(num(1280.0), "1280");
    }
}
