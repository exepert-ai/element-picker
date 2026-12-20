//! A small, safe layer over the Win32 calls the element-picker app makes:
//! windows and their messages, double-buffered GDI painting, the pointer and
//! keyboard hooks that exist only while a pick is in progress, the global
//! hotkey, the tray icon, the clipboard and a few system queries.
//!
//! Every `unsafe` block is one documented Win32 call (or a short sequence of
//! them) with its arguments checked here, so the app itself forbids unsafe
//! code.

pub mod fixture;
mod hooks;
mod paint;
mod tray;

pub use hooks::{HookEvent, PickHooks};
pub use paint::{Color, Font, Painter, text_size};
pub use tray::{MenuItem, Tray, popup_menu};

use std::cell::RefCell;
use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    PAINTSTRUCT,
};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Standard window styles the app uses, as plain flags.
pub mod style {
    pub const OVERLAPPED_WINDOW: u32 = 0x00CF_0000;
    pub const POPUP: u32 = 0x8000_0000;
    pub const CAPTION: u32 = 0x00C0_0000;
    pub const SYSMENU: u32 = 0x0008_0000;
    pub const MINIMIZEBOX: u32 = 0x0002_0000;
    pub const THICKFRAME: u32 = 0x0004_0000;
    pub const EX_TOPMOST: u32 = 0x0000_0008;
    pub const EX_TOOLWINDOW: u32 = 0x0000_0080;
    pub const EX_LAYERED: u32 = 0x0008_0000;
    pub const EX_TRANSPARENT: u32 = 0x0000_0020;
    pub const EX_NOACTIVATE: u32 = 0x0800_0000;
}

/// Hotkey modifier flags.
pub mod modifiers {
    pub const ALT: u32 = 0x1;
    pub const CONTROL: u32 = 0x2;
    pub const SHIFT: u32 = 0x4;
    pub const WIN: u32 = 0x8;
    pub const NOREPEAT: u32 = 0x4000;
}

/// The first message number the app may use for its own messages.
pub const APP_MESSAGE: u32 = WM_APP;

/// A window handle. It is only an id: using one that has been destroyed is
/// harmless (the calls fail), and it may be sent to other threads to post
/// messages to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Window(isize);

// SAFETY: a window handle is a plain value; the only cross-thread use made of
// it (PostMessageW) is documented as thread-safe.
unsafe impl Send for Window {}
unsafe impl Sync for Window {}

impl Window {
    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    fn from_hwnd(h: HWND) -> Self {
        Window(h.0 as isize)
    }

    /// Posts an app message (number `APP_MESSAGE + n`). Safe from any thread.
    pub fn post(self, n: u32, wparam: usize, lparam: isize) -> bool {
        // SAFETY: posting to a window id; fails harmlessly if it is gone.
        unsafe { PostMessageW(Some(self.hwnd()), APP_MESSAGE + n, WPARAM(wparam), LPARAM(lparam)).is_ok() }
    }

