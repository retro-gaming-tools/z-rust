//! The PC's hardware, for recompiled DOS programs: the timer chip, the
//! interrupt controller and the keyboard.
//!
//! A DOS game hooks the timer interrupt (8) and the keyboard interrupt (9)
//! and programs the timer's rate itself. Translated code can't be interrupted
//! in the middle, so the runtime runs those handlers at safe points, the
//! backward jumps of the game's loops (see `Cpu::poll`), as often as the
//! hardware would have: the timer at the rate the game set, the keyboard once
//! for each key that went down or up, with its scan code on port 0x60.
//!
//! The same safe points pump the window's input, the sound and the picture,
//! which a Windows program's message loop does for it.

use crate::cpu::Cpu;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

// The watchdog. A DOS program that stops answering (the picture stays as it
// was, keys do nothing) gives no hint in the log, which can't tell the game's
// own loop from a call that never returns. The program's thread stamps the time
// at each of its safe points and says which part of the runtime it is in; a
// thread of its own reads both once a second and writes a line to the log when
// the stamp is old.

/// Where the program's thread is: an index into `PHASES`.
static PHASE: AtomicU8 = AtomicU8::new(0);
/// When the thread last reached a safe point or changed phase, in milliseconds
/// after `START`.
static LAST_SAFE_POINT: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
static WATCHING: Once = Once::new();

const PHASE_GAME: u8 = 0;
const PHASE_VIDEO: u8 = 1;
const PHASE_AUDIO: u8 = 2;
const PHASE_SCRIPT: u8 = 3;
const PHASE_MOUSE: u8 = 4;
const PHASE_KEYBOARD: u8 = 5;
const PHASE_TIMER: u8 = 6;
const PHASES: [&str; 7] = [
    "the game's own code (a loop that never jumps back, or a call that doesn't return)",
    "the picture and window events (showing a frame, or waiting for the display)",
    "the sound mixer",
    "the script's steps",
    "the mouse handler",
    "the game's keyboard handler",
    "the game's timer handler",
];
/// How long without a safe point before the first line, and the later ones that
/// say it still goes on, in seconds.
const STALL_REPORTS: [u64; 3] = [5, 20, 60];

fn enter(phase: u8) {
    let start = START.get_or_init(Instant::now);
    PHASE.store(phase, Ordering::Relaxed);
    LAST_SAFE_POINT.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
}

/// The line to write when the thread has been out of reach for `quiet_ms`, if
/// one is due: `reported` counts the lines written for this stall so far.
fn stall_line(quiet_ms: u64, phase: u8, reported: &mut usize) -> Option<String> {
    let seconds = quiet_ms / 1000;
    if *reported >= STALL_REPORTS.len() || seconds < STALL_REPORTS[*reported] {
        return None;
    }
    *reported += 1;
    let place = PHASES.get(phase as usize).copied().unwrap_or("somewhere unknown");
    Some(format!("watchdog: the game hasn't reached a safe point for {seconds} s; it is in {place}"))
}

fn watch() {
    WATCHING.call_once(|| {
        std::thread::spawn(|| {
            let mut reported = 0;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(start) = START.get() else { continue };
                let quiet = (start.elapsed().as_millis() as u64).saturating_sub(LAST_SAFE_POINT.load(Ordering::Relaxed));
                if let Some(line) = stall_line(quiet, PHASE.load(Ordering::Relaxed), &mut reported) {
                    println!("{line}");
                    crate::runlog::line(&line);
                } else if reported > 0 && quiet < 1000 {
                    reported = 0;
                    println!("watchdog: the game runs again");
                    crate::runlog::line("watchdog: the game runs again");
                }
            }
        });
    });
}

/// The timer chip's clock.
const PIT_HZ: f64 = 1_193_182.0;
/// The BIOS's tick count, which DOS's clock reads.
const BIOS_TICKS: u32 = 0x46c;
/// The BIOS's rate: the timer's slowest, 65536 counts.
const BIOS_PERIOD: Duration = Duration::from_nanos(54_925_400);
/// How far behind the timer may fall before it skips ahead, after a pause.
const FURTHEST_BEHIND: Duration = Duration::from_millis(250);
const TIMER_VECTOR: u8 = 8;
const KEYBOARD_VECTOR: u8 = 9;
const TIMER_IRQ: u8 = 1;
const KEYBOARD_IRQ: u8 = 2;

pub struct Pc {
    /// The timer's count for channel 0, and the low byte of one being written.
    divisor: u32,
    low_byte: Option<u8>,
    next_tick: Instant,
    next_bios_tick: Instant,
    /// The interrupt controller's mask: a set bit holds that line back.
    mask: u8,
    /// Scan codes waiting for the keyboard interrupt, and the one on port 0x60.
    /// Each is due at its time, so a scripted release can come as late as a finger's.
    keys: VecDeque<(u8, Instant)>,
    scancode: u8,
    /// A handler is running; another can't start until it ends.
    in_interrupt: bool,
}

