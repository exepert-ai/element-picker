//! The low-level pointer and keyboard hooks. They exist only while a pick
//! is in progress: `PickHooks::install` sets them, dropping the value removes
//! them. While set, they swallow the left click that picks, the right click
//! and Esc that cancel, and nothing else; pointer moves pass through.
//!
//! As a second guard, the hooks carry their own deadline: past it they
//! swallow nothing and only report a cancel, even if the app stopped
//! responding.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, PostMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::Window;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static BASE: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static DEADLINE_TICK: AtomicU32 = AtomicU32::new(0);
static SWALLOW_LEFT_UP: AtomicBool = AtomicBool::new(false);
static SWALLOW_RIGHT_UP: AtomicBool = AtomicBool::new(false);
static SWALLOW_ESC_UP: AtomicBool = AtomicBool::new(false);
static MOVE_PENDING: AtomicBool = AtomicBool::new(false);
static LAST_X: AtomicI32 = AtomicI32::new(0);
static LAST_Y: AtomicI32 = AtomicI32::new(0);
static FINISHED: AtomicBool = AtomicBool::new(false);

const MOVE: u32 = 0;
const PICK: u32 = 1;
const CANCEL: u32 = 2;
const RELEASED: u32 = 3;
const EXPIRED: u32 = 4;

/// What the hooks report, decoded from an app message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    /// The pointer moved; read the latest position with `PickHooks::pointer`.
    Move,
    /// A left button press at this screen point (swallowed).
    Pick(i32, i32),
    /// Right button or Esc (swallowed).
    Cancel,
    /// The button release that followed a swallowed press has been swallowed too.
    Released,
    /// The hooks' own deadline passed.
    Expired,
}

fn pack(x: i32, y: i32) -> isize {
    (((y as i64) << 32) | (x as u32 as i64)) as isize
}

fn unpack(v: isize) -> (i32, i32) {
    let v = v as i64;
    (v as i32, (v >> 32) as i32)
}

fn post(kind: u32, lparam: isize) {
    let hwnd = HWND(TARGET.load(Ordering::SeqCst) as *mut _);
    let msg = WM_APP + BASE.load(Ordering::SeqCst) + kind;
    // SAFETY: posting to the app's window; harmless if it is gone.
    unsafe {
        let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(lparam));
    }
}

fn expired() -> bool {
    // SAFETY: plain query.
    let now = unsafe { GetTickCount() };
    let deadline = DEADLINE_TICK.load(Ordering::SeqCst);
    (now.wrapping_sub(deadline) as i32) >= 0
}

/// Decides for one pointer message; true means swallow it.
fn on_mouse(msg: u32, x: i32, y: i32) -> bool {
    if !ACTIVE.load(Ordering::SeqCst) {
        return false;
    }
    if expired() {
        if !FINISHED.swap(true, Ordering::SeqCst) {
            post(EXPIRED, 0);
        }
        return false;
    }
    match msg {
        WM_MOUSEMOVE => {
            LAST_X.store(x, Ordering::SeqCst);
            LAST_Y.store(y, Ordering::SeqCst);
            if !FINISHED.load(Ordering::SeqCst) && !MOVE_PENDING.swap(true, Ordering::SeqCst) {
                post(MOVE, 0);
            }
            false
        }
        WM_LBUTTONDOWN if !FINISHED.swap(true, Ordering::SeqCst) => {
            SWALLOW_LEFT_UP.store(true, Ordering::SeqCst);
            post(PICK, pack(x, y));
            true
        }
        WM_RBUTTONDOWN if !FINISHED.swap(true, Ordering::SeqCst) => {
            SWALLOW_RIGHT_UP.store(true, Ordering::SeqCst);
            post(CANCEL, 0);
            true
        }
        WM_LBUTTONUP if SWALLOW_LEFT_UP.swap(false, Ordering::SeqCst) => {
            post(RELEASED, 0);
            true
        }
        WM_RBUTTONUP if SWALLOW_RIGHT_UP.swap(false, Ordering::SeqCst) => {
            post(RELEASED, 0);
            true
        }
        _ => false,
    }
}

