//! Double-buffered GDI drawing: the painter draws into a memory bitmap and
//! copies it to the window at the end of WM_PAINT, so nothing flickers.

use std::collections::HashMap;

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::HSTRING;

/// An opaque RGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    pub const fn hex(v: u32) -> Self {
        Color((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    pub(crate) fn colorref(self) -> COLORREF {
        COLORREF(self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16)
    }

    /// Mixes `self` toward `other` by `t` (0 to 1).
    pub fn mix(self, other: Color, t: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
        Color(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }
}

/// A font: pixel height, weight (400 regular, 600 semibold) and family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    pub px: i32,
    pub weight: i32,
    pub mono: bool,
    /// Drawn without anti-aliasing (for colour-keyed windows).
    pub crisp: bool,
}

impl Font {
    pub const fn ui(px: i32) -> Self {
        Font {
            px,
            weight: 400,
            mono: false,
            crisp: false,
        }
    }
    pub const fn ui_bold(px: i32) -> Self {
        Font {
            px,
            weight: 600,
            mono: false,
            crisp: false,
        }
    }
    pub const fn mono(px: i32) -> Self {
        Font {
            px,
            weight: 400,
            mono: true,
            crisp: false,
        }
    }
}

/// Creates the GDI font for `font`; the caller deletes it.
fn create_font(font: Font) -> HFONT {
    let face = if font.mono { "Cascadia Mono" } else { "Segoe UI" };
    let quality = if font.crisp {
        NONANTIALIASED_QUALITY
    } else {
        CLEARTYPE_QUALITY
    };
    // SAFETY: creates a font from plain values and a string that outlives the call.
    unsafe {
        CreateFontW(
            -font.px,
            0,
            0,
            0,
            font.weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            &HSTRING::from(face),
        )
    }
}

/// The width and height of `text` in `font`, outside of painting.
pub fn text_size(text: &str, font: Font) -> (i32, i32) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: a screen DC and a font, used to measure a local buffer and released here.
    unsafe {
        let dc = GetDC(None);
        let f = create_font(font);
        let old = SelectObject(dc, f.into());
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
        ReleaseDC(None, dc);
    }
    (size.cx, size.cy.max(font.px))
}

/// Draws into a window during WM_PAINT. Coordinates are client pixels.
pub struct Painter {
    target: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    w: i32,
    h: i32,
    fonts: HashMap<Font, HFONT>,
    old_font: Option<HGDIOBJ>,
}

impl Painter {
    /// # Safety
    /// `target` must be the DC from BeginPaint for a window whose client
    /// area is `w` by `h`, valid until `finish`.
    pub(crate) unsafe fn begin(target: HDC, w: i32, h: i32) -> Painter {
        let w = w.max(1);
        let h = h.max(1);
        // SAFETY (caller): target is a valid DC; the memory DC and bitmap
        // created here are released in `finish`.
        unsafe {
            let dc = CreateCompatibleDC(Some(target));
            let bitmap = CreateCompatibleBitmap(target, w, h);
            let old_bitmap = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Painter {
                target,
                dc,
                bitmap,
                old_bitmap,
                w,
                h,
                fonts: HashMap::new(),
                old_font: None,
            }
        }
    }

    /// Copies the drawing to the window and frees the GDI objects.
    pub(crate) fn finish(self) {
        // SAFETY: undoes `begin`: blit, restore the original objects, delete ours.
        unsafe {
            let _ = BitBlt(self.target, 0, 0, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY);
            if let Some(old) = self.old_font {
                SelectObject(self.dc, old);
            }
            SelectObject(self.dc, self.old_bitmap);
            for font in self.fonts.values() {
                let _ = DeleteObject((*font).into());
            }
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }

    pub fn width(&self) -> i32 {
        self.w
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    /// Fills a rectangle (x, y, width, height).
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        // SAFETY: a brush created, used and deleted here.
        unsafe {
            let brush = CreateSolidBrush(color.colorref());
            FillRect(self.dc, &r, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    /// A rectangle's outline, `t` pixels thick, drawn inside it.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, color: Color) {
        self.fill(x, y, w, t, color);
        self.fill(x, y + h - t, w, t, color);
        self.fill(x, y, t, h, color);
        self.fill(x + w - t, y, t, h, color);
    }

    /// A filled rounded rectangle (x, y, width, height), optionally with a 1 px border.
    pub fn round(&mut self, (x, y, w, h): (i32, i32, i32, i32), radius: i32, fill: Color, border: Option<Color>) {
        // SAFETY: a pen and brush created, selected, used, restored and deleted here.
        unsafe {
            let brush = CreateSolidBrush(fill.colorref());
            let pen = match border {
                Some(c) => CreatePen(PS_SOLID, 1, c.colorref()),
                None => CreatePen(PS_SOLID, 1, fill.colorref()),
            };
            let old_brush = SelectObject(self.dc, brush.into());
            let old_pen = SelectObject(self.dc, pen.into());
            let _ = RoundRect(self.dc, x, y, x + w, y + h, radius * 2, radius * 2);
            SelectObject(self.dc, old_brush);
            SelectObject(self.dc, old_pen);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(pen.into());
        }
    }

    fn select_font(&mut self, font: Font) {
        let handle = *self.fonts.entry(font).or_insert_with(|| create_font(font));
        // SAFETY: selects a font we own into our DC; the first original is kept to restore.
        unsafe {
            let old = SelectObject(self.dc, handle.into());
            if self.old_font.is_none() {
                self.old_font = Some(old);
            }
        }
    }

    /// The width and height of `text` in `font`.
    pub fn measure(&mut self, text: &str, font: Font) -> (i32, i32) {
        self.select_font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: measures a local buffer into a local SIZE.
        unsafe {
            let _ = GetTextExtentPoint32W(self.dc, &wide, &mut size);
        }
        (size.cx, size.cy.max(font.px))
    }

    /// Draws one line of text with its top left at (x, y); returns its width.
    pub fn text(&mut self, x: i32, y: i32, text: &str, font: Font, color: Color) -> i32 {
        self.select_font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: draws a local buffer.
        unsafe {
            SetTextColor(self.dc, color.colorref());
            let _ = TextOutW(self.dc, x, y, &wide);
        }
        self.measure(text, font).0
    }

    /// The longest prefix of `text` (whole characters) that fits in `max_w`,
    /// with `…` when cut.
    pub fn fit(&mut self, text: &str, font: Font, max_w: i32) -> String {
        if self.measure(text, font).0 <= max_w {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let candidate: String = chars[..mid].iter().collect::<String>() + "…";
            if self.measure(&candidate, font).0 <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        chars[..lo].iter().collect::<String>() + "…"
    }

    /// Splits `text` into lines that fit in `max_w`, breaking after spaces
    /// and separators where it can, mid-word where it must.
    pub fn wrap(&mut self, text: &str, font: Font, max_w: i32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for ch in text.chars() {
            let mut next = line.clone();
            next.push(ch);
            if self.measure(&next, font).0 > max_w && !line.is_empty() {
                let cut_at = line
                    .rfind([' ', '>', '/', ',', '.', '-', '_'])
                    .map(|i| i + 1)
                    .filter(|i| *i > line.len() / 3);
                match cut_at {
                    Some(i) if i < line.len() => {
                        let rest = line.split_off(i);
                        lines.push(line.trim_end().to_string());
                        line = rest;
                        line.push(ch);
                    }
                    _ => {
                        lines.push(std::mem::take(&mut line));
                        line.push(ch);
                    }
                }
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }
}
