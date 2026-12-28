//! A save without a typed name gets the date and time as its name, which the save
//! page shows from the start, in the DOS version, `ZED.EXE`: see the runtime's `host/save_name.rs`.

use crate::code::*;
use recomp_runtime::host::gamepad::list_page;
use recomp_runtime::host::save_name::{arrows_type_nothing, each_frame, for_save, load_frame, opens, SavePage};
use recomp_runtime::Cpu;

/// From an address as linked to the one here.
const LOADED: u32 = 0xff0000;
const PAGE: SavePage = SavePage {
    field: 0x140cc8 + LOADED,
    slot: 0x140ede + LOADED,
    levels: 0x140ed4 + LOADED,
    names: 0x141134 + LOADED,
    key: 0x140f47 + LOADED,
    typing: 0x140f3d + LOADED,
    empty: 0x1413c4 + LOADED,
    untitled: 0x1410ec + LOADED,
};
/// The scan code of the key pressed last.
const SCAN: u32 = 0x140f48 + LOADED;
/// Where the save page goes on after it has drawn a frame's background. Other pages draw it too.
const SAVE_PAGE_FRAME: u32 = 0x8e298 + LOADED;
/// The same in the load page.
const LOAD_PAGE_FRAME: u32 = 0x8dca1 + LOADED;

/// The save page (0x8e206 linked).
pub fn f_0107e206(cpu: &mut Cpu) {
    opens();
    list_page(cpu, true);
    o_0107e206(cpu);
    list_page(cpu, false);
}

/// The load page (0x8dbeb linked).
pub fn f_0107dbeb(cpu: &mut Cpu) {
    opens();
    list_page(cpu, true);
    o_0107dbeb(cpu);
    list_page(cpu, false);
}

/// The background of a page with a list, the first thing drawn in a frame (0x8ec78 linked).
pub fn f_0107ec78(cpu: &mut Cpu) {
    match cpu.r32(cpu.esp) {
        SAVE_PAGE_FRAME => {
            arrows_type_nothing(cpu, &PAGE, SCAN);
            each_frame(cpu, &PAGE);
        }
        LOAD_PAGE_FRAME => load_frame(cpu, &PAGE),
        _ => {}
    }
    o_0107ec78(cpu);
}

/// The save (0x1c5f8 linked): the slot in al, the kind of file in ah (0 for a mission), the
/// name's address in esi.
pub fn f_0100c5f8(cpu: &mut Cpu) {
    if cpu.eax >> 8 & 0xff == 0 {
        cpu.esi = for_save(cpu, &PAGE, cpu.esi);
    }
    o_0100c5f8(cpu);
}
