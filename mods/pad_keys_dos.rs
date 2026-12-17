//! Gives the controller's free buttons the game's own keys in a mission, in
//! `ZED.EXE`: the same code as in `WINZ.EXE`, so see `pad_keys.rs`. A
//! function's name is its linked address + 0xff0000.

use crate::code::*;
use recomp_runtime::Cpu;
use std::time::Instant;

/// Where the mission loop goes on after asking for a key (0x179ee linked).
const MISSION: u32 = 0x10079ee;
/// Set while a demo plays (0x1cd2f6 linked), which Escape ends.
const DEMO: u32 = 0x11bd2f6;
/// The last key the mission loop took, so that a held Space counts once. Only
/// the keyboard's interrupt clears it. It lies this far from a base the program
/// keeps (0xc0c3e from the one at 0xf4158 linked).
const LAST_KEY_BASE: u32 = 0x10e4158;
const LAST_KEY: u32 = 0x10b0c3e;
const NO_KEY: u8 = 0xff;

/// Takes a key, if there is one (0x6eb1d linked).
pub fn f_0105eb1d(cpu: &mut Cpu) {
    let caller = cpu.r32(cpu.esp);
    o_0105eb1d(cpu);
    if caller != MISSION || cpu.returned_to != MISSION || cpu.r8(DEMO) != 0 {
        return;
    }
    if let Some(key) = cpu.host.pad_keys.ask(cpu.cf, Instant::now()) {
        let last = LAST_KEY.wrapping_add(cpu.r32(LAST_KEY_BASE));
        cpu.w8(last, NO_KEY);
        cpu.eax = key as u32;
        cpu.cf = true;
    }
}
