//! A save without a typed name gets the date and time as its name, which the save
//! page shows from the start, in the Windows version, `WINZ.EXE`: see the runtime's `host/save_name.rs`.

use crate::code::*;
use recomp_runtime::host::gamepad::list_page;
use recomp_runtime::host::save_name::{each_frame, for_save, load_frame, opens, SavePage};
use recomp_runtime::Cpu;

const PAGE: SavePage = SavePage {
    field: 0x5a210c,
    slot: 0x5a2322,
    levels: 0x5a2318,
    names: 0x5ade50,
    key: 0x5a238b,
    typing: 0x5a2381,
    empty: 0x5ae0e0,
    untitled: 0x5ade08,
};
/// Where the save page goes on after it has drawn a frame's background. Other pages draw it too.
const SAVE_PAGE_FRAME: u32 = 0x4385cb;
/// The same in the load page.
const LOAD_PAGE_FRAME: u32 = 0x437fba;

/// The save page.
pub fn f_00438539(cpu: &mut Cpu) {
    opens();
    list_page(cpu, true);
    o_00438539(cpu);
    list_page(cpu, false);
}

/// The load page.
pub fn f_00437f04(cpu: &mut Cpu) {
    opens();
    list_page(cpu, true);
    o_00437f04(cpu);
    list_page(cpu, false);
}

/// The background of a page with a list, the first thing drawn in a frame.
pub fn f_00438fb9(cpu: &mut Cpu) {
    match cpu.r32(cpu.esp) {
        SAVE_PAGE_FRAME => each_frame(cpu, &PAGE),
        LOAD_PAGE_FRAME => load_frame(cpu, &PAGE),
        _ => {}
    }
    o_00438fb9(cpu);
}

/// The save: the slot in al, the kind of file in ah (0 for a mission), the name's address in esi.
pub fn f_0046e8d8(cpu: &mut Cpu) {
    if cpu.eax >> 8 & 0xff == 0 {
        cpu.esi = for_save(cpu, &PAGE, cpu.esi);
    }
    o_0046e8d8(cpu);
}
