//! Gives the controller's free buttons the game's own keys in a mission, in
//! `WINZ.EXE`. `pad_keys_dos.rs` does the same for `ZED.EXE`. Which button is
//! which key is in the runtime's `host/pad_keys.rs`. It's part of the
//! controller support, so it has no launcher row.
//!
//! The game takes every key through one routine, which answers with the carry
//! flag set and the key in AX. The mission loop calls it from one place, so a
//! button's key is given there and can't reach a menu or a name being typed.

use crate::code::*;
use recomp_runtime::Cpu;
use std::time::Instant;

/// Where the mission loop goes on after asking for a key.
const MISSION: u32 = 0x42b30a;
/// Set while a demo plays, which Escape ends: the buttons stay what they were.
const DEMO: u32 = 0x5791c8;

/// Takes a key, if there is one.
pub fn f_0041c122(cpu: &mut Cpu) {
    let caller = cpu.r32(cpu.esp);
    o_0041c122(cpu);
    if caller != MISSION || cpu.returned_to != MISSION || cpu.r8(DEMO) != 0 {
        return;
    }
    if let Some(key) = cpu.host.pad_keys.ask(cpu.cf, Instant::now()) {
        cpu.eax = key as u32;
        cpu.cf = true;
    }
}
