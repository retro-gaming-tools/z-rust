//! Written by the recompiler: the hand-written files in `mods/` for this program.
#![allow(warnings)]

#[path = "../../../mods/arrow_scroll.rs"]
pub mod arrow_scroll;
pub use arrow_scroll::*;
#[path = "../../../mods/mouse.rs"]
pub mod mouse;
pub use mouse::*;
#[path = "../../../mods/pad_keys.rs"]
pub mod pad_keys;
pub use pad_keys::*;