    /// Shows the window without taking focus from the window the user is in.
    pub fn show_no_activate(self) {
        // SAFETY: plain window calls on a window id.
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE);
        }
    }

    /// Shows the window and brings it to the front (for a window the user asked for).
    pub fn show_and_activate(self) {
        // SAFETY: plain window calls on a window id.
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.hwnd());
        }
    }

    /// Puts the window above the others without activating it.
    pub fn raise_no_activate(self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // SAFETY: z-order changes on a window id.
        unsafe {
            let _ = SetWindowPos(self.hwnd(), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(self.hwnd(), Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
        }
    }

    pub fn hide(self) {
        // SAFETY: plain window call on a window id.
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_HIDE);
        }
    }

    pub fn is_visible(self) -> bool {
        // SAFETY: plain window query.
        unsafe { IsWindowVisible(self.hwnd()).as_bool() }
    }

    /// Moves and sizes the window (screen pixels), topmost or not, without activating it.
    pub fn place(self, x: i32, y: i32, w: i32, h: i32, topmost: bool) {
        let after = if topmost { HWND_TOPMOST } else { HWND_TOP };
        // SAFETY: plain window call on a window id.
        unsafe {
            let _ = SetWindowPos(self.hwnd(), Some(after), x, y, w, h, SWP_NOACTIVATE);
        }
    }

    /// The window's outer rectangle: left, top, right, bottom.
    pub fn rect(self) -> (i32, i32, i32, i32) {
        let mut r = RECT::default();
        // SAFETY: writes into a local RECT.
        unsafe {
            let _ = GetWindowRect(self.hwnd(), &mut r);
        }
        (r.left, r.top, r.right, r.bottom)
    }

    pub fn client_size(self) -> (i32, i32) {
        let mut r = RECT::default();
        // SAFETY: writes into a local RECT.
        unsafe {
            let _ = GetClientRect(self.hwnd(), &mut r);
        }
        (r.right - r.left, r.bottom - r.top)
    }

    /// The window's DPI (96 is 100 %).
    pub fn dpi(self) -> u32 {
        // SAFETY: plain query; 0 for a bad handle.
        let dpi = unsafe { GetDpiForWindow(self.hwnd()) };
        if dpi == 0 { 96 } else { dpi }
    }

    pub fn invalidate(self) {
        // SAFETY: marks the whole client area for repaint.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd()), None, false);
        }
    }

    pub fn set_timer(self, id: usize, ms: u32) {
        // SAFETY: a window timer; WM_TIMER arrives through the window's handler.
        unsafe {
            SetTimer(Some(self.hwnd()), id, ms, None);
        }
    }

    pub fn kill_timer(self, id: usize) {
        // SAFETY: stops a window timer (harmless if it is not running).
        unsafe {
            let _ = KillTimer(Some(self.hwnd()), id);
        }
    }

    /// Asks for one `MouseLeave` when the pointer next leaves the client area.
    pub fn track_mouse_leave(self) {
        let mut t = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd(),
            dwHoverTime: 0,
        };
        // SAFETY: passes a filled-in, correctly sized struct.
        unsafe {
            let _ = TrackMouseEvent(&mut t);
        }
    }

    /// Makes the title bar dark or light (Windows 11, and Windows 10 20H1 on).
    pub fn set_dark_title_bar(self, dark: bool) {
        let value: i32 = dark as i32;
        // SAFETY: the attribute takes a 4-byte BOOL, passed by pointer with its size.
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &value as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    pub fn set_title(self, title: &str) {
        // SAFETY: passes a NUL-terminated wide string that outlives the call.
        unsafe {
            let _ = SetWindowTextW(self.hwnd(), &HSTRING::from(title));
        }
    }

    /// Makes the window a colour-keyed layered window: pixels of `key` are
    /// see-through, the rest is drawn with `alpha` (255 opaque).
    pub fn set_color_key(self, key: Color, alpha: u8) {
        // SAFETY: plain call on a window created with WS_EX_LAYERED.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetLayeredWindowAttributes(
                self.hwnd(),
                key.colorref(),
                alpha,
                LWA_COLORKEY | LWA_ALPHA,
            );
        }
    }

    pub fn destroy(self) {
        // SAFETY: destroys a window this thread created; its handler is freed in WM_NCDESTROY.
        unsafe {
            let _ = DestroyWindow(self.hwnd());
        }
    }

    /// Registers a global hotkey that arrives as `Msg::Hotkey(id)`.
    pub fn register_hotkey(self, id: i32, mods: u32, vk: u32) -> bool {
        // SAFETY: plain call; fails if another program holds the combination.
        unsafe { RegisterHotKey(Some(self.hwnd()), id, HOT_KEY_MODIFIERS(mods), vk).is_ok() }
    }

    pub fn unregister_hotkey(self, id: i32) {
        // SAFETY: plain call; harmless when not registered.
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd()), id);
        }
    }
}

/// A message, decoded.
pub enum Msg<'a> {
    Paint(&'a mut Painter),
    Close,
    Destroy,
    Timer(usize),
    Hotkey(i32),
    /// `APP_MESSAGE + n`.
    App {
        n: u32,
        wparam: usize,
        lparam: isize,
    },
    MouseMove {
        x: i32,
        y: i32,
    },
    LeftDown {
        x: i32,
        y: i32,
    },
    LeftUp {
        x: i32,
        y: i32,
    },
    MouseLeave,
    /// Positive away from the user, in notches (120 = one).
    Wheel(i32),
    Key(u32),
    /// The tray icon's callback: the mouse message it reports.
    Tray(u32),
    Size {
        w: i32,
        h: i32,
    },
    DpiChanged {
        dpi: u32,
        suggested: (i32, i32, i32, i32),
    },
    /// The system's settings changed (for example light/dark mode).
    SettingChange,
    SetCursor,
    /// Explorer restarted: add tray icons again.
    TaskbarCreated,
}

