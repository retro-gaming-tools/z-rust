//! A controller, working as a mouse. Strategy games like these have too many
//! buttons on screen to map to a controller's, so the left stick moves the
//! pointer, the right stick moves it slowly for small targets, and buttons or
//! triggers click. The game only ever sees mouse messages and keys.

use crate::cpu::Cpu;
use crate::host::video;
use std::time::Instant;

const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_CHAR: u32 = 0x102;
const WM_MOUSEMOVE: u32 = 0x200;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_LBUTTONUP: u32 = 0x202;
const WM_RBUTTONDOWN: u32 = 0x204;
const WM_RBUTTONUP: u32 = 0x205;
const MK_LBUTTON: u32 = 1;
const MK_RBUTTON: u32 = 2;

pub const AXIS_LEFT_TRIGGER: u8 = 4;
pub const AXIS_RIGHT_TRIGGER: u8 = 5;
const TRIGGER_PRESS: f32 = 0.5;
const TRIGGER_RELEASE: f32 = 0.3;
pub const BUTTON_SOUTH: u8 = 0;
pub const BUTTON_EAST: u8 = 1;
pub const BUTTON_WEST: u8 = 2;
pub const BUTTON_NORTH: u8 = 3;
pub const BUTTON_START: u8 = 6;
pub const BUTTON_LEFT_STICK: u8 = 7;
pub const BUTTON_RIGHT_STICK: u8 = 8;
pub const BUTTON_LEFT_SHOULDER: u8 = 9;
const BUTTON_BACK: u8 = 4;
const BUTTON_RIGHT_SHOULDER: u8 = 10;
pub const BUTTON_DPAD_UP: u8 = 11;
pub const BUTTON_DPAD_DOWN: u8 = 12;
pub const BUTTON_DPAD_LEFT: u8 = 13;
pub const BUTTON_DPAD_RIGHT: u8 = 14;
const KEY_RETURN: u32 = 0x0d;
const KEY_ESCAPE: u32 = 0x1b;
const KEY_LEFT: u32 = 0x25;
const KEY_UP: u32 = 0x26;
const KEY_RIGHT: u32 = 0x27;
const KEY_DOWN: u32 = 0x28;

/// Worn sticks don't quite centre, so small readings count as none.
const DEAD_ZONE: f32 = 0.18;
/// Pixels a second at full tilt, for the left stick and the right stick.
const SPEEDS: [f32; 2] = [420.0, 90.0];
/// Longer gaps are a stall, which shouldn't throw the pointer across the screen.
const LONGEST_STEP: f32 = 0.1;

pub struct Pad {
    /// Each stick's x and y, from -1 to 1.
    pub sticks: [[f32; 2]; 2],
    /// Whether the left and right triggers are pressed.
    triggers: [bool; 2],
    last: Instant,
    /// Fractions of a pixel carried over, so slow movement still moves.
    leftover: [f32; 2],
    held: u32,
    /// Whether one of the game's pages with a list is open, where Enter is its Ok.
    list_page: bool,
    /// Whether the D-pad chose a line there since the pointer last moved.
    line_chosen: bool,
    /// Whether the button that clicks went down as Enter: so does its release.
    enter_held: bool,
}

impl Default for Pad {
    fn default() -> Pad {
        Pad { sticks: [[0.0; 2]; 2], triggers: [false; 2], last: Instant::now(), leftover: [0.0; 2], held: 0, list_page: false, line_chosen: false, enter_held: false }
    }
}

impl Pad {
    /// The mouse buttons the controller holds down, as Windows' MK_ flags.
    pub fn held_buttons(&self) -> u32 {
        self.held
    }
}

/// Past the dead zone, a squared curve gives fine control near the centre.
fn curve(value: f32) -> f32 {
    let beyond = ((value.abs() - DEAD_ZONE) / (1.0 - DEAD_ZONE)).clamp(0.0, 1.0);
    value.signum() * beyond * beyond
}

