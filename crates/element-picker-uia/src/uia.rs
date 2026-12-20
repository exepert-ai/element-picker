//! Reading UI Automation. Every `unsafe` block here is a COM or Win32 call
//! made exactly as documented; none of them hands out raw pointers.

use element_picker_core::Pick;
use windows::Win32::Foundation::{CloseHandle, POINT, RECT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, PWSTR};

use crate::convert::{RawAncestor, RawContext, RawElement, to_pick};

/// An error from UI Automation.
#[derive(Debug, Clone)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error(format!("UI Automation: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// What the highlight needs while the pointer moves: cheap to read.
#[derive(Debug, Clone, PartialEq)]
pub struct Hover {
    /// left, top, right, bottom in physical screen pixels.
    pub rect: (i32, i32, i32, i32),
    /// The tag shown by the highlight, such as `Button "Save"`.
    pub label: String,
    pub pid: u32,
}

const PATTERNS: &[(UIA_PROPERTY_ID, &str)] = &[
    (UIA_IsInvokePatternAvailablePropertyId, "Invoke"),
    (UIA_IsTogglePatternAvailablePropertyId, "Toggle"),
    (UIA_IsValuePatternAvailablePropertyId, "Value"),
    (UIA_IsRangeValuePatternAvailablePropertyId, "RangeValue"),
    (UIA_IsSelectionPatternAvailablePropertyId, "Selection"),
    (UIA_IsSelectionItemPatternAvailablePropertyId, "SelectionItem"),
    (UIA_IsExpandCollapsePatternAvailablePropertyId, "ExpandCollapse"),
    (UIA_IsScrollPatternAvailablePropertyId, "Scroll"),
    (UIA_IsScrollItemPatternAvailablePropertyId, "ScrollItem"),
    (UIA_IsGridPatternAvailablePropertyId, "Grid"),
    (UIA_IsGridItemPatternAvailablePropertyId, "GridItem"),
    (UIA_IsTablePatternAvailablePropertyId, "Table"),
    (UIA_IsTableItemPatternAvailablePropertyId, "TableItem"),
    (UIA_IsTextPatternAvailablePropertyId, "Text"),
    (UIA_IsWindowPatternAvailablePropertyId, "Window"),
    (UIA_IsTransformPatternAvailablePropertyId, "Transform"),
    (UIA_IsDockPatternAvailablePropertyId, "Dock"),
    (UIA_IsMultipleViewPatternAvailablePropertyId, "MultipleView"),
    (UIA_IsItemContainerPatternAvailablePropertyId, "ItemContainer"),
    (UIA_IsVirtualizedItemPatternAvailablePropertyId, "VirtualizedItem"),
    (UIA_IsLegacyIAccessiblePatternAvailablePropertyId, "LegacyIAccessible"),
];

/// Ancestors deeper than this are left out of the path (it says so).
const MAX_DEPTH: usize = 40;

/// A UI Automation client. Create it on the thread that uses it; it joins
/// that thread to COM's multithreaded apartment. Do not use it on a thread
/// that owns windows you might point at (UI Automation calls back into
/// them): the app runs it on a worker thread.
pub struct Uia {
    // Fields drop in this order: the interfaces first, then the COM guard,
    // so CoUninitialize never runs while an interface is still held.
    automation: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    root: IUIAutomationElement,
    _com: ComGuard,
}

/// Balances a successful CoInitializeEx on the thread that made it.
struct ComGuard {
    owned: bool,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl ComGuard {
    fn new() -> ComGuard {
        // SAFETY: plain COM initialisation of the calling thread. S_OK and
        // S_FALSE must be balanced by CoUninitialize (done in Drop); any
        // other result (such as an STA already set up) is not ours to undo.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        ComGuard {
            owned: hr.is_ok(),
            _not_send: std::marker::PhantomData,
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: balances the successful CoInitializeEx in `new`, on the
            // same thread (the guard is neither Send nor Sync), after every
            // interface made under it has been released.
            unsafe { CoUninitialize() };
        }
    }
}

impl Uia {
    pub fn new() -> Result<Self> {
        // Made first, so an early return below drops it last and still
        // balances the initialisation.
        let com = ComGuard::new();
        // SAFETY: creates the documented in-process UI Automation object.
        let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: COM calls on a valid interface.
        let (walker, root) = unsafe { (automation.ControlViewWalker()?, automation.GetRootElement()?) };
        Ok(Uia {
            automation,
            walker,
            root,
            _com: com,
        })
    }

    fn element_at(&self, x: i32, y: i32) -> Result<IUIAutomationElement> {
        // SAFETY: COM call with a plain POINT.
        Ok(unsafe { self.automation.ElementFromPoint(POINT { x, y }) }?)
    }