/// Receives a window's messages. Return `Some(result)` when handled.
pub trait Handler {
    fn message(&mut self, window: Window, msg: Msg) -> Option<isize>;
}

/// What to create.
pub struct WindowSpec<'a> {
    pub title: &'a str,
    pub style: u32,
    pub ex_style: u32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// WM_MOUSELEAVE (winuser.h), not exported by the windows crate's WindowsAndMessaging module.
const WM_MOUSELEAVE: u32 = 0x02A3;

/// The tray callback message.
pub const TRAY_MESSAGE: u32 = WM_APP + 0x3F0;

type SharedHandler = std::rc::Rc<RefCell<Box<dyn Handler>>>;

thread_local! {
    // Handlers by window, for this thread's windows.
    static HANDLERS: RefCell<Vec<(isize, SharedHandler)>> = const { RefCell::new(Vec::new()) };
}

fn handler_for(hwnd: HWND) -> Option<SharedHandler> {
    HANDLERS.with(|h| {
        h.borrow()
            .iter()
            .find(|(k, _)| *k == hwnd.0 as isize)
            .map(|(_, v)| v.clone())
    })
}

fn lo(v: isize) -> i32 {
    (v & 0xFFFF) as i16 as i32
}

fn hi(v: isize) -> i32 {
    ((v >> 16) & 0xFFFF) as i16 as i32
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let window = Window::from_hwnd(hwnd);
    let Some(handler) = handler_for(hwnd) else {
        // SAFETY: default processing for messages that arrive before the handler is set.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    let lp = lparam.0;
    if msg == taskbar_created_message() {
        if let Ok(mut h) = handler.try_borrow_mut() {
            h.message(window, Msg::TaskbarCreated);
        }
        return LRESULT(0);
    }
    let decoded = match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: BeginPaint/EndPaint pair on this window, the painter
            // draws into its own memory DC and copies it out before EndPaint.
            unsafe {
                let hdc = BeginPaint(hwnd, &mut ps);
                let (w, h) = window.client_size();
                let mut painter = Painter::begin(hdc, w, h);
                if let Ok(mut h) = handler.try_borrow_mut() {
                    h.message(window, Msg::Paint(&mut painter));
                }
                painter.finish();
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => Some(Msg::Close),
        WM_DESTROY => Some(Msg::Destroy),
        WM_TIMER => Some(Msg::Timer(wparam.0)),
        WM_HOTKEY => Some(Msg::Hotkey(wparam.0 as i32)),
        WM_MOUSEMOVE => Some(Msg::MouseMove { x: lo(lp), y: hi(lp) }),
        WM_LBUTTONDOWN => Some(Msg::LeftDown { x: lo(lp), y: hi(lp) }),
        WM_LBUTTONUP => Some(Msg::LeftUp { x: lo(lp), y: hi(lp) }),
        WM_MOUSELEAVE => Some(Msg::MouseLeave),
        WM_MOUSEWHEEL => Some(Msg::Wheel(hi(wparam.0 as isize))),
        WM_KEYDOWN => Some(Msg::Key(wparam.0 as u32)),
        WM_SIZE => Some(Msg::Size { w: lo(lp), h: hi(lp) }),
        WM_SETTINGCHANGE | WM_THEMECHANGED => Some(Msg::SettingChange),
        WM_SETCURSOR => Some(Msg::SetCursor),
        WM_DPICHANGED => {
            // SAFETY: for WM_DPICHANGED, lParam points to a RECT owned by the system for this call.
            let r = unsafe { *(lp as *const RECT) };
            Some(Msg::DpiChanged {
                dpi: (wparam.0 & 0xFFFF) as u32,
                suggested: (r.left, r.top, r.right, r.bottom),
            })
        }
        TRAY_MESSAGE => Some(Msg::Tray(lp as u32)),
        m if (WM_APP..WM_APP + 0x3F0).contains(&m) => Some(Msg::App {
            n: m - WM_APP,
            wparam: wparam.0,
            lparam: lp,
        }),
        _ => None,
    };
    if msg == WM_NCDESTROY {
        HANDLERS.with(|h| h.borrow_mut().retain(|(k, _)| *k != hwnd.0 as isize));
    }
    if let Some(m) = decoded {
        // A handler that is busy (a nested message during its own call) lets
        // the default processing run.
        if let Ok(mut h) = handler.try_borrow_mut()
            && let Some(result) = h.message(window, m)
        {
            return LRESULT(result);
        }
    }
    // SAFETY: default processing.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates a window on this thread. Its messages go to `handler` until it is destroyed.
pub fn create_window(spec: &WindowSpec, handler: Box<dyn Handler>) -> Result<Window, String> {
    let class = w!("ElementPickerWindow");
    // SAFETY: registers one window class (again is harmless) and creates a
    // window of it; strings outlive the calls.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(spec.ex_style),
            class,
            &HSTRING::from(spec.title),
            WINDOW_STYLE(spec.style),
            spec.x,
            spec.y,
            spec.w,
            spec.h,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        HANDLERS.with(|h| {
            h.borrow_mut()
                .push((hwnd.0 as isize, std::rc::Rc::new(RefCell::new(handler))))
        });
        Ok(Window::from_hwnd(hwnd))
    }
}

/// Creates a standard Win32 control (`BUTTON`, `EDIT`, `STATIC`…) as a
/// child of `parent`, with control id `id`, in Segoe UI at `font_px`.
#[allow(clippy::too_many_arguments)]
pub fn create_control(
    parent: Window,
    class: &str,
    text: &str,
    style: u32,
    id: u16,
    (x, y, w, h): (i32, i32, i32, i32),
    font_px: i32,
    enabled: bool,
) -> Result<Window, String> {
    use windows::Win32::Graphics::Gdi::{
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    // SAFETY: creates a child window of a system class with NUL-terminated
    // strings that outlive the call; the font is handed to the control
    // (it lives as long as the process, which is fine for a fixture).
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &HSTRING::from(class),
            &HSTRING::from(text),
            WINDOW_STYLE(WS_CHILD | WS_VISIBLE | style),
            x,
            y,
            w,
            h,
            Some(parent.hwnd()),
            Some(HMENU(id as usize as *mut c_void)),
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let font = CreateFontW(
            -font_px,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        if !enabled {
            let _ = EnableWindow(hwnd, false);
        }
        Ok(Window::from_hwnd(hwnd))
    }
}

/// Gives a window of this thread a new handler (for state that needs the
/// window's id before it can be built).
pub fn replace_handler(window: Window, handler: Box<dyn Handler>) {
    HANDLERS.with(|h| {
        let mut h = h.borrow_mut();
        h.retain(|(k, _)| *k != window.0);
        h.push((window.0, std::rc::Rc::new(RefCell::new(handler))));
    });
}

/// The local time as hh:mm:ss.
pub fn local_time_hms() -> String {
    // SAFETY: plain query returning a struct by value.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

/// Runs this thread's message loop until `quit` is called; returns its code.
pub fn run_message_loop() -> i32 {
    let mut msg = MSG::default();
    // SAFETY: the standard message loop over a local MSG.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    msg.wParam.0 as i32
}

/// Ends this thread's message loop.
pub fn quit(code: i32) {
    // SAFETY: posts WM_QUIT to this thread.
    unsafe { PostQuitMessage(code) };
}

/// Makes the process per-monitor DPI aware (v2), so every coordinate is in
/// physical pixels, the same space UI Automation reports. Call it first.
pub fn set_dpi_aware() {
    // SAFETY: a process-wide setting; fails harmlessly if already set.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// The pointer's position in physical screen pixels.
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: writes into a local POINT.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// The work area (screen minus taskbar) of the monitor nearest a point:
/// left, top, right, bottom.
pub fn work_area_near(x: i32, y: i32) -> (i32, i32, i32, i32) {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries into a correctly sized local struct.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    let r = info.rcWork;
    (r.left, r.top, r.right, r.bottom)
}

/// The DPI of the monitor nearest a screen point (96 is 100 %).
pub fn dpi_at(x: i32, y: i32) -> u32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (96u32, 96u32);
    // SAFETY: plain queries writing into locals.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    if dx == 0 { 96 } else { dx }
}

/// Hands `bytes` to the clipboard as `format`. The global block is freed
/// here unless the clipboard took it.
///
/// # Safety
/// The clipboard must be open (and emptied) by this thread.
unsafe fn put_clipboard(format: u32, bytes: &[u8]) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    // SAFETY (caller): the clipboard is open. The block is sized for the
    // bytes, filled while locked, and owned by the clipboard once
    // SetClipboardData succeeds; otherwise it is freed.
    unsafe {
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let dst = GlobalLock(mem) as *mut u8;
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        let _ = GlobalUnlock(mem);
        if SetClipboardData(format, Some(HANDLE(mem.0))).is_ok() {
            true
        } else {
            let _ = GlobalFree(Some(mem));
            false
        }
    }
}

/// Puts text on the clipboard, marked so that Windows does not upload it to
/// the cloud clipboard, and (unless `history` is true) does not keep it in
/// the clipboard history (Win+V). One attempt, no waiting: it returns false
/// when another program holds the clipboard, and the caller may try again.
pub fn set_clipboard_text(owner: Window, text: &str, history: bool) -> bool {
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
    let zero = 0u32.to_le_bytes();
    // SAFETY: open, empty, fill and close the clipboard on this thread;
    // put_clipboard frees what the clipboard does not take.
    unsafe {
        if OpenClipboard(Some(owner.hwnd())).is_err() {
            return false;
        }
        let mut ok = EmptyClipboard().is_ok() && put_clipboard(CF_UNICODETEXT.0 as u32, &bytes);
        if ok {
            let cloud = RegisterClipboardFormatW(w!("CanUploadToCloudClipboard"));
            if cloud != 0 {
                ok &= put_clipboard(cloud, &zero);
            }
            if !history {
                let hist = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
                if hist != 0 {
                    ok &= put_clipboard(hist, &zero);
                }
            }
        }
        let _ = CloseClipboard();
        ok
    }
}

/// The message Explorer broadcasts when the taskbar is created again (after
/// Explorer restarts): tray icons must be added anew.
pub fn taskbar_created_message() -> u32 {
    use std::sync::OnceLock;
    static MSG: OnceLock<u32> = OnceLock::new();
    // SAFETY: plain call with a static string.
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

/// One running copy per user session: holding the named mutex.
pub struct SingleInstance(windows::Win32::Foundation::HANDLE);

impl SingleInstance {
    /// Takes the name, or returns None when another process holds it.
    pub fn acquire(name: &str) -> Option<SingleInstance> {
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        // SAFETY: creates (or opens) a named mutex; the handle is closed in Drop.
        unsafe {
            let handle = CreateMutexW(None, true, &HSTRING::from(name)).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                return None;
            }
            Some(SingleInstance(handle))
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: closes the handle opened in `acquire`.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// A top-level window of this app's class with this title, in any process
/// of this session (to wake a copy that is already running).
pub fn find_app_window(title: &str) -> Option<Window> {
    // SAFETY: plain lookup with NUL-terminated strings.
    unsafe {
        FindWindowW(w!("ElementPickerWindow"), &HSTRING::from(title))
            .ok()
            .map(Window::from_hwnd)
    }
}

/// True when Windows is set to light mode for apps.
pub fn system_uses_light_theme() -> bool {
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: reads one DWORD into a local of the stated size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status.is_ok() && value == 1
}

/// Opens a file or folder with its default program.
pub fn open_path(path: &std::path::Path) {
    // SAFETY: plain shell call with NUL-terminated strings that outlive it.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path.as_os_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Shows a message box (for errors before any window exists).
pub fn message_box(title: &str, text: &str) {
    // SAFETY: plain call with NUL-terminated strings that outlive it.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

/// For a GUI-subsystem exe started from a console: attaches to that console
/// so `println!` reaches it. Pipes and files given as stdout already work
/// without this, and are left alone.
pub fn attach_parent_console() {
    use std::os::windows::io::AsRawHandle;
    let has_stdout = !std::io::stdout().as_raw_handle().is_null();
    if !has_stdout {
        // SAFETY: plain call; fails harmlessly without a parent console.
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Milliseconds since the last keyboard or pointer input on this desktop.
pub fn idle_ms() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: fills a correctly sized local struct.
    let ok = unsafe { GetLastInputInfo(&mut info).as_bool() };
    if !ok {
        return 0;
    }
    // SAFETY: plain query.
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
    now.wrapping_sub(info.dwTime)
}