/// Records an axis, numbered as SDL does: left x and y, right x and y, then the
/// left and right triggers.
pub fn set_axis(cpu: &mut Cpu, axis: u8, value: f32) {
    match axis {
        0..=3 => cpu.host.pad.sticks[(axis / 2) as usize][(axis % 2) as usize] = value,
        AXIS_LEFT_TRIGGER => set_trigger(cpu, 0, BUTTON_EAST, value),
        AXIS_RIGHT_TRIGGER => set_trigger(cpu, 1, BUTTON_SOUTH, value),
        _ => {}
    }
}

/// How far a stick goes to count as one step in a menu, and how far back it
/// comes before it can make another.
const STEP_PRESS: f32 = 0.5;
const STEP_RELEASE: f32 = 0.3;

/// The sticks in the port's own menus, where a push of either is one press of
/// the d-pad.
#[derive(Default)]
pub struct StickSteps {
    sticks: [[f32; 2]; 2],
    pushed: [bool; 2],
}

impl StickSteps {
    /// The way to go, across and down, when an axis makes a new push.
    fn turn(&mut self, axis: u8, value: f32) -> Option<(i32, i32)> {
        let (stick, along) = ((axis / 2) as usize, (axis % 2) as usize);
        self.sticks.get_mut(stick)?[along] = value;
        if self.pushed[stick] {
            self.pushed[stick] = self.sticks[stick].iter().any(|value| value.abs() >= STEP_RELEASE);
            return None;
        }
        if value.abs() < STEP_PRESS {
            return None;
        }
        self.pushed[stick] = true;
        let way = value.signum() as i32;
        Some(if along == 0 { (way, 0) } else { (0, way) })
    }
}

/// An axis moved while one of the port's menus is open: the step it makes
/// there. Where the sticks are is kept for the game, so that one let go in the
/// menu doesn't go on moving the pointer after it.
pub fn menu_axis(cpu: &mut Cpu, steps: &mut StickSteps, axis: u8, value: f32) -> Option<(i32, i32)> {
    if axis < AXIS_LEFT_TRIGGER {
        set_axis(cpu, axis, value);
    }
    steps.turn(axis, value)
}

/// A trigger is a button with two thresholds, so a finger resting near one
/// doesn't click over and over.
fn set_trigger(cpu: &mut Cpu, index: usize, button: u8, value: f32) {
    let held = cpu.host.pad.triggers[index];
    let down = value >= if held { TRIGGER_RELEASE } else { TRIGGER_PRESS };
    if down != held {
        cpu.host.pad.triggers[index] = down;
        set_button(cpu, button, down);
    }
}

/// Moves the pointer for the time since the last call.
pub fn advance(cpu: &mut Cpu) {
    let pad = &mut cpu.host.pad;
    let now = Instant::now();
    let elapsed = (now - pad.last).as_secs_f32().min(LONGEST_STEP);
    pad.last = now;
    let mut whole = [0i32; 2];
    for axis in 0..2 {
        let wanted: f32 = (0..2).map(|stick| curve(pad.sticks[stick][axis]) * SPEEDS[stick] * elapsed).sum();
        let total = pad.leftover[axis] + wanted;
        whole[axis] = total.trunc() as i32;
        pad.leftover[axis] = total.fract();
    }
    if whole == [0, 0] {
        return;
    }
    pad.line_chosen = false;
    let (x, y) = cpu.host.pointer;
    let (width, height) = super::ddraw::picture_size(cpu);
    let x = (x as i32 + whole[0]).clamp(0, width as i32 - 1) as u32;
    let y = (y as i32 + whole[1]).clamp(0, height as i32 - 1) as u32;
    cpu.host.pointer = (x, y);
    let held = video::held_keys(cpu);
    cpu.host.post((WM_MOUSEMOVE, held, x | (y << 16)));
}

/// One of the game's pages with a list of lines and an Ok button opens or closes. There
/// the D-pad chooses a line, and the button that clicks then presses Ok: a click where the
/// pointer happens to be, mostly beside the page, would close it (user, 2026-12-28).
pub fn list_page(cpu: &mut Cpu, open: bool) {
    cpu.host.pad.list_page = open;
    cpu.host.pad.line_chosen = false;
}

