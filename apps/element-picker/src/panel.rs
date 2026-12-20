//! The panel shown after a pick: the label as a tag, the sections ELEMENT,
//! PATH, ATTRIBUTES, POSITION & SIZE and CONTEXT, copy buttons for the
//! Markdown and the JSON, and the last ten picks.

use std::cell::RefCell;
use std::rc::Rc;

use element_picker_core::{Pick, Source, Space};
use element_picker_uia::desktop::{
    Color, Font, Handler, Msg, Painter, Window, WindowSpec, create_window, quit, set_clipboard_text, style,
    work_area_near,
};

use crate::theme::{self, Theme};

pub const MAX_ENTRIES: usize = 10;
const VK_ESCAPE: u32 = 0x1B;

pub struct Entry {
    pub pick: Pick,
    /// Local time of the pick, hh:mm:ss.
    pub time: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    CopyMarkdown,
    CopyJson,
    Select(usize),
}

pub struct State {
    /// Newest first.
    pub entries: Vec<Entry>,
    pub selected: usize,
    pub status: String,
    pub theme: Theme,
    pub theme_setting: String,
    pub hotkey: String,
    /// Closing the panel ends the program (`element-picker at … --panel`).
    pub close_quits: bool,
    /// Seconds a pick runs before it stops by itself.
    pub timeout_s: u32,
    /// Copies may enter the Windows clipboard history.
    pub clipboard_history: bool,
    hover: Option<Hit>,
    scroll: i32,
    content_h: i32,
    view_h: i32,
    regions: Vec<((i32, i32, i32, i32), Hit)>,
}

impl State {
    pub fn new(theme_setting: &str, hotkey: &str) -> State {
        State {
            entries: Vec::new(),
            selected: 0,
            status: String::new(),
            theme: theme::resolve(theme_setting),
            theme_setting: theme_setting.to_string(),
            hotkey: hotkey.to_string(),
            close_quits: false,
            timeout_s: crate::cli::DEFAULT_TIMEOUT_S,
            clipboard_history: false,
            hover: None,
            scroll: 0,
            content_h: 0,
            view_h: 0,
            regions: Vec::new(),
        }
    }

    pub fn push(&mut self, pick: Pick, time: String) {
        self.entries.insert(0, Entry { pick, time });
        self.entries.truncate(MAX_ENTRIES);
        self.selected = 0;
        self.scroll = 0;
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.regions
            .iter()
            .rev()
            .find(|((l, t, w, h), _)| x >= *l && x < l + w && y >= *t && y < t + h)
            .map(|(_, hit)| *hit)
    }
}

struct PanelHandler {
    state: Rc<RefCell<State>>,
}

fn source_text(s: Source) -> &'static str {
    match s {
        Source::Web => "web page",
        Source::Windows => "Windows app (UI Automation)",
        Source::Rune => "Rune app (UI Automation)",
    }
}

impl Handler for PanelHandler {
    fn message(&mut self, window: Window, msg: Msg) -> Option<isize> {
        match msg {
            Msg::Paint(p) => {
                if let Ok(mut s) = self.state.try_borrow_mut() {
                    paint(&mut s, p, window.dpi());
                }
                Some(0)
            }
            Msg::MouseMove { x, y } => {
                let mut s = self.state.try_borrow_mut().ok()?;
                let hit = s.hit(x, y);
                if hit != s.hover {
                    s.hover = hit;
                    window.invalidate();
                }
                window.track_mouse_leave();
                Some(0)
            }
            Msg::MouseLeave => {
                let mut s = self.state.try_borrow_mut().ok()?;
                if s.hover.take().is_some() {
                    window.invalidate();
                }
                Some(0)
            }
            Msg::LeftDown { x, y } => {
                let mut s = self.state.try_borrow_mut().ok()?;
                match s.hit(x, y) {
                    Some(Hit::CopyMarkdown) | Some(Hit::CopyJson) if !s.entries.is_empty() => {
                        let json = s.hit(x, y) == Some(Hit::CopyJson);
                        let pick = &s.entries[s.selected].pick;
                        let text = if json { pick.to_json() } else { pick.to_markdown() };
                        let what = if json { "JSON" } else { "Markdown" };
                        s.status = if set_clipboard_text(window, &text, s.clipboard_history) {
                            format!("{what} copied to the clipboard")
                        } else {
                            "The clipboard is busy; try again".to_string()
                        };
                    }
                    Some(Hit::Select(i)) if i < s.entries.len() => {
                        s.selected = i;
                        s.scroll = 0;
                        s.status = format!("Showing the pick from {}", s.entries[i].time);
                    }
                    _ => return Some(0),
                }
                window.invalidate();
                Some(0)
            }
            Msg::Wheel(delta) => {
                let mut s = self.state.try_borrow_mut().ok()?;
                let step = (48 * window.dpi() / 96) as i32;
                let max = (s.content_h - s.view_h).max(0);
                s.scroll = (s.scroll - delta * step / 120).clamp(0, max);
                window.invalidate();
                Some(0)
            }
            Msg::Key(VK_ESCAPE) | Msg::Close => {
                let quits = self.state.try_borrow().map(|s| s.close_quits).unwrap_or(false);
                if quits {
                    window.destroy();
                    quit(0);
                } else {
                    window.hide();
                }
                Some(0)
            }
            Msg::Size { .. } => {
                window.invalidate();
                None
            }
            Msg::DpiChanged {
                suggested: (l, t, r, b),
                ..
            } => {
                window.place(l, t, r - l, b - t, false);
                window.invalidate();
                Some(0)
            }
            Msg::SettingChange => {
                let mut s = self.state.try_borrow_mut().ok()?;
                s.theme = theme::resolve(&s.theme_setting.clone());
                window.set_dark_title_bar(s.theme.dark);
                window.invalidate();
                None
            }
            _ => None,
        }
    }
}