fn on_key(msg: u32, vk: u32) -> bool {
    if !ACTIVE.load(Ordering::SeqCst) || vk != VK_ESCAPE.0 as u32 || expired() {
        return false;
    }
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !FINISHED.swap(true, Ordering::SeqCst) {
                SWALLOW_ESC_UP.store(true, Ordering::SeqCst);
                post(CANCEL, 0);
                return true;
            }
            false
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if SWALLOW_ESC_UP.swap(false, Ordering::SeqCst) {
                post(RELEASED, 0);
                return true;
            }
            false
        }
        _ => false,
    }
}

extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lParam points to an MSLLHOOKSTRUCT for this call.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if on_mouse(wparam.0 as u32, info.pt.x, info.pt.y) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes the event on.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lParam points to a KBDLLHOOKSTRUCT for this call.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if on_key(wparam.0 as u32, info.vkCode) {
            return LRESULT(1);
        }
    }
    // SAFETY: passes the event on.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The hooks of one pick. Only one can exist at a time; dropping it removes them.
pub struct PickHooks {
    mouse: HHOOK,
    keyboard: HHOOK,
    base: u32,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl PickHooks {
    /// Sets the hooks on this thread (which must run a message loop) for at
    /// most `limit`. Events arrive at `target` as app messages `base..base+5`.
    pub fn install(target: Window, base: u32, limit: Duration) -> Result<PickHooks, String> {
        if ACTIVE.load(Ordering::SeqCst) {
            return Err("a pick is already in progress".into());
        }
        TARGET.store(target.0, Ordering::SeqCst);
        BASE.store(base, Ordering::SeqCst);
        for flag in [
            &SWALLOW_LEFT_UP,
            &SWALLOW_RIGHT_UP,
            &SWALLOW_ESC_UP,
            &MOVE_PENDING,
            &FINISHED,
        ] {
            flag.store(false, Ordering::SeqCst);
        }
        // SAFETY: plain query.
        let now = unsafe { GetTickCount() };
        DEADLINE_TICK.store(
            now.wrapping_add(limit.as_millis().min(u32::MAX as u128 / 2) as u32),
            Ordering::SeqCst,
        );
        ACTIVE.store(true, Ordering::SeqCst);
        // SAFETY: low-level hooks with procedures defined in this module; both
        // are removed in Drop (or here if the second one fails).
        unsafe {
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).map_err(|e| {
                ACTIVE.store(false, Ordering::SeqCst);
                format!("pointer hook: {e}")
            })?;
            let keyboard = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) {
                Ok(k) => k,
                Err(e) => {
                    let _ = UnhookWindowsHookEx(mouse);
                    ACTIVE.store(false, Ordering::SeqCst);
                    return Err(format!("keyboard hook: {e}"));
                }
            };
            Ok(PickHooks {
                mouse,
                keyboard,
                base,
                _not_send: std::marker::PhantomData,
            })
        }
    }

    /// Decodes an app message from these hooks.
    pub fn decode(&self, n: u32, lparam: isize) -> Option<HookEvent> {
        let kind = n.checked_sub(self.base)?;
        match kind {
            MOVE => {
                MOVE_PENDING.store(false, Ordering::SeqCst);
                Some(HookEvent::Move)
            }
            PICK => {
                let (x, y) = unpack(lparam);
                Some(HookEvent::Pick(x, y))
            }
            CANCEL => Some(HookEvent::Cancel),
            RELEASED => Some(HookEvent::Released),
            EXPIRED => Some(HookEvent::Expired),
            _ => None,
        }
    }

    /// The latest pointer position the hooks saw.
    pub fn pointer(&self) -> (i32, i32) {
        (LAST_X.load(Ordering::SeqCst), LAST_Y.load(Ordering::SeqCst))
    }

    /// True while a swallowed press still waits for its release.
    pub fn waiting_for_release(&self) -> bool {
        SWALLOW_LEFT_UP.load(Ordering::SeqCst)
            || SWALLOW_RIGHT_UP.load(Ordering::SeqCst)
            || SWALLOW_ESC_UP.load(Ordering::SeqCst)
    }

    /// Stops reporting and swallowing presses, but keeps swallowing the
    /// release of a press already swallowed (call drop after `Released`, or
    /// after a short wait).
    pub fn finish(&self) {
        FINISHED.store(true, Ordering::SeqCst);
    }

    /// For tests of the app: posts the app the message a left press at
    /// (x, y) would, into its own queue. No input is sent to the system and
    /// nothing is swallowed.
    pub fn post_test_pick(&self, x: i32, y: i32) {
        if !FINISHED.swap(true, Ordering::SeqCst) {
            post(PICK, pack(x, y));
        }
    }

    /// How long a caller should wait for `Released` before dropping anyway.
    pub const RELEASE_WAIT: Duration = Duration::from_millis(1500);
}

