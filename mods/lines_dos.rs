//! 640x480 missions for the DOS version, `ZED.EXE`.
//!
//! The game holds two SVGA modes, 640x400 and 640x480, and draws its missions
//! to the height at 0xf412c: the view, the panel, the bar and its click zones,
//! and the scroll limits all follow it. Nothing in the game chooses 480 lines,
//! though: the defaults (0x46708 linked, 0x1036708 here) always say 400.
//!
//! `--resolution=640x480`, or the launcher's Resolution row, hands the size
//! over as `RECOMP_RESOLUTION`; the defaults then say 480. The DOS version has
//! no larger size, so any other size asked for (the Windows version's, kept
//! from the launcher) means 480 lines too.
//!
//! Title, loading and win screens are 320x200 and videos have their own mode:
//! none of them reads this height.

use crate::code::*;
use recomp_runtime::Cpu;

/// The height of the SVGA mode missions use. Linked address + 0xff0000.
const SVGA_LINES: u32 = 0xf412c + 0xff0000;

/// The lines a mission gets for the size asked for, `None` for the game's own 400.
fn lines_for(asked: Option<&str>) -> Option<u32> {
    let (width, height) = asked?.split_once('x')?;
    let (width, height): (u32, u32) = (width.parse().ok()?, height.parse().ok()?);
    (width >= 640 && height >= 480).then_some(480)
}

pub fn f_01036708(cpu: &mut Cpu) {
    o_01036708(cpu);
    if let Some(lines) = lines_for(std::env::var("RECOMP_RESOLUTION").ok().as_deref()) {
        println!("resolution: missions have {lines} lines");
        cpu.w32(SVGA_LINES, lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_size_the_dos_game_keeps_its_400_lines() {
        assert_eq!(lines_for(None), None);
        assert_eq!(lines_for(Some("640x400")), None);
        assert_eq!(lines_for(Some("big")), None);
    }

    #[test]
    fn any_larger_size_gives_the_dos_game_480_lines() {
        for asked in ["640x480", "800x600", "1280x960"] {
            assert_eq!(lines_for(Some(asked)), Some(480), "{asked}");
        }
    }
}
