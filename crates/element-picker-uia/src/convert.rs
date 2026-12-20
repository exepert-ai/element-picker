//! Turns what UI Automation reported into a `Pick`. No platform code, so
//! the rules are tested everywhere.

use element_picker_core::{Context, Pairs, Pick, Rect, Source, Space};

use crate::control_types::control_type_name;

/// The properties read from one UI Automation element.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawElement {
    pub control_type: i32,
    pub name: String,
    pub automation_id: String,
    pub class_name: String,
    pub framework_id: String,
    pub localized_control_type: String,
    pub help_text: String,
    pub access_key: String,
    pub accelerator_key: String,
    pub is_enabled: bool,
    pub is_offscreen: bool,
    pub is_keyboard_focusable: bool,
    pub has_keyboard_focus: bool,
    /// Names of the control patterns the element supports, such as `Invoke`.
    pub patterns: Vec<&'static str>,
    /// BoundingRectangle: left, top, right, bottom in physical screen pixels.
    pub rect: (i32, i32, i32, i32),
    pub pid: u32,
}

/// One ancestor of the element, for the path.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawAncestor {
    pub control_type: i32,
    pub name: String,
    pub automation_id: String,
}

/// Where the element lives.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawContext {
    /// The Name of the top-level window the element is in.
    pub window_title: String,
    /// The executable's file name (never its full path).
    pub process: String,
    /// The FrameworkId of the top-level window, used when the element has none.
    pub window_framework: String,
}

/// The FrameworkId that Rune apps report.
pub const RUNE_FRAMEWORK: &str = "Rune";

fn short(s: &str, limit: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= limit {
        s
    } else {
        let mut out: String = s.chars().take(limit - 1).collect();
        out.push('…');
        out
    }
}

/// One path step: `ControlType "Name" #AutomationId` (the parts that are empty are left out).
pub fn path_step(control_type: i32, name: &str, automation_id: &str) -> String {
    let mut step = control_type_name(control_type);
    let name = short(name, 40);
    if !name.is_empty() {
        step.push_str(&format!(" \"{name}\""));
    }
    let id = automation_id.trim();
    if !id.is_empty() {
        step.push_str(&format!(" #{}", short(id, 60)));
    }
    step
}