impl Default for Pc {
    fn default() -> Pc {
        Pc {
            divisor: 65536,
            low_byte: None,
            next_tick: Instant::now(),
            next_bios_tick: Instant::now(),
            mask: 0,
            keys: VecDeque::new(),
            scancode: 0,
            in_interrupt: false,
        }
    }
}

impl Pc {
    fn period(&self) -> Duration {
        Duration::from_secs_f64(self.divisor.max(1) as f64 / PIT_HZ)
    }
}

/// A port this module answers, read: `None` for the others.
pub fn read(cpu: &mut Cpu, port: u16) -> Option<u32> {
    let pc = &mut cpu.host.pc;
    Some(match port {
        0x60 => pc.scancode as u32,
        // The keyboard controller's status: a byte waits when one does.
        0x64 => u32::from(pc.keys.front().is_some_and(|&(_, at)| at <= Instant::now())),
        0x61 => 0x20,
        0x21 => pc.mask as u32,
        0x20 | 0xa0 | 0xa1 => 0,
        // The timer's count: near enough, from the time since the last tick.
        0x40 => {
            let left = pc.next_tick.saturating_duration_since(Instant::now()).as_secs_f64() * PIT_HZ;
            (left as u32) & 0xff
        }
        _ => return None,
    })
}

/// A port this module answers, written: false for the others.
pub fn write(cpu: &mut Cpu, port: u16, value: u32) -> bool {
    let pc = &mut cpu.host.pc;
    match port {
        // The timer's control word: a new count for channel 0 follows, low
        // byte first.
        0x43 => {
            if value >> 6 == 0 {
                pc.low_byte = None;
            }
        }
        0x40 => match pc.low_byte.take() {
            None => pc.low_byte = Some(value as u8),
            Some(low) => {
                let count = (value & 0xff) << 8 | low as u32;
                pc.divisor = if count == 0 { 65536 } else { count };
                pc.next_tick = Instant::now() + pc.period();
            }
        },
        0x21 => pc.mask = value as u8,
        // End of interrupt, and the second controller: nothing to do.
        0x20 | 0xa0 | 0xa1 | 0x61 | 0x42 => {}
        _ => return false,
    }
    true
}

/// Queues a key for the keyboard interrupt, from its DirectInput code: the
/// scan code, with 0x80 for keys that send 0xE0 first. A release sets the
/// top bit of the code.
pub fn key(cpu: &mut Cpu, code: usize, down: bool) {
    key_at(cpu, code, down, Instant::now());
}

/// How long a scripted key is held. Games that look at which keys are down
/// once a frame miss a press released a millisecond later, as Z's video
/// player does; a real key is down for 50 ms or more.
pub const SCRIPT_HOLD: Duration = Duration::from_millis(120);

/// `key`, delivered no earlier than `at`. Keys stay in order, so a later one
/// waits behind it.
pub fn key_at(cpu: &mut Cpu, code: usize, down: bool, at: Instant) {
    const EXTENDED: usize = 0x80;
    if code & EXTENDED != 0 {
        cpu.host.pc.keys.push_back((0xe0, at));
    }
    let release = if down { 0 } else { 0x80 };
    cpu.host.pc.keys.push_back(((code & 0x7f) as u8 | release, at));
}

/// Calls the program's handler for an interrupt, as the processor would:
/// the flags, the code selector and a return address on its stack, and the
/// handler's `iretd` takes them off. Registers come back as they were.
fn call_handler(cpu: &mut Cpu, vector: u8) -> bool {
    let Some(&(_, offset)) = cpu.host.dos.vectors.get(&vector) else { return false };
    if offset == 0 {
        return false;
    }
    enter(if vector == KEYBOARD_VECTOR { PHASE_KEYBOARD } else { PHASE_TIMER });
    let saved = super::timers::Registers::of(cpu);
    let flags = cpu.flags();
    cpu.push(flags);
    cpu.push(super::dos::FLAT as u32);
    cpu.push(0);
    cpu.df = false;
    // An interrupt gate turns interrupts off; `iretd` restores them.
    cpu.interrupts_off = true;
    cpu.call(offset);
    saved.restore(cpu);
    cpu.interrupts_off = false;
    true
}

