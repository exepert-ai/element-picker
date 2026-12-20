//! The `Pick` record: one format for a picked UI element, whether it came
//! from a web page (`js/picker.js`), a Windows control (UI Automation) or an
//! app built with the Rune framework.
//!
//! A pick renders three ways: [`Pick::to_json`] (the record itself, the same
//! JSON the page script returns), [`Pick::to_markdown`] (a compact block to
//! paste into an AI coding agent's prompt) and [`Pick::label`] (the short tag
//! shown to people, such as `<button>` or `Button "Save"`).
//!
//! `js/picker.js` builds the same record and renders the same Markdown; the
//! golden files in `tests/golden/` are checked by both.

#![forbid(unsafe_code)]

pub mod limits;
mod markdown;
mod num;
mod pairs;
mod time;

pub use markdown::{HTML_LIMIT, VALUE_LIMIT};
pub use pairs::Pairs;
pub use time::{rfc3339_from_unix, rfc3339_now};

use serde::{Deserialize, Serialize};

/// The version of the record's layout, written as `"version"`.
pub const FORMAT_VERSION: u32 = 1;

/// Where a pick came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A DOM element of a web page, picked by `picker.js`.
    Web,
    /// A Windows control, read through UI Automation.
    Windows,
    /// A UI Automation element of an app built with the Rune framework
    /// (FrameworkId "Rune"); its element key is `attributes.key`.
    Rune,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Web => "web",
            Source::Windows => "windows",
            Source::Rune => "rune",
        }
    }
}

/// Which coordinates a [`Rect`] is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Space {
    /// CSS pixels, relative to the top-level page's viewport.
    Viewport,
    /// Physical screen pixels (virtual desktop), as UI Automation reports them.
    Screen,
}

/// The element's bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    #[serde(serialize_with = "num::whole")]
    pub top: f64,
    #[serde(serialize_with = "num::whole")]
    pub left: f64,
    #[serde(serialize_with = "num::whole")]
    pub width: f64,
    #[serde(serialize_with = "num::whole")]
    pub height: f64,
    pub space: Space,
}

/// Where the element lives: the page, or the window and its process.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    /// The page's URL (web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The page's title (web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The URL of the same-origin frame the element is in, when not the top page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_url: Option<String>,
    /// The page's viewport in CSS pixels (web).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Size>,
    /// CSS pixels to device pixels (web).
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "num::whole_opt")]
    pub device_pixel_ratio: Option<f64>,
    /// The title of the top-level window (Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_title: Option<String>,
    /// The executable's file name, such as `notepad.exe` (Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    /// The process id (Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The UI framework: UI Automation's FrameworkId (Win32, WPF, WinForm,
    /// XAML, DirectUI, Chrome, Rune…), or the page's front-end framework when
    /// a development build shows it (react, vue, svelte).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
}

/// A width and height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    #[serde(serialize_with = "num::whole")]
    pub width: f64,
    #[serde(serialize_with = "num::whole")]
    pub height: f64,
}

/// The front-end component that rendered the element, when a development
/// build exposes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// `react`, `vue` or `svelte`.
    pub framework: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The source file, as the build reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

/// One picked element. See `schema/pick.schema.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    /// Always [`FORMAT_VERSION`]; any other value is refused when reading.
    #[serde(deserialize_with = "version_one")]
    pub version: u32,
    pub source: Source,
    /// The tag name (web, lower case) or the control type (Windows, such as `Button`).
    pub element: String,
    /// The accessible name (web: computed from ARIA, labels and text;
    /// Windows: UI Automation's Name), trimmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The ARIA role, explicit or implied (web only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The visible text, whitespace collapsed and trimmed (web only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The short tag shown to people: `<button>` or `Button "Save"`.
    pub label: String,
    /// The chain from the root to the element. Web: one CSS selector step per
    /// element, with `#shadow-root` and `#document` where the chain enters a
    /// shadow root or a frame. Windows: one `ControlType "Name" #AutomationId`
    /// step per ancestor, from the top-level window down.
    pub path: Vec<String>,
    /// Attributes in document order (web), or UI Automation properties (Windows).
    pub attributes: Pairs,
    /// Computed styles, in the documented order (web only; empty for native picks).
    pub styles: Pairs,
    pub rect: Rect,
    pub context: Context,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<Component>,
    /// The element's outerHTML, trimmed to [`HTML_LIMIT`] characters (web only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Things the picker could not see, such as a cross-origin frame or a
    /// closed shadow root.
    pub notes: Vec<String>,
    /// When the pick was made, RFC 3339 in UTC.
    pub picked_at: String,
}

impl Pick {
    /// A pick with only the required parts; fill in the rest and call
    /// [`Pick::refresh_label`] when `element` or `name` change.
    pub fn new(source: Source, element: impl Into<String>, rect: Rect) -> Self {
        let mut pick = Pick {
            version: FORMAT_VERSION,
            source,
            element: element.into(),
            name: None,
            role: None,
            text: None,
            label: String::new(),
            path: Vec::new(),
            attributes: Pairs::new(),
            styles: Pairs::new(),
            rect,
            context: Context::default(),
            component: None,
            html: None,
            notes: Vec::new(),
            picked_at: rfc3339_now(),
        };
        pick.refresh_label();
        pick
    }

    /// The short tag shown to people: `<button>` for a web element,
    /// `Button "Save"` for a Windows or Rune control (`Button` when it has no
    /// name). Names longer than 40 characters are cut and end with `…`.
    pub fn label(&self) -> String {
        make_label(self.source, &self.element, self.name.as_deref())
    }

    /// Sets the `label` field from the other fields.
    pub fn refresh_label(&mut self) {
        self.label = self.label();
    }

    /// The record as pretty JSON (two-space indents), the same fields and
    /// order as `picker.js` writes.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a Pick always serializes")
    }

    /// The record as one line of JSON.
    pub fn to_json_compact(&self) -> String {
        serde_json::to_string(self).expect("a Pick always serializes")
    }

    /// Reads a record written by [`Pick::to_json`] or `picker.js`. Refuses
    /// one that is over the record's [`limits`] (the schema's maxLength,
    /// maxItems and maxProperties), as a schema validator would.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let pick: Pick = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut cut = pick.clone();
        if cut.apply_limits() {
            return Err(format!(
                "the record is over its limits ({})",
                cut.notes.last().map(String::as_str).unwrap_or("")
            ));
        }
        Ok(pick)
    }

    /// A compact Markdown block meant to be pasted into an AI agent's prompt.
    /// Sections come in a fixed order (ELEMENT, PATH, ATTRIBUTES, COMPUTED
    /// STYLES, POSITION & SIZE, COMPONENT, CONTEXT, HTML, NOTES); values over
    /// [`VALUE_LIMIT`] characters and HTML over [`HTML_LIMIT`] are cut, and the
    /// block says so.
    pub fn to_markdown(&self) -> String {
        markdown::render(self)
    }
}

fn version_one<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = u32::deserialize(d)?;
    if v == FORMAT_VERSION {
        Ok(v)
    } else {
        Err(serde::de::Error::custom(format!(
            "unsupported Pick version {v} (this reader knows {FORMAT_VERSION})"
        )))
    }
}

/// The label rule shared by [`Pick::label`] and `picker.js`.
pub fn make_label(source: Source, element: &str, name: Option<&str>) -> String {
    match source {
        Source::Web => format!("<{element}>"),
        Source::Windows | Source::Rune => match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => format!("{element} \"{}\"", markdown::cut(&markdown::collapse(name), 40)),
            None => element.to_string(),
        },
    }
}
