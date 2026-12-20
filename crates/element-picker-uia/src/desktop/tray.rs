//! The notification-area (tray) icon and its menu. The icon is drawn at run
//! time (a crosshair in a rounded square), so the exe carries no resources.

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    ReleaseDC,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, HICON, ICONINFO,
    MF_DISABLED, MF_GRAYED, MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::HSTRING;

use super::{TRAY_MESSAGE, Window};

/// The tray icon. Dropping it removes it.
pub struct Tray {
    window: Window,
    icon: HICON,
}

fn fill_tip(data: &mut NOTIFYICONDATAW, tip: &str) {
    let wide: Vec<u16> = tip.encode_utf16().take(data.szTip.len() - 1).collect();
    data.szTip = [0; 128];
    data.szTip[..wide.len()].copy_from_slice(&wide);
}

impl Tray {
    /// Adds the icon again after Explorer restarted (`Msg::TaskbarCreated`).
    pub fn readd(&self, tip: &str) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.hwnd(),
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: self.icon,
            ..Default::default()
        };
        fill_tip(&mut data, tip);
        // SAFETY: passes a filled-in, correctly sized struct.
        unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
    }

    /// Adds the icon; clicks arrive at `window` as `Msg::Tray`.
    pub fn add(window: Window, tip: &str) -> Option<Tray> {
        let icon = make_icon(32)?;
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window.hwnd(),
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: icon,
            ..Default::default()
        };
        fill_tip(&mut data, tip);
        // SAFETY: passes a filled-in, correctly sized struct.
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() };
        if !ok {
            // SAFETY: frees the icon made above.
            unsafe {
                let _ = DestroyIcon(icon);
            }
            return None;
        }
        Some(Tray { window, icon })
    }

    pub fn set_tip(&self, tip: &str) {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.hwnd(),
            uID: 1,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        fill_tip(&mut data, tip);
        // SAFETY: passes a filled-in, correctly sized struct.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.hwnd(),
            uID: 1,
            ..Default::default()
        };
        // SAFETY: removes the icon added in `add` and frees its HICON.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// One entry of a popup menu.
pub enum MenuItem<'a> {
    Item { id: u16, text: &'a str },
    Disabled(&'a str),
    Separator,
}

/// Shows a popup menu at the pointer; returns the chosen id.
pub fn popup_menu(owner: Window, items: &[MenuItem]) -> Option<u16> {
    // SAFETY: builds a menu, shows it modally, destroys it. SetForegroundWindow
    // is the documented requirement for a tray menu to close when the user
    // clicks elsewhere.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for item in items {
            let _ = match item {
                MenuItem::Item { id, text } => AppendMenuW(menu, MF_STRING, *id as usize, &HSTRING::from(*text)),
                MenuItem::Disabled(text) => {
                    AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, 0, &HSTRING::from(*text))
                }
                MenuItem::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            };
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(owner.hwnd());
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            p.x,
            p.y,
            Some(0),
            owner.hwnd(),
            None,
        );
        let _ = DestroyMenu(menu);
        let id = chosen.0 as u16;
        (id != 0).then_some(id)
    }
}

/// A crosshair in a rounded square, `size` pixels, as a 32-bit icon.
fn make_icon(size: i32) -> Option<HICON> {
    let mut pixels = vec![0u32; (size * size) as usize];
    let s = size as f32;
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded square body.
            let r = s * 0.22;
            let dx = (fx - s / 2.0).abs() - (s / 2.0 - r - 1.0);
            let dy = (fy - s / 2.0).abs() - (s / 2.0 - r - 1.0);
            let outside = dx.max(0.0).hypot(dy.max(0.0)) - r;
            let body = (0.5 - outside).clamp(0.0, 1.0);
            // Crosshair: ring plus four ticks, in white.
            let d = (fx - s / 2.0).hypot(fy - s / 2.0);
            let ring = (1.2 - (d - s * 0.22).abs()).clamp(0.0, 1.0);
            let tick_h = ((1.2 - (fy - s / 2.0).abs()).clamp(0.0, 1.0))
                * (((fx - s / 2.0).abs() > s * 0.30) as u8 as f32)
                * (((fx - s / 2.0).abs() < s * 0.42) as u8 as f32);
            let tick_v = ((1.2 - (fx - s / 2.0).abs()).clamp(0.0, 1.0))
                * (((fy - s / 2.0).abs() > s * 0.30) as u8 as f32)
                * (((fy - s / 2.0).abs() < s * 0.42) as u8 as f32);
            let dot = (1.6 - d).clamp(0.0, 1.0);
            let white = ring.max(tick_h).max(tick_v).max(dot) * body;
            let (br, bg, bb) = (0x2fu8 as f32, 0x6bu8 as f32, 0xffu8 as f32);
            let mix = |b: f32| (b + (255.0 - b) * white).round() as u32;
            let a = (body * 255.0).round() as u32;
            // Premultiplied BGRA.
            let pm = |c: u32| c * a / 255;
            pixels[(y * size + x) as usize] = (a << 24) | (pm(mix(br)) << 16) | (pm(mix(bg)) << 8) | pm(mix(bb));
        }
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a top-down 32-bit DIB section of `size`², filled from `pixels`
    // (same size); the bitmaps are freed once the icon owns copies of them.
    unsafe {
        let screen = GetDC(None);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        ReleaseDC(None, screen);
        let color = color?;
        if bits.is_null() {
            let _ = DeleteObject(color.into());
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