struct Layout {
    s: f32,
    pad: i32,
    width: i32,
}

impl Layout {
    fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
}

fn section(p: &mut Painter, l: &Layout, t: &Theme, y: &mut i32, title: &str) {
    *y += l.px(10.0);
    p.text(l.pad, *y, title, Font::ui_bold(l.px(11.0)), t.muted);
    *y += l.px(18.0);
}

fn row(p: &mut Painter, l: &Layout, t: &Theme, y: &mut i32, key: &str, value: &str) {
    let font = Font::mono(l.px(12.0));
    let key_w = l.px(132.0);
    let key = p.fit(key, font, key_w - l.px(8.0));
    p.text(l.pad, *y, &key, font, t.muted);
    let avail = l.width - l.pad * 2 - key_w;
    let lines = p.wrap(value, font, avail);
    for (i, line) in lines.iter().take(4).enumerate() {
        let text = if i == 3 && lines.len() > 4 {
            p.fit(&format!("{line}…"), font, avail)
        } else {
            line.clone()
        };
        p.text(l.pad + key_w, *y, &text, font, t.ink);
        *y += l.px(17.0);
    }
    if lines.is_empty() {
        *y += l.px(17.0);
    }
}

/// Wrapped text at `x`, `width` wide, from `*y` down.
fn paragraph(
    p: &mut Painter,
    l: &Layout,
    (color, font): (Color, Font),
    y: &mut i32,
    (x, width): (i32, i32),
    text: &str,
) {
    for line in p.wrap(text, font, width) {
        p.text(x, *y, &line, font, color);
        *y += l.px(17.0);
    }
}

