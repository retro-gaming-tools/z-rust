//! The menu bar of `WINZ.EXE` opens only on the title picture. During a mission or a film
//! the game ignores what is picked there, and the mission has a menu of its own, with
//! Load Game and Quit Game (user, 2026-12-28).

use crate::code::*;
use recomp_runtime::Cpu;

/// Not 0 while the window procedure takes no menu command (`0x41130f`).
const PLAYING: u32 = 0x5de980;

/// Fills the bar's Load Game list from the saves: at the program's start, and on the way
/// back to the title picture.
pub fn f_0040e030(cpu: &mut Cpu) {
    cpu.host.menu_ignored = Some(PLAYING);
    o_0040e030(cpu);
}