/// Presses a key or lets it go, for a game that reads messages and for a DOS program,
/// which gets none and reads the keyboard from its interrupt.
fn send_key(cpu: &mut Cpu, key: u32, down: bool) {
    cpu.host.post((if down { WM_KEYDOWN } else { WM_KEYUP }, key, 0));
    if down && key == KEY_RETURN {
        // As the keyboard does: this key is a character as well.
        cpu.host.post((WM_CHAR, key, 0));
    }
    if cpu.host.timers.dos {
        if let Some(code) = super::dinput::code_of_virtual_key(key) {
            super::pc::key(cpu, code, down);
        }
    }
}

/// Handles a controller button going down or up.
pub fn set_button(cpu: &mut Cpu, button: u8, down: bool) {
    if button == BUTTON_RIGHT_SHOULDER {
        if down {
            video::toggle_stats(cpu);
        }
        return;
    }
    // Back (Select, View) opens the game's menu, where Windows had a menu bar.
    if button == BUTTON_BACK {
        if !down {
            cpu.host.menu_wanted = true;
        }
        return;
    }
    // In a mission, some buttons are the game's own keys.
    if cpu.host.pad_keys.button(button, down, Instant::now()) {
        return;
    }
    let pad = &mut cpu.host.pad;
    if button == BUTTON_SOUTH && if down { pad.list_page && pad.line_chosen } else { pad.enter_held } {
        pad.enter_held = down;
        send_key(cpu, KEY_RETURN, down);
        return;
    }
    if down && pad.list_page && matches!(button, BUTTON_DPAD_UP | BUTTON_DPAD_DOWN) {
        pad.line_chosen = true;
    }
    let (x, y) = cpu.host.pointer;
    let position = x | (y << 16);
    let mouse = |pressed, released, flag| (if down { pressed } else { released }, flag);
    let click = match button {
        BUTTON_SOUTH => Some(mouse(WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON)),
        BUTTON_EAST => Some(mouse(WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON)),
        _ => None,
    };
    if let Some((message, flag)) = click {
        let pad = &mut cpu.host.pad;
        pad.held = if down { pad.held | flag } else { pad.held & !flag };
        let held = video::held_keys(cpu);
        cpu.host.post((message, held, position));
        return;
    }
    let key = match button {
        BUTTON_START => KEY_ESCAPE,
        BUTTON_DPAD_UP => KEY_UP,
        BUTTON_DPAD_DOWN => KEY_DOWN,
        BUTTON_DPAD_LEFT => KEY_LEFT,
        BUTTON_DPAD_RIGHT => KEY_RIGHT,
        _ => return,
    };
    send_key(cpu, key, down);
}