fn paint(s: &mut State, p: &mut Painter, dpi: u32) {
    let t = s.theme;
    let l = Layout {
        s: dpi as f32 / 96.0,
        pad: (16.0 * dpi as f32 / 96.0) as i32,
        width: p.width(),
    };
    let (w, h) = (p.width(), p.height());
    let header_h = l.px(76.0);
    s.view_h = h - header_h;
    s.regions.clear();
    p.fill(0, 0, w, h, t.bg);

    // The scrolled content.
    let mut y = header_h + l.px(4.0) - s.scroll;
    let ui = Font::ui(l.px(13.0));
    if s.entries.is_empty() {
        y += l.px(12.0);
        p.text(l.pad, y, "No picks yet.", Font::ui_bold(l.px(14.0)), t.ink);
        y += l.px(26.0);
        let text = format!(
            "Press {} and point at any control: a frame and a tag follow the pointer. Click to pick it; the click does not reach the app. Esc or a right click cancels, and picking stops by itself after {} seconds. Apps running as administrator are out of reach (Windows shows element-picker neither their clicks nor their controls) unless element-picker runs as administrator too.",
            s.hotkey, s.timeout_s
        );
        paragraph(p, &l, (t.muted, ui), &mut y, (l.pad, w - 2 * l.pad), &text);
    } else {
        let pick = s.entries[s.selected].pick.clone();
        section(p, &l, &t, &mut y, "ELEMENT");
        let kind = if pick.source == Source::Web {
            "tag"
        } else {
            "control type"
        };
        row(p, &l, &t, &mut y, kind, &pick.element);
        if let Some(name) = &pick.name {
            row(p, &l, &t, &mut y, "name", name);
        }
        if let Some(role) = &pick.role {
            row(p, &l, &t, &mut y, "role", role);
        }
        row(p, &l, &t, &mut y, "source", source_text(pick.source));

        section(p, &l, &t, &mut y, "PATH");
        let mono = Font::mono(l.px(12.0));
        for (i, step) in pick.path.iter().enumerate() {
            let indent = l.px(10.0) * (i.min(8) as i32);
            let prefix = if i == 0 { "" } else { "› " };
            let x = l.pad + indent;
            let lines = p.wrap(&format!("{prefix}{step}"), mono, w - x - l.pad);
            for line in lines {
                let color = if i + 1 == pick.path.len() { t.ink } else { t.muted };
                p.text(x, y, &line, mono, color);
                y += l.px(17.0);
            }
        }

        section(p, &l, &t, &mut y, "ATTRIBUTES");
        if pick.attributes.is_empty() {
            row(p, &l, &t, &mut y, "none", "");
        }
        for (k, v) in pick.attributes.iter() {
            row(p, &l, &t, &mut y, k, v);
        }

        if !pick.styles.is_empty() {
            section(p, &l, &t, &mut y, "COMPUTED STYLES");
            for (k, v) in pick.styles.iter() {
                row(p, &l, &t, &mut y, k, v);
            }
        }

        section(p, &l, &t, &mut y, "POSITION & SIZE");
        let unit = if pick.rect.space == Space::Screen {
            "px (physical, screen)"
        } else {
            "px (CSS, viewport)"
        };
        for (k, v) in [
            ("top", pick.rect.top),
            ("left", pick.rect.left),
            ("width", pick.rect.width),
            ("height", pick.rect.height),
        ] {
            row(p, &l, &t, &mut y, k, &format!("{v} {unit}"));
        }

        section(p, &l, &t, &mut y, "CONTEXT");
        if let Some(v) = &pick.context.window_title {
            row(p, &l, &t, &mut y, "window", v);
        }
        if let Some(v) = &pick.context.title {
            row(p, &l, &t, &mut y, "page title", v);
        }
        if let Some(v) = &pick.context.url {
            row(p, &l, &t, &mut y, "url", v);
        }
        if let Some(v) = &pick.context.process {
            let text = match pick.context.pid {
                Some(pid) => format!("{v} (pid {pid})"),
                None => v.clone(),
            };
            row(p, &l, &t, &mut y, "process", &text);
        }
        if let Some(v) = &pick.context.framework {
            row(p, &l, &t, &mut y, "framework", v);
        }
        row(p, &l, &t, &mut y, "picked at", &pick.picked_at);

        // What a native pick does not contain, said every time.
        if pick.source != Source::Web {
            y += l.px(12.0);
            let text = "A native pick has no CSS and no DOM path: UI Automation reports the control type, name, ids, state and box. For a web page, use the browser extension or picker.js.";
            let box_w = w - 2 * l.pad;
            let lines = p.wrap(text, ui, box_w - l.px(20.0)).len() as i32;
            let box_h = lines * l.px(17.0) + l.px(16.0);
            p.round((l.pad, y, box_w, box_h), l.px(6.0), t.surface, Some(t.line));
            let mut ty = y + l.px(8.0);
            paragraph(
                p,
                &l,
                (t.muted, ui),
                &mut ty,
                (l.pad + l.px(10.0), box_w - l.px(20.0)),
                text,
            );
            y += box_h;
        }
        if !pick.notes.is_empty() {
            section(p, &l, &t, &mut y, "NOTES");
            for note in &pick.notes {
                paragraph(p, &l, (t.warn, ui), &mut y, (l.pad, w - 2 * l.pad), note);
            }
        }

        section(p, &l, &t, &mut y, "LAST PICKS");
        let row_h = l.px(26.0);
        for (i, e) in s.entries.iter().enumerate() {
            let selected = i == s.selected;
            let hovered = s.hover == Some(Hit::Select(i));
            let rect = (l.pad - l.px(6.0), y, w - 2 * l.pad + l.px(12.0), row_h);
            if selected || hovered {
                p.round(rect, l.px(5.0), t.hover, None);
            }
            if selected {
                p.fill(rect.0, y + l.px(5.0), l.px(3.0), row_h - l.px(10.0), t.accent);
            }
            let time_w = p.measure(&e.time, Font::mono(l.px(11.5))).0;
            let label = p.fit(&e.pick.label, ui, w - 2 * l.pad - time_w - l.px(16.0));
            p.text(
                l.pad + l.px(4.0),
                y + l.px(4.0),
                &label,
                ui,
                if selected { t.ink } else { t.muted },
            );
            p.text(
                w - l.pad - time_w,
                y + l.px(6.0),
                &e.time,
                Font::mono(l.px(11.5)),
                t.muted,
            );
            if rect.1 + rect.3 > header_h {
                s.regions.push((rect, Hit::Select(i)));
            }
            y += row_h;
        }
        y += l.px(10.0);
        let hint = format!(
            "{} picks again. Esc or a right click cancels a pick. Apps running as administrator are out of reach unless element-picker runs as administrator too.",
            s.hotkey
        );
        paragraph(
            p,
            &l,
            (t.muted, Font::ui(l.px(12.0))),
            &mut y,
            (l.pad, w - 2 * l.pad),
            &hint,
        );
    }
    y += l.px(12.0);
    s.content_h = y + s.scroll - header_h;

    // A thin scrollbar of our own when the content is taller than the view.
    if s.content_h > s.view_h && s.view_h > 0 {
        let track_h = s.view_h - l.px(8.0);
        let thumb_h = (track_h * s.view_h / s.content_h).max(l.px(24.0));
        let max_scroll = (s.content_h - s.view_h).max(1);
        let thumb_y = header_h + l.px(4.0) + (track_h - thumb_h) * s.scroll / max_scroll;
        p.round((w - l.px(7.0), thumb_y, l.px(4.0), thumb_h), l.px(2.0), t.line, None);
    }

    // The header, drawn over the scrolled content.
    p.fill(0, 0, w, header_h, t.bg);
    p.fill(0, header_h - 1, w, 1, t.line);
    let btn = l.px(30.0);
    let gap = l.px(6.0);
    let bx_json = w - l.pad - btn;
    let bx_md = bx_json - gap - btn;
    let chip_font = Font {
        px: l.px(13.0),
        weight: 600,
        mono: true,
        crisp: false,
    };
    let label = s
        .entries
        .get(s.selected)
        .map(|e| e.pick.label.clone())
        .unwrap_or_else(|| "element-picker".into());
    let label = p.fit(&label, chip_font, bx_md - l.pad - l.px(30.0));
    let chip_w = p.measure(&label, chip_font).0 + l.px(20.0);
    let chip_y = l.px(12.0);
    p.round((l.pad, chip_y, chip_w, l.px(28.0)), l.px(6.0), t.accent, None);
    p.text(l.pad + l.px(10.0), chip_y + l.px(6.0), &label, chip_font, t.accent_ink);
    let status = if s.status.is_empty() {
        if s.entries.is_empty() {
            format!("{} starts a pick", s.hotkey)
        } else {
            String::new()
        }
    } else {
        s.status.clone()
    };
    let status = p.fit(&status, Font::ui(l.px(12.0)), w - 2 * l.pad);
    p.text(l.pad, l.px(48.0), &status, Font::ui(l.px(12.0)), t.muted);

    let enabled = !s.entries.is_empty();
    for (x, hit, glyph, tip) in [
        (
            bx_md,
            Hit::CopyMarkdown,
            "M↓",
            "Copy Markdown (for an AI agent's prompt)",
        ),
        (bx_json, Hit::CopyJson, "{ }", "Copy JSON"),
    ] {
        let hovered = s.hover == Some(hit);
        let fill = if hovered && enabled { t.hover } else { t.surface };
        p.round((x, chip_y - l.px(1.0), btn, btn), l.px(6.0), fill, Some(t.line));
        let gf = Font {
            px: l.px(12.0),
            weight: 600,
            mono: true,
            crisp: false,
        };
        let gw = p.measure(glyph, gf).0;
        p.text(
            x + (btn - gw) / 2,
            chip_y + l.px(6.0),
            glyph,
            gf,
            if enabled { t.ink } else { t.muted },
        );
        s.regions.push(((x, chip_y - l.px(1.0), btn, btn), hit));
        if hovered {
            let tf = Font::ui(l.px(12.0));
            let tw = p.measure(tip, tf).0 + l.px(16.0);
            let tx = (x + btn - tw).max(l.px(4.0));
            let ty = chip_y + btn + l.px(4.0);
            p.round((tx, ty, tw, l.px(24.0)), l.px(5.0), t.surface, Some(t.line));
            p.text(tx + l.px(8.0), ty + l.px(4.0), tip, tf, t.ink);
        }
    }
}

/// Creates the panel window (hidden) for `state`.
pub fn create(state: Rc<RefCell<State>>) -> Result<Window, String> {
    let spec = WindowSpec {
        title: "element-picker",
        style: style::CAPTION | style::SYSMENU | style::MINIMIZEBOX | style::THICKFRAME,
        ex_style: 0,
        x: 0,
        y: 0,
        w: 100,
        h: 100,
    };
    let dark = state.borrow().theme.dark;
    let window = create_window(&spec, Box::new(PanelHandler { state }))?;
    window.set_dark_title_bar(dark);
    Ok(window)
}

/// Shows the panel near a screen point, without taking focus.
pub fn show_near(window: Window, x: i32, y: i32) {
    let (l, t, r, b) = work_area_near(x, y);
    let s = window.dpi() as f32 / 96.0;
    let w = ((480.0 * s) as i32).min(r - l);
    let h = ((720.0 * s) as i32).min(b - t);
    let margin = (16.0 * s) as i32;
    if !window.is_visible() {
        window.place(r - w - margin, b - h - margin, w, h, false);
    }
    window.show_no_activate();
    window.raise_no_activate();
    window.invalidate();
}