impl Drop for PickHooks {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::SeqCst);
        // SAFETY: removes the hooks set in `install`, on the same thread.
        unsafe {
            let _ = UnhookWindowsHookEx(self.mouse);
            let _ = UnhookWindowsHookEx(self.keyboard);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm(ms: u32) {
        TARGET.store(0, Ordering::SeqCst);
        for flag in [
            &SWALLOW_LEFT_UP,
            &SWALLOW_RIGHT_UP,
            &SWALLOW_ESC_UP,
            &MOVE_PENDING,
            &FINISHED,
        ] {
            flag.store(false, Ordering::SeqCst);
        }
        // SAFETY: plain query.
        let now = unsafe { GetTickCount() };
        DEADLINE_TICK.store(now.wrapping_add(ms), Ordering::SeqCst);
        ACTIVE.store(true, Ordering::SeqCst);
    }

    // One test for every rule, because the hooks' state is process-wide.
    // No hook is installed: the decision functions are called directly, and
    // their messages go to this thread's own queue.
    #[test]
    fn swallows_only_the_pick_the_cancel_and_their_releases() {
        // Inactive: nothing is swallowed.
        ACTIVE.store(false, Ordering::SeqCst);
        assert!(!on_mouse(WM_LBUTTONDOWN, 1, 1));
        assert!(!on_key(WM_KEYDOWN, VK_ESCAPE.0 as u32));

        // A pick: moves pass, the press and its release are swallowed, once.
        arm(10_000);
        assert!(!on_mouse(WM_MOUSEMOVE, 5, 6));
        assert_eq!((LAST_X.load(Ordering::SeqCst), LAST_Y.load(Ordering::SeqCst)), (5, 6));
        assert!(on_mouse(WM_LBUTTONDOWN, 5, 6));
        assert!(!on_mouse(WM_LBUTTONDOWN, 5, 6), "a second press after the pick passes");
        assert!(on_mouse(WM_LBUTTONUP, 5, 6));
        assert!(!on_mouse(WM_LBUTTONUP, 5, 6), "only one release is swallowed");
        assert!(!on_key(WM_KEYDOWN, VK_ESCAPE.0 as u32), "Esc after the pick passes");

        // A right click cancels; its release is swallowed too.
        arm(10_000);
        assert!(on_mouse(WM_RBUTTONDOWN, 0, 0));
        assert!(on_mouse(WM_RBUTTONUP, 0, 0));
        assert!(!on_mouse(WM_RBUTTONUP, 0, 0));

        // Esc cancels; other keys always pass.
        arm(10_000);
        assert!(!on_key(WM_KEYDOWN, 0x43));
        assert!(on_key(WM_KEYDOWN, VK_ESCAPE.0 as u32));
        assert!(
            SWALLOW_ESC_UP.load(Ordering::SeqCst),
            "the hooks wait for Esc's release"
        );
        assert!(on_key(WM_KEYUP, VK_ESCAPE.0 as u32));
        assert!(!SWALLOW_ESC_UP.load(Ordering::SeqCst));
        assert!(!on_key(WM_KEYUP, VK_ESCAPE.0 as u32));

        // Past the hooks' own deadline nothing is swallowed.
        arm(0);
        std::thread::sleep(Duration::from_millis(20));
        assert!(!on_mouse(WM_LBUTTONDOWN, 1, 1));
        assert!(!on_mouse(WM_RBUTTONDOWN, 1, 1));
        assert!(!on_key(WM_KEYDOWN, VK_ESCAPE.0 as u32));
        ACTIVE.store(false, Ordering::SeqCst);
    }

    #[test]
    fn packing_keeps_negative_coordinates() {
        for (x, y) in [(0, 0), (-1920, 30), (2559, -1080), (i32::MIN, i32::MAX)] {
            assert_eq!(unpack(pack(x, y)), (x, y));
        }
    }
}
