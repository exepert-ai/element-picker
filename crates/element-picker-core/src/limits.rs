//! The record's own size limits, the same in `picker.js` (`applyLimits`).
//! A pick never carries more than this, whatever the page or the app holds;
//! when anything had to be cut, a note says which limits were applied.

use crate::Pick;
use crate::markdown::cut;

/// Name, text, page title and window title.
pub const NAME_LIMIT: usize = 200;
pub const ATTRIBUTE_NAME_LIMIT: usize = 200;
pub const ATTRIBUTE_VALUE_LIMIT: usize = 1000;
pub const MAX_ATTRIBUTES: usize = 64;
pub const STYLE_VALUE_LIMIT: usize = 1000;
pub const PATH_STEP_LIMIT: usize = 200;
pub const MAX_PATH_STEPS: usize = 64;
pub const URL_LIMIT: usize = 2000;
pub const HTML_LIMIT: usize = crate::markdown::HTML_LIMIT;
pub const NOTE_LIMIT: usize = 400;
pub const MAX_NOTES: usize = 16;
pub const COMPONENT_NAME_LIMIT: usize = 200;
pub const COMPONENT_FILE_LIMIT: usize = 500;

fn fit(s: &mut String, limit: usize) -> bool {
    if s.chars().count() > limit {
        *s = cut(s, limit);
        true
    } else {
        false
    }
}

fn fit_opt(s: &mut Option<String>, limit: usize) -> bool {
    s.as_mut().is_some_and(|s| fit(s, limit))
}

impl Pick {
    /// Cuts the record to its limits and, when anything was cut, adds a note
    /// naming the limits applied. Returns whether anything was cut.
    pub fn apply_limits(&mut self) -> bool {
        let mut applied: Vec<String> = Vec::new();
        let mut hit = |cond: bool, what: String| {
            if cond && !applied.contains(&what) {
                applied.push(what);
            }
        };
        let mut c = false;
        for f in [&mut self.name, &mut self.text] {
            c |= fit_opt(f, NAME_LIMIT);
        }
        c |= fit_opt(&mut self.context.title, NAME_LIMIT);
        c |= fit_opt(&mut self.context.window_title, NAME_LIMIT);
        hit(c, format!("name/text/title {NAME_LIMIT}"));

        // Attributes past the limit are left out first; only those kept count.
        let many = self.attributes.0.len() > MAX_ATTRIBUTES;
        self.attributes.0.truncate(MAX_ATTRIBUTES);
        let mut over_name = false;
        let mut over_value = false;
        for (k, v) in self.attributes.0.iter_mut() {
            over_name |= fit(k, ATTRIBUTE_NAME_LIMIT);
            over_value |= fit(v, ATTRIBUTE_VALUE_LIMIT);
        }
        hit(over_name, format!("attribute name {ATTRIBUTE_NAME_LIMIT}"));
        hit(over_value, format!("attribute value {ATTRIBUTE_VALUE_LIMIT}"));
        hit(many, format!("{MAX_ATTRIBUTES} attributes"));

        let mut over_style = false;
        for (_, v) in self.styles.0.iter_mut() {
            over_style |= fit(v, STYLE_VALUE_LIMIT);
        }
        hit(over_style, format!("style value {STYLE_VALUE_LIMIT}"));

        let mut over_step = false;
        for step in self.path.iter_mut() {
            over_step |= fit(step, PATH_STEP_LIMIT);
        }
        hit(over_step, format!("path step {PATH_STEP_LIMIT}"));
        if self.path.len() > MAX_PATH_STEPS {
            // Keep the steps nearest the element.
            let keep = self.path.split_off(self.path.len() - (MAX_PATH_STEPS - 1));
            self.path = std::iter::once("…".to_string()).chain(keep).collect();
            hit(true, format!("{MAX_PATH_STEPS} path steps"));
        }

        let c = fit_opt(&mut self.context.url, URL_LIMIT) | fit_opt(&mut self.context.frame_url, URL_LIMIT);
        hit(c, format!("URL {URL_LIMIT}"));
        hit(fit_opt(&mut self.html, HTML_LIMIT), format!("HTML {HTML_LIMIT}"));
        if let Some(comp) = self.component.as_mut() {
            let c = fit(&mut comp.framework, COMPONENT_NAME_LIMIT) | fit_opt(&mut comp.name, COMPONENT_NAME_LIMIT);
            hit(c, format!("component name {COMPONENT_NAME_LIMIT}"));
            hit(
                fit_opt(&mut comp.file, COMPONENT_FILE_LIMIT),
                format!("component file {COMPONENT_FILE_LIMIT}"),
            );
        }
        let mut over_note = false;
        for n in self.notes.iter_mut() {
            over_note |= fit(n, NOTE_LIMIT);
        }
        hit(over_note, format!("note {NOTE_LIMIT}"));
        hit(self.notes.len() > MAX_NOTES, format!("{MAX_NOTES} notes"));
        if applied.is_empty() {
            return false;
        }
        // Room for the note that says what was cut.
        self.notes.truncate(MAX_NOTES - 1);
        self.notes.push(format!(
            "Cut to fit the record's limits (characters, or items): {}.",
            applied.join(", ")
        ));
        true
    }
}