fn yes_no(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

/// Builds the pick. `ancestors` run from the top-level window down to the
/// element's parent (the desktop itself is not included).
pub fn to_pick(el: &RawElement, ancestors: &[RawAncestor], ctx: &RawContext) -> Pick {
    let framework = if el.framework_id.is_empty() {
        ctx.window_framework.clone()
    } else {
        el.framework_id.clone()
    };
    let is_rune = framework == RUNE_FRAMEWORK;
    let source = if is_rune { Source::Rune } else { Source::Windows };
    let (l, t, r, b) = el.rect;
    let rect = Rect {
        top: t as f64,
        left: l as f64,
        width: (r - l).max(0) as f64,
        height: (b - t).max(0) as f64,
        space: Space::Screen,
    };
    let mut pick = Pick::new(source, control_type_name(el.control_type), rect);
    let name = el.name.trim();
    if !name.is_empty() {
        pick.name = Some(name.to_string());
    }

    let mut path: Vec<String> = ancestors
        .iter()
        .map(|a| path_step(a.control_type, &a.name, &a.automation_id))
        .collect();
    path.push(path_step(el.control_type, &el.name, &el.automation_id));
    pick.path = path;

    let mut attrs = Pairs::new();
    if is_rune && !el.automation_id.is_empty() {
        // A Rune element's AutomationId is its element key.
        attrs.set("key", el.automation_id.clone());
    }
    for (k, v) in [
        ("AutomationId", el.automation_id.as_str()),
        ("ClassName", el.class_name.as_str()),
        ("FrameworkId", el.framework_id.as_str()),
        ("LocalizedControlType", el.localized_control_type.as_str()),
        ("HelpText", el.help_text.as_str()),
        ("AccessKey", el.access_key.as_str()),
        ("AcceleratorKey", el.accelerator_key.as_str()),
    ] {
        if !v.trim().is_empty() {
            attrs.set(k, v.trim());
        }
    }
    attrs.set("IsEnabled", yes_no(el.is_enabled));
    attrs.set("IsOffscreen", yes_no(el.is_offscreen));
    attrs.set("IsKeyboardFocusable", yes_no(el.is_keyboard_focusable));
    attrs.set("HasKeyboardFocus", yes_no(el.has_keyboard_focus));
    if !el.patterns.is_empty() {
        attrs.set("Patterns", el.patterns.join(", "));
    }
    pick.attributes = attrs;

    pick.context = Context {
        window_title: Some(ctx.window_title.clone()).filter(|s| !s.is_empty()),
        process: Some(ctx.process.clone()).filter(|s| !s.is_empty()),
        pid: Some(el.pid).filter(|p| *p != 0),
        framework: Some(framework.clone()).filter(|s| !s.is_empty()),
        ..Context::default()
    };

    if framework == "Chrome" {
        pick.notes.push(
            "This is a Chromium accessibility tree (a browser, or an Electron or WebView2 app): it has roles, names and boxes but no CSS and no DOM path. For page content, use the web picker (the extension or picker.js).".to_string(),
        );
    }
    if el.is_offscreen {
        pick.notes
            .push("UI Automation reports this element as off screen; its box may be empty or stale.".to_string());
    }
    if is_rune && el.automation_id.is_empty() {
        pick.notes
            .push("This Rune element reports no AutomationId, so its element key is unknown.".to_string());
    }
    // UI Automation strings come from the app being read: bound them like any other.
    pick.apply_limits();
    pick.refresh_label();
    pick
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button() -> RawElement {
        RawElement {
            control_type: 50000,
            name: "Save".into(),
            automation_id: "1001".into(),
            class_name: "Button".into(),
            framework_id: "Win32".into(),
            localized_control_type: "button".into(),
            is_enabled: true,
            is_keyboard_focusable: true,
            patterns: vec!["Invoke", "LegacyIAccessible"],
            rect: (400, 300, 520, 332),
            pid: 4242,
            ..RawElement::default()
        }
    }

    fn ancestors() -> Vec<RawAncestor> {
        vec![RawAncestor {
            control_type: 50032,
            name: "Fixture".into(),
            automation_id: String::new(),
        }]
    }

    fn ctx() -> RawContext {
        RawContext {
            window_title: "Fixture".into(),
            process: "uia-fixture.exe".into(),
            window_framework: "Win32".into(),
        }
    }

    #[test]
    fn a_win32_button() {
        let p = to_pick(&button(), &ancestors(), &ctx());
        assert_eq!(p.source, Source::Windows);
        assert_eq!(p.label, "Button \"Save\"");
        assert_eq!(p.path, ["Window \"Fixture\"", "Button \"Save\" #1001"]);
        assert_eq!(p.attributes.get("AutomationId"), Some("1001"));
        assert_eq!(p.attributes.get("key"), None);
        assert_eq!(p.attributes.get("Patterns"), Some("Invoke, LegacyIAccessible"));
        assert_eq!(
            (p.rect.left, p.rect.top, p.rect.width, p.rect.height),
            (400.0, 300.0, 120.0, 32.0)
        );
        assert_eq!(p.rect.space, Space::Screen);
        assert_eq!(p.context.process.as_deref(), Some("uia-fixture.exe"));
        assert_eq!(p.context.pid, Some(4242));
        assert!(p.styles.is_empty());
        assert!(p.notes.is_empty());
    }

    #[test]
    fn a_rune_element_carries_its_key() {
        let mut el = button();
        el.framework_id = RUNE_FRAMEWORK.into();
        el.automation_id = "toolbar.run-all".into();
        let p = to_pick(&el, &ancestors(), &ctx());
        assert_eq!(p.source, Source::Rune);
        assert_eq!(p.attributes.0[0], ("key".to_string(), "toolbar.run-all".to_string()));
        assert_eq!(p.context.framework.as_deref(), Some("Rune"));
    }

    #[test]
    fn the_window_framework_fills_in() {
        let mut el = button();
        el.framework_id.clear();
        let mut c = ctx();
        c.window_framework = RUNE_FRAMEWORK.into();
        let p = to_pick(&el, &ancestors(), &c);
        assert_eq!(p.source, Source::Rune);
        assert_eq!(p.attributes.get("FrameworkId"), None);
    }

    #[test]
    fn chromium_content_says_what_it_lacks() {
        let mut el = button();
        el.framework_id = "Chrome".into();
        let p = to_pick(&el, &ancestors(), &ctx());
        assert!(p.notes[0].contains("no CSS and no DOM path"));
    }

    #[test]
    fn long_strings_from_the_app_are_bounded() {
        let mut el = button();
        el.name = "n".repeat(5000);
        el.help_text = "h".repeat(5000);
        let p = to_pick(&el, &ancestors(), &ctx());
        assert_eq!(p.name.as_ref().unwrap().chars().count(), 200);
        assert_eq!(p.attributes.get("HelpText").unwrap().chars().count(), 1000);
        assert!(p.notes.last().unwrap().starts_with("Cut to fit"));
        assert!(element_picker_core::Pick::from_json(&p.to_json()).is_ok());
    }

    #[test]
    fn path_steps_leave_out_empty_parts() {
        assert_eq!(path_step(50033, "", ""), "Pane");
        assert_eq!(path_step(50020, "  Status:\n ready ", ""), "Text \"Status: ready\"");
        let long = "x".repeat(50);
        assert_eq!(
            path_step(50000, &long, "a"),
            format!("Button \"{}…\" #a", "x".repeat(39))
        );
    }
}
