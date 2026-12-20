//! Windows UI Automation for element-picker: the element under a screen
//! point, read into a [`Pick`](element_picker_core::Pick) with `source:
//! windows` (or `rune` for apps built with the Rune framework, whose element
//! key arrives as the AutomationId and goes to `attributes.key`).
//!
//! On Windows the crate also carries [`desktop`], the small safe layer over
//! Win32 that the element-picker app is built on, so that all of the
//! workspace's `unsafe` code is in this one crate.
//!
//! ```no_run
//! # #[cfg(windows)] {
//! element_picker_uia::desktop::set_dpi_aware();
//! let uia = element_picker_uia::Uia::new().unwrap();
//! let pick = uia.pick_at(400, 300).unwrap();
//! println!("{}", pick.to_markdown());
//! # }
//! ```

mod control_types;
mod convert;

pub use control_types::control_type_name;
pub use convert::{RUNE_FRAMEWORK, RawAncestor, RawContext, RawElement, path_step, to_pick};

#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
mod uia;

#[cfg(windows)]
pub use uia::{Error, Hover, Result, Uia, process_name};
