//! launcher-advanced: Scroll with arrows / D-pad
//!
//! Scrolls the battlefield with the arrow keys and the controller's D-pad, in
//! `WINZ.EXE`. `arrow_scroll_dos.rs` does the same for `ZED.EXE`, under this
//! file's launcher row. Which keys scroll is in the runtime's `host/scroll.rs`.
//!
//! The game scrolls at the screen's edges with four small routines, one per
//! direction, which its mission loop's hot zones call. They speed the view up
//! and refuse while a menu or panel is in the way; the scroll step (0x4188be)
//! then moves the view once a frame, within the map, and slows it down. So a
//! held key only has to call the edge's routine before each step.

use crate::code::*;
use recomp_runtime::{host, Cpu};

/// Where the mission loop's Up and Down keys return to after paging through
/// the message list (0x42c110, 0x42c11a). A click opens the list from
/// elsewhere, and that stays.
const AFTER_UP_KEY: u32 = 0x42c115;
const AFTER_DOWN_KEY: u32 = 0x42c11f;

fn enabled(cpu: &Cpu) -> bool {
    host::mod_enabled(cpu, "arrow_scroll")
}

/// The scroll step, once a frame in a mission.
pub fn f_004188be(cpu: &mut Cpu) {
    if enabled(cpu) {
        let (x, y) = cpu.host.scroll.direction();
        let saved = (cpu.eax, cpu.ecx, cpu.edx, cpu.ebx, cpu.esi, cpu.edi, cpu.ebp);
        let mut scroll = |routine: fn(&mut Cpu)| {
            cpu.push(0x4188be);
            routine(cpu);
        };
        match y {
            -1 => scroll(f_00418558),
            1 => scroll(f_004185eb),
            _ => {}
        }
        match x {
            -1 => scroll(f_0041867b),
            1 => scroll(f_0041870e),
            _ => {}
        }
        (cpu.eax, cpu.ecx, cpu.edx, cpu.ebx, cpu.esi, cpu.edi, cpu.ebp) = saved;
    }
    if super::hires::follow_step(cpu) {
        cpu.returned_to = cpu.pop();
        return;
    }
    o_004188be(cpu);
    super::hires::limit_scroll(cpu);
}

/// The message list's previous entry: not for the Up key while it scrolls.
pub fn f_00447023(cpu: &mut Cpu) {
    if enabled(cpu) && cpu.r32(cpu.esp) == AFTER_UP_KEY {
        cpu.returned_to = cpu.pop();
        return;
    }
    o_00447023(cpu);
}

/// The message list's next entry, for the Down key.
pub fn f_00447079(cpu: &mut Cpu) {
    if enabled(cpu) && cpu.r32(cpu.esp) == AFTER_DOWN_KEY {
        cpu.returned_to = cpu.pop();
        return;
    }
    o_00447079(cpu);
}
