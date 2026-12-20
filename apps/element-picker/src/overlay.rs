//! The highlight drawn while picking: a click-through, topmost window that
//! never takes focus, sized to the element plus its label. It is colour
//! keyed: everything but the frame and the label is see-through.

use std::cell::RefCell;
use std::rc::Rc;

use element_picker_uia::desktop::{
    Color, Font, Handler, Msg, Window, WindowSpec, create_window, cursor_pos, dpi_at, style, text_size, work_area_near,
};

use crate::theme::Theme;

const KEY: Color = Color(255, 0, 255);
const BORDER: i32 = 2;
const PAD: i32 = 3;

#[derive(Default)]
pub struct View {
    /// The element: left, top, right, bottom (screen pixels).
    rect: (i32, i32, i32, i32),
    label: String,
    /// Window origin on screen.
    origin: (i32, i32),
    /// Label position and size, window coordinates.
    label_box: (i32, i32, i32, i32),
    font_px: i32,
    theme: Option<Theme>,
}

struct OverlayHandler {
    view: Rc<RefCell<View>>,
}

impl Handler for OverlayHandler {
    fn message(&mut self, _window: Window, msg: Msg) -> Option<isize> {
        match msg {
            // The overlay sizes itself in physical pixels for the monitor the
            // element is on; it must not be rescaled when it crosses monitors.
            Msg::DpiChanged { .. } => Some(0),
            Msg::Paint(p) => {
                let (w, h) = (p.width(), p.height());
                p.fill(0, 0, w, h, KEY);
                let Ok(v) = self.view.try_borrow() else { return Some(0) };
                let Some(theme) = v.theme else { return Some(0) };
                let (l, t, r, b) = v.rect;
                let (ox, oy) = v.origin;
                p.frame(
                    l - ox - PAD,
                    t - oy - PAD,
                    r - l + 2 * PAD,
                    b - t + 2 * PAD,
                    BORDER,
                    theme.accent,
                );
                let (lx, ly, lw, lh) = v.label_box;
                p.round((lx, ly, lw, lh), 4, theme.accent, None);
                let font = Font {
                    px: v.font_px,
                    weight: 600,
                    mono: true,
                    crisp: false,
                };
                p.text(
                    lx + v.font_px / 2,
                    ly + (lh - v.font_px) / 2 - 1,
                    &v.label,
                    font,
                    theme.accent_ink,
                );
                Some(0)
            }
            _ => None,
        }
    }
}

pub struct Overlay {
    pub window: Window,
    view: Rc<RefCell<View>>,
    shown: bool,
}

impl Overlay {
    pub fn create() -> Result<Overlay, String> {
        let view = Rc::new(RefCell::new(View::default()));
        let spec = WindowSpec {
            title: "element-picker highlight",
            style: style::POPUP,
            ex_style: style::EX_TOPMOST
                | style::EX_TOOLWINDOW
                | style::EX_LAYERED
                | style::EX_TRANSPARENT
                | style::EX_NOACTIVATE,
            x: cursor_pos().0,
            y: cursor_pos().1,
            w: 1,
            h: 1,
        };
        let window = create_window(&spec, Box::new(OverlayHandler { view: view.clone() }))?;
        window.set_color_key(KEY, 255);
        Ok(Overlay {
            window,
            view,
            shown: false,
        })
    }

    /// Moves the highlight to an element. `dims` adds its size to the label.
    pub fn show(&mut self, rect: (i32, i32, i32, i32), label: &str, theme: Theme) {
        let (l, t, r, b) = rect;
        let dpi_scale = dpi_at((l + r) / 2, (t + b) / 2) as f32 / 96.0;
        let font_px = (12.0 * dpi_scale).round() as i32;
        let text = format!("{label}  {} × {}", r - l, b - t);
        let font = Font {
            px: font_px,
            weight: 600,
            mono: true,
            crisp: false,
        };
        let lw = text_size(&text, font).0 + font_px;
        let lh = font_px + (8.0 * dpi_scale) as i32;
        let work = work_area_near((l + r) / 2, (t + b) / 2);
        let above = t - PAD - lh - 2;
        let (label_x, label_y) = if above >= work.1 {
            (l - PAD, above)
        } else {
            (l - PAD + BORDER, t - PAD + BORDER)
        };
        let label_x = label_x.min(work.2 - lw).max(work.0);
        let x0 = (l - PAD).min(label_x);
        let y0 = (t - PAD).min(label_y);
        let x1 = (r + PAD).max(label_x + lw);
        let y1 = (b + PAD).max(label_y + lh);
        {
            let mut v = self.view.borrow_mut();
            v.rect = rect;
            v.label = text;
            v.origin = (x0, y0);
            v.label_box = (label_x - x0, label_y - y0, lw, lh);
            v.font_px = font_px;
            v.theme = Some(theme);
        }
        self.window.place(x0, y0, x1 - x0, y1 - y0, true);
        if std::env::var_os("ELEMENT_PICKER_DEBUG").is_some() {
            eprintln!(
                "overlay: element {rect:?}, label {lw}x{lh} at {label_x},{label_y}, asked {x0},{y0} {}x{}, got {:?}",
                x1 - x0,
                y1 - y0,
                self.window.rect()
            );
        }
        if !self.shown {
            self.window.show_no_activate();
            self.shown = true;
        }
        self.window.invalidate();
    }

    pub fn hide(&mut self) {
        self.window.hide();
        self.shown = false;
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.window.destroy();
    }
}