/// The button a script step names: `pad:start`, `paddown:up`.
pub fn button_named(name: &str) -> Option<u8> {
    Some(match name {
        "south" => BUTTON_SOUTH,
        "east" => BUTTON_EAST,
        "west" => BUTTON_WEST,
        "north" => BUTTON_NORTH,
        "lb" => BUTTON_LEFT_SHOULDER,
        "leftstick" => BUTTON_LEFT_STICK,
        "rightstick" => BUTTON_RIGHT_STICK,
        "start" => BUTTON_START,
        "up" => BUTTON_DPAD_UP,
        "down" => BUTTON_DPAD_DOWN,
        "left" => BUTTON_DPAD_LEFT,
        "right" => BUTTON_DPAD_RIGHT,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_push_of_either_stick_is_one_step_in_a_menu() {
        let mut cpu = crate::cpu::test_cpu();
        let mut steps = StickSteps::default();
        let mut turn = |axis, value| menu_axis(&mut cpu, &mut steps, axis, value);
        // Left stick down: one step, however long it's held or wobbles.
        assert_eq!(turn(1, 0.2), None);
        assert_eq!(turn(1, 0.6), Some((0, 1)));
        assert_eq!(turn(1, 1.0), None);
        assert_eq!(turn(0, 0.7), None);
        assert_eq!(turn(1, 0.4), None);
        // Both its axes have to come back before the next.
        assert_eq!(turn(1, 0.0), None);
        assert_eq!(turn(1, -0.9), None);
        assert_eq!(turn(1, 0.0), None);
        assert_eq!(turn(0, 0.0), None);
        assert_eq!(turn(1, -0.9), Some((0, -1)));
        // The right stick counts on its own, and triggers don't step.
        assert_eq!(turn(2, 0.8), Some((1, 0)));
        assert_eq!(turn(AXIS_RIGHT_TRIGGER, 1.0), None);
    }

    #[test]
    fn start_is_escape_except_in_a_mission() {
        let mut cpu = crate::cpu::test_cpu();
        set_button(&mut cpu, BUTTON_START, true);
        set_button(&mut cpu, BUTTON_START, false);
        let escape = [(WM_KEYDOWN, KEY_ESCAPE, 0), (WM_KEYUP, KEY_ESCAPE, 0)];
        assert_eq!(cpu.host.messages, escape);
        cpu.host.messages.clear();
        cpu.host.pad_keys.ask(false, Instant::now());
        set_button(&mut cpu, BUTTON_START, true);
        set_button(&mut cpu, BUTTON_START, false);
        assert!(cpu.host.messages.is_empty());
        assert_eq!(cpu.host.pad_keys.ask(false, Instant::now()).map(|key| key as u8), Some(b'm'));
    }

    /// What a press and release of a button sends.
    fn sent(cpu: &mut Cpu, button: u8) -> Vec<u32> {
        cpu.host.messages.clear();
        set_button(cpu, button, true);
        set_button(cpu, button, false);
        cpu.host.messages.iter().map(|message| message.0).collect()
    }

    #[test]
    fn a_presses_ok_after_the_d_pad_chose_a_line() {
        const CLICK: [u32; 2] = [WM_LBUTTONDOWN, WM_LBUTTONUP];
        const ENTER: [u32; 3] = [WM_KEYDOWN, WM_CHAR, WM_KEYUP];
        let mut cpu = crate::cpu::test_cpu();
        // Without such a page the D-pad changes nothing.
        sent(&mut cpu, BUTTON_DPAD_DOWN);
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), CLICK);
        list_page(&mut cpu, true);
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), CLICK);
        sent(&mut cpu, BUTTON_DPAD_DOWN);
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), ENTER);
        assert_eq!(cpu.host.messages[0], (WM_KEYDOWN, KEY_RETURN, 0));
        // The question before a save is replaced: once more.
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), ENTER);
        // Left and right choose no line.
        list_page(&mut cpu, true);
        sent(&mut cpu, BUTTON_DPAD_LEFT);
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), CLICK);
    }

    #[test]
    fn enter_is_let_go_after_its_page_has_closed() {
        let mut cpu = crate::cpu::test_cpu();
        list_page(&mut cpu, true);
        sent(&mut cpu, BUTTON_DPAD_UP);
        cpu.host.messages.clear();
        set_button(&mut cpu, BUTTON_SOUTH, true);
        list_page(&mut cpu, false);
        set_button(&mut cpu, BUTTON_SOUTH, false);
        assert_eq!(cpu.host.messages.iter().last(), Some(&(WM_KEYUP, KEY_RETURN, 0)));
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), [WM_LBUTTONDOWN, WM_LBUTTONUP]);
    }

    #[test]
    fn the_stick_takes_the_button_back_for_the_pointer() {
        let mut cpu = crate::cpu::test_cpu();
        list_page(&mut cpu, true);
        sent(&mut cpu, BUTTON_DPAD_UP);
        cpu.host.pointer = (0, 0);
        set_axis(&mut cpu, 0, 1.0);
        cpu.host.pad.last = Instant::now() - std::time::Duration::from_millis(100);
        advance(&mut cpu);
        assert_eq!(sent(&mut cpu, BUTTON_SOUTH), [WM_LBUTTONDOWN, WM_LBUTTONUP]);
    }

    #[test]
    fn a_stick_let_go_in_a_menu_is_let_go_for_the_game() {
        let mut cpu = crate::cpu::test_cpu();
        set_axis(&mut cpu, 0, 1.0);
        menu_axis(&mut cpu, &mut StickSteps::default(), 0, 0.0);
        assert_eq!(cpu.host.pad.sticks, [[0.0; 2]; 2]);
    }
}
