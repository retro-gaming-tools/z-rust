//! Written by the recompiler: the hand-written files in `mods/` for this program.
#![allow(warnings)]

#[path = "../../../mods/arrow_scroll.rs"]
pub mod arrow_scroll;
pub use arrow_scroll::*;
#[path = "../../../mods/hires.rs"]
pub mod hires;
pub use hires::*;
#[path = "../../../mods/menu_bar.rs"]
pub mod menu_bar;
pub use menu_bar::*;
#[path = "../../../mods/mouse.rs"]
pub mod mouse;
pub use mouse::*;
#[path = "../../../mods/pad_keys.rs"]
pub mod pad_keys;
pub use pad_keys::*;
#[path = "../../../mods/save_names.rs"]
pub mod save_names;
pub use save_names::*;