    /// The element under a screen point (physical pixels), cheaply, for the highlight.
    pub fn hover_at(&self, x: i32, y: i32) -> Result<Hover> {
        let el = self.element_at(x, y)?;
        // SAFETY: COM property reads on a valid element.
        let (ct, name, r, pid) = unsafe {
            (
                el.CurrentControlType()?.0,
                el.CurrentName().map(|b| b.to_string()).unwrap_or_default(),
                el.CurrentBoundingRectangle()?,
                el.CurrentProcessId().unwrap_or(0),
            )
        };
        let label = element_picker_core::make_label(
            element_picker_core::Source::Windows,
            &crate::control_type_name(ct),
            Some(name.as_str()),
        );
        Ok(Hover {
            rect: (r.left, r.top, r.right, r.bottom),
            label,
            pid: pid as u32,
        })
    }

    /// Picks the element under a screen point (physical pixels).
    pub fn pick_at(&self, x: i32, y: i32) -> Result<Pick> {
        let el = self.element_at(x, y)?;
        let raw = read_element(&el)?;
        let mut ancestors = Vec::new();
        let mut top_level = None;
        let mut cut_short = false;
        let mut node = el.clone();
        loop {
            // SAFETY: COM call; an error or a null parent ends the walk.
            let parent = match unsafe { self.walker.GetParentElement(&node) } {
                Ok(p) => p,
                Err(_) => break,
            };
            // SAFETY: COM call comparing two valid elements.
            if unsafe { self.automation.CompareElements(&parent, &self.root) }?.as_bool() {
                top_level = Some(node.clone());
                break;
            }
            if ancestors.len() >= MAX_DEPTH {
                cut_short = true;
                break;
            }
            ancestors.push(read_ancestor(&parent));
            node = parent;
        }
        ancestors.reverse();

        let mut ctx = RawContext {
            process: process_name(raw.pid),
            ..RawContext::default()
        };
        if let Some(win) = &top_level {
            // SAFETY: COM property reads on a valid element.
            unsafe {
                ctx.window_title = win.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                ctx.window_framework = win.CurrentFrameworkId().map(|b| b.to_string()).unwrap_or_default();
            }
        }
        let mut pick = to_pick(&raw, &ancestors, &ctx);
        if cut_short {
            pick.notes
                .push(format!("The path shows the {MAX_DEPTH} nearest ancestors only."));
        }
        Ok(pick)
    }
}

fn text(r: windows::core::Result<BSTR>) -> String {
    r.map(|b| b.to_string()).unwrap_or_default()
}

fn read_ancestor(el: &IUIAutomationElement) -> RawAncestor {
    // SAFETY: COM property reads on a valid element; errors become defaults.
    unsafe {
        RawAncestor {
            control_type: el.CurrentControlType().map(|c| c.0).unwrap_or(0),
            name: text(el.CurrentName()),
            automation_id: text(el.CurrentAutomationId()),
        }
    }
}

fn read_element(el: &IUIAutomationElement) -> Result<RawElement> {
    // SAFETY: COM property reads on a valid element; optional ones fall back
    // to defaults.
    unsafe {
        let r: RECT = el.CurrentBoundingRectangle().unwrap_or_default();
        let mut patterns = Vec::new();
        for (prop, name) in PATTERNS {
            if let Ok(v) = el.GetCurrentPropertyValue(*prop)
                && bool::try_from(&v).unwrap_or(false)
            {
                patterns.push(*name);
            }
        }
        Ok(RawElement {
            control_type: el.CurrentControlType()?.0,
            name: text(el.CurrentName()),
            automation_id: text(el.CurrentAutomationId()),
            class_name: text(el.CurrentClassName()),
            framework_id: text(el.CurrentFrameworkId()),
            localized_control_type: text(el.CurrentLocalizedControlType()),
            help_text: text(el.CurrentHelpText()),
            access_key: text(el.CurrentAccessKey()),
            accelerator_key: text(el.CurrentAcceleratorKey()),
            is_enabled: el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(false),
            is_offscreen: el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false),
            is_keyboard_focusable: el.CurrentIsKeyboardFocusable().map(|b| b.as_bool()).unwrap_or(false),
            has_keyboard_focus: el.CurrentHasKeyboardFocus().map(|b| b.as_bool()).unwrap_or(false),
            patterns,
            rect: (r.left, r.top, r.right, r.bottom),
            pid: el.CurrentProcessId().unwrap_or(0) as u32,
        })
    }
}

/// The executable's file name for a process id, such as `notepad.exe`
/// (never the full path), or an empty string when it cannot be read.
pub fn process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    // SAFETY: opens a query-only handle, reads into a sized buffer, closes the handle.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or_default().to_string()
    }
}