/// Runs the hardware's part: called at the program's safe points, about once
/// a millisecond. Interrupts don't nest, as the processor holds them back
/// while one is handled.
pub fn service(cpu: &mut Cpu) {
    if cpu.host.pc.in_interrupt {
        return;
    }
    cpu.host.pc.in_interrupt = true;
    watch();
    enter(PHASE_VIDEO);
    super::video::pump(cpu);
    enter(PHASE_AUDIO);
    super::audio::pump(cpu);
    // A DOS program has no message loop, so the script's steps run here.
    enter(PHASE_SCRIPT);
    super::script::advance(cpu);
    // Nor does anything else move the pointer for a controller's sticks.
    super::gamepad::advance(cpu);
    // With interrupts off (`cli`), the hardware's interrupts wait for `sti`.
    if cpu.interrupts_off {
        cpu.host.pc.in_interrupt = false;
        enter(PHASE_GAME);
        return;
    }
    enter(PHASE_MOUSE);
    super::mouse::service(cpu);
    let now = Instant::now();

    // The BIOS clock, which DOS's time and some games read.
    while cpu.host.pc.next_bios_tick <= now {
        cpu.host.pc.next_bios_tick += BIOS_PERIOD;
        let ticks = cpu.r32(BIOS_TICKS).wrapping_add(1);
        cpu.w32(BIOS_TICKS, ticks);
    }

    // The keyboard: one scan code per interrupt.
    if cpu.host.pc.mask & KEYBOARD_IRQ == 0 {
        let due = cpu.host.pc.keys.front().is_some_and(|&(_, at)| at <= now);
        if let Some((code, _)) = if due { cpu.host.pc.keys.pop_front() } else { None } {
            cpu.host.pc.scancode = code;
            let called = call_handler(cpu, KEYBOARD_VECTOR);
            if cpu.trace {
                println!("keyboard: scan code {code:02x}, handler {}", if called { "called" } else { "missing" });            }
        }
    }

    // The timer, as often as its count says.
    if cpu.host.pc.mask & TIMER_IRQ == 0 && cpu.host.dos.vectors.contains_key(&TIMER_VECTOR) {
        let period = cpu.host.pc.period();
        if now.saturating_duration_since(cpu.host.pc.next_tick) > FURTHEST_BEHIND {
            cpu.host.pc.next_tick = now;
        }
        while cpu.host.pc.next_tick <= Instant::now() {
            cpu.host.pc.next_tick += period;
            call_handler(cpu, TIMER_VECTOR);
        }
    }
    cpu.host.pc.in_interrupt = false;
    enter(PHASE_GAME);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scan codes waiting for the DOS program after a controller button.
    fn codes_of_button(dos: bool, name: &str) -> Vec<u8> {
        use crate::host::gamepad;
        let mut cpu = crate::cpu::test_cpu();
        cpu.host.timers.dos = dos;
        let button = gamepad::button_named(name).unwrap();
        gamepad::set_button(&mut cpu, button, true);
        gamepad::set_button(&mut cpu, button, false);
        cpu.host.pc.keys.iter().map(|(code, _)| *code).collect()
    }

    #[test]
    fn the_sticks_move_a_dos_programs_pointer() {
        let mut cpu = crate::cpu::test_cpu();
        cpu.host.timers.dos = true;
        cpu.host.pointer = (320, 240);
        // Left stick right, right stick up.
        crate::host::gamepad::set_axis(&mut cpu, 0, 1.0);
        crate::host::gamepad::set_axis(&mut cpu, 3, -1.0);
        std::thread::sleep(Duration::from_millis(60));
        service(&mut cpu);
        let (x, y) = cpu.host.pointer;
        assert!(x > 320 && y < 240, "the pointer is at {x},{y}");
    }

    #[test]
    fn start_and_the_d_pad_reach_a_dos_programs_keyboard() {
        assert_eq!(codes_of_button(true, "start"), [0x01, 0x81]);
        assert_eq!(codes_of_button(true, "up"), [0xe0, 0x48, 0xe0, 0xc8]);
        assert_eq!(codes_of_button(true, "down"), [0xe0, 0x50, 0xe0, 0xd0]);
        assert_eq!(codes_of_button(true, "left"), [0xe0, 0x4b, 0xe0, 0xcb]);
        assert_eq!(codes_of_button(true, "right"), [0xe0, 0x4d, 0xe0, 0xcd]);
        // The click buttons are the mouse's, and a Windows program gets messages.
        assert_eq!(codes_of_button(true, "south"), []);
        assert_eq!(codes_of_button(false, "start"), []);
    }

    #[test]
    fn the_watchdog_stays_quiet_until_a_safe_point_is_long_missed() {
        let mut reported = 0;
        assert_eq!(stall_line(0, PHASE_GAME, &mut reported), None);
        assert_eq!(stall_line(4_999, PHASE_GAME, &mut reported), None);
        assert_eq!(reported, 0);
    }

    #[test]
    fn the_watchdog_says_where_the_thread_is_and_repeats_only_at_longer_stalls() {
        let mut reported = 0;
        let first = stall_line(5_200, PHASE_VIDEO, &mut reported).expect("a line at 5 s");
        assert!(first.contains("5 s") && first.contains("picture"), "{first}");
        // The same stall isn't reported again until the next step.
        assert_eq!(stall_line(6_000, PHASE_VIDEO, &mut reported), None);
        let second = stall_line(20_400, PHASE_KEYBOARD, &mut reported).expect("a line at 20 s");
        assert!(second.contains("20 s") && second.contains("keyboard"), "{second}");
        assert!(stall_line(61_000, PHASE_TIMER, &mut reported).is_some());
        // After the last step it stays quiet however long the stall goes on.
        assert_eq!(stall_line(600_000, PHASE_TIMER, &mut reported), None);
    }

    #[test]
    fn every_phase_has_a_name_and_an_unknown_one_doesnt_panic() {
        assert_eq!(PHASES.len(), PHASE_TIMER as usize + 1);
        let mut reported = 0;
        let line = stall_line(5_000, 200, &mut reported).unwrap();
        assert!(line.contains("somewhere unknown"), "{line}");
    }
}
