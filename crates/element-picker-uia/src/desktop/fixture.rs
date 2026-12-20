//! A small window with known Win32 controls, for UI Automation tests and
//! for trying the picker: the `uia-fixture` app and the crate's tests open it.

use super::{Color, Font, Handler, Msg, Window, WindowSpec, create_control, create_window, quit, style};

/// One control of the fixture.
#[derive(Debug, Clone)]
pub struct Control {
    /// A short name: save, remember, status, input, delete.
    pub name: &'static str,
    pub id: u16,
    /// Screen rectangle: left, top, right, bottom (physical pixels).
    pub rect: (i32, i32, i32, i32),
}

/// The open fixture.
pub struct Fixture {
    pub window: Window,
    pub controls: Vec<Control>,
}

impl Fixture {
    pub fn control(&self, name: &str) -> &Control {
        self.controls
            .iter()
            .find(|c| c.name == name)
            .expect("a fixture control")
    }

    /// A message (from any thread) that closes the fixture's message loop.
    pub fn close_from_anywhere(window: Window) {
        window.post(CLOSE, 0, 0);
    }
}

/// The title of the fixture window.
pub const TITLE: &str = "element-picker fixture";
const CLOSE: u32 = 1;
const TIMER_LIFETIME: usize = 1;

struct FixtureHandler;

impl Handler for FixtureHandler {
    fn message(&mut self, window: Window, msg: Msg) -> Option<isize> {
        match msg {
            Msg::Paint(p) => {
                let s = window.dpi() as f32 / 96.0;
                let px = |v: f32| (v * s).round() as i32;
                let (w, h) = (p.width(), p.height());
                p.fill(0, 0, w, h, Color::hex(0xf3f4f6));
                p.text(
                    px(16.0),
                    px(12.0),
                    "Known controls for element-picker's tests",
                    Font::ui_bold(px(15.0)),
                    Color::hex(0x111827),
                );
                Some(0)
            }
            Msg::App { n: CLOSE, .. } | Msg::Timer(TIMER_LIFETIME) | Msg::Close => {
                window.destroy();
                quit(0);
                Some(0)
            }
            _ => None,
        }
    }
}

/// Opens the fixture with its top-left corner at (x, y), topmost and
/// without taking focus. It closes itself after `seconds`. Run the thread's
/// message loop afterwards.
pub fn open(x: i32, y: i32, seconds: u32) -> Result<Fixture, String> {
    let spec = WindowSpec {
        title: TITLE,
        style: style::CAPTION | style::SYSMENU,
        ex_style: style::EX_TOPMOST | style::EX_NOACTIVATE,
        x,
        y,
        w: 100,
        h: 100,
    };
    let window = create_window(&spec, Box::new(FixtureHandler))?;
    let s = window.dpi() as f32 / 96.0;
    let px = |v: f32| (v * s).round() as i32;
    // Outer size for a 440 x 230 client area.
    window.place(x, y, px(456.0), px(270.0), true);
    const BS_PUSHBUTTON: u32 = 0x0;
    const BS_AUTOCHECKBOX: u32 = 0x3;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const ES_AUTOHSCROLL: u32 = 0x80;
    let font = px(15.0);
    type Spec = (
        &'static str,
        u16,
        &'static str,
        &'static str,
        u32,
        (f32, f32, f32, f32),
        bool,
    );
    let specs: [Spec; 5] = [
        (
            "save",
            1001,
            "BUTTON",
            "Save",
            BS_PUSHBUTTON | WS_TABSTOP,
            (16.0, 48.0, 120.0, 34.0),
            true,
        ),
        (
            "remember",
            1002,
            "BUTTON",
            "Remember me",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            (152.0, 52.0, 160.0, 26.0),
            true,
        ),
        (
            "status",
            1003,
            "STATIC",
            "Status: ready",
            0,
            (16.0, 100.0, 200.0, 22.0),
            true,
        ),
        (
            "input",
            1004,
            "EDIT",
            "hello fixture",
            WS_BORDER | ES_AUTOHSCROLL | WS_TABSTOP,
            (16.0, 132.0, 296.0, 28.0),
            true,
        ),
        (
            "delete",
            1005,
            "BUTTON",
            "Delete",
            BS_PUSHBUTTON,
            (16.0, 176.0, 120.0, 34.0),
            false,
        ),
    ];
    let mut controls = Vec::new();
    for (name, id, class, text, st, (cx, cy, cw, ch), enabled) in specs {
        let c = create_control(
            window,
            class,
            text,
            st,
            id,
            (px(cx), px(cy), px(cw), px(ch)),
            font,
            enabled,
        )?;
        controls.push(Control {
            name,
            id,
            rect: c.rect(),
        });
    }
    window.show_no_activate();
    window.set_timer(TIMER_LIFETIME, seconds.max(1) * 1000);
    // The rectangles once the window is in place.
    for c in controls.iter_mut() {
        c.rect = child_rect(window, c.id).unwrap_or(c.rect);
    }
    Ok(Fixture { window, controls })
}

fn child_rect(parent: Window, id: u16) -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetDlgItem, GetWindowRect};
    let mut r = RECT::default();
    // SAFETY: looks up a child of our own window and reads its rectangle into a local.
    unsafe {
        let child = GetDlgItem(Some(parent.hwnd()), id as i32).ok()?;
        GetWindowRect(child, &mut r).ok()?;
    }
    Some((r.left, r.top, r.right, r.bottom))
}
