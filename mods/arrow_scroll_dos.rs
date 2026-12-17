//! Scrolls the battlefield with the arrow keys and the controller's D-pad, in
//! `ZED.EXE`: the same code as in `WINZ.EXE`, so see `arrow_scroll.rs`, whose
//! launcher row switches this too. A function's name is its linked address +
//! 0xff0000.

use crate::code::*;
use recomp_runtime::{host, Cpu};

/// Where the mission loop's Up and Down keys return to after paging through
/// the message list (0x18687, 0x18691 linked).
const AFTER_UP_KEY: u32 = 0x100868c;
const AFTER_DOWN_KEY: u32 = 0x1008696;
/// The mouse buttons as the mission loop has them (0xfe968 linked).
const MOUSE_BUTTONS: u32 = 0x10ee968;
const RIGHT_BUTTON: u8 = 2;

fn enabled(cpu: &Cpu) -> bool {
    host::mod_enabled(cpu, "arrow_scroll")
}

/// The scroll step (0x67a5c linked), once a frame in a mission. Windows' edge
/// routines refuse while the right button drags the view; these don't.
pub fn f_01057a5c(cpu: &mut Cpu) {
    if enabled(cpu) && cpu.r8(MOUSE_BUTTONS) & RIGHT_BUTTON == 0 {
        let (x, y) = cpu.host.scroll.direction();
        let saved = (cpu.eax, cpu.ecx, cpu.edx, cpu.ebx, cpu.esi, cpu.edi, cpu.ebp);
        let mut scroll = |routine: fn(&mut Cpu)| {
            cpu.push(0x1057a5c);
            routine(cpu);
        };
        match y {
            -1 => scroll(f_0105771b),
            1 => scroll(f_010577a7),
            _ => {}
        }
        match x {
            -1 => scroll(f_01057830),
            1 => scroll(f_010578bc),
            _ => {}
        }
        (cpu.eax, cpu.ecx, cpu.edx, cpu.ebx, cpu.esi, cpu.edi, cpu.ebp) = saved;
    }
    o_01057a5c(cpu);
}

/// The message list's previous entry (0x4341b linked), not for the Up key.
pub fn f_0103341b(cpu: &mut Cpu) {
    if enabled(cpu) && cpu.r32(cpu.esp) == AFTER_UP_KEY {
        cpu.returned_to = cpu.pop();
        return;
    }
    o_0103341b(cpu);
}

/// The message list's next entry (0x43471 linked), not for the Down key.
pub fn f_01033471(cpu: &mut Cpu) {
    if enabled(cpu) && cpu.r32(cpu.esp) == AFTER_DOWN_KEY {
        cpu.returned_to = cpu.pop();
        return;
    }
    o_01033471(cpu);
}
