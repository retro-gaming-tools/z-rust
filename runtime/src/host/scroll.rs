//! Scrolling the view with keys and controller buttons, for the mods
//! `arrow_scroll.rs` (Windows) and `arrow_scroll_dos.rs`.
//!
//! Each direction has a list of controls, and holding any one of them scrolls.
//! Another key needs only another entry in its list.
//!
//! What's held is kept here, apart from DirectInput's state: there a D-pad
//! press and the arrow key are the same key, so letting go of one would let go
//! of both, and a release waits until the game reads its device, which a DOS
//! program never does.

use super::dinput::{code_of_scancode, code_of_virtual_key};
use super::gamepad::{BUTTON_DPAD_DOWN, BUTTON_DPAD_LEFT, BUTTON_DPAD_RIGHT, BUTTON_DPAD_UP};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    /// A key, by its DirectInput code (see `dinput::code_of_scancode`).
    Key(usize),
    /// A controller button, by SDL's number.
    Pad(u8),
}

const KEY_UP: usize = 0xc8;
const KEY_DOWN: usize = 0xd0;
const KEY_LEFT: usize = 0xcb;
const KEY_RIGHT: usize = 0xcd;

const UP: &[Control] = &[Control::Key(KEY_UP), Control::Pad(BUTTON_DPAD_UP)];
const DOWN: &[Control] = &[Control::Key(KEY_DOWN), Control::Pad(BUTTON_DPAD_DOWN)];
const LEFT: &[Control] = &[Control::Key(KEY_LEFT), Control::Pad(BUTTON_DPAD_LEFT)];
const RIGHT: &[Control] = &[Control::Key(KEY_RIGHT), Control::Pad(BUTTON_DPAD_RIGHT)];

/// The keys and controller buttons that are down.
#[derive(Default)]
pub struct Held(Vec<Control>);

impl Held {
    fn set(&mut self, control: Control, down: bool) {
        self.0.retain(|held| *held != control);
        if down {
            self.0.push(control);
        }
    }

    /// A key of the real keyboard, by its SDL scancode.
    pub fn key(&mut self, scancode: u32, down: bool) {
        if let Some(code) = code_of_scancode(scancode) {
            self.set(Control::Key(code), down);
        }
    }

    /// A script's key, by its Windows virtual key.
    pub fn virtual_key(&mut self, key: u32, down: bool) {
        if let Some(code) = code_of_virtual_key(key) {
            self.set(Control::Key(code), down);
        }
    }

    pub fn button(&mut self, button: u8, down: bool) {
        self.set(Control::Pad(button), down);
    }

    /// A controller is gone, and with it the releases of its buttons.
    pub fn controller_removed(&mut self) {
        self.0.retain(|held| !matches!(held, Control::Pad(_)));
    }

    fn any(&self, controls: &[Control]) -> bool {
        controls.iter().any(|control| self.0.contains(control))
    }

    /// Where the player scrolls: -1 left or up, 1 right or down, 0 neither.
    /// Opposite directions cancel out.
    pub fn direction(&self) -> (i32, i32) {
        let axis = |back, on| self.any(on) as i32 - self.any(back) as i32;
        (axis(LEFT, RIGHT), axis(UP, DOWN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCANCODES: [(u32, (i32, i32)); 4] = [(82, (0, -1)), (81, (0, 1)), (80, (-1, 0)), (79, (1, 0))];
    const BUTTONS: [(u8, (i32, i32)); 4] = [(11, (0, -1)), (12, (0, 1)), (13, (-1, 0)), (14, (1, 0))];

    #[test]
    fn each_arrow_and_d_pad_direction_scrolls_until_released() {
        let mut held = Held::default();
        for (scancode, wanted) in SCANCODES {
            held.key(scancode, true);
            // The keyboard repeats a held key's press.
            held.key(scancode, true);
            assert_eq!(held.direction(), wanted);
            held.key(scancode, false);
            assert_eq!(held.direction(), (0, 0));
        }
        for (button, wanted) in BUTTONS {
            held.button(button, true);
            assert_eq!(held.direction(), wanted);
            held.button(button, false);
            assert_eq!(held.direction(), (0, 0));
        }
    }

    #[test]
    fn any_control_of_a_direction_keeps_scrolling() {
        let mut held = Held::default();
        held.key(79, true);
        held.button(14, true);
        assert_eq!(held.direction(), (1, 0));
        held.button(14, false);
        assert_eq!(held.direction(), (1, 0));
        held.key(79, false);
        assert_eq!(held.direction(), (0, 0));
    }

    #[test]
    fn two_directions_scroll_diagonally_and_opposite_ones_cancel() {
        let mut held = Held::default();
        held.key(82, true);
        held.button(13, true);
        assert_eq!(held.direction(), (-1, -1));
        held.key(79, true);
        assert_eq!(held.direction(), (0, -1));
    }

    #[test]
    fn a_removed_controller_lets_go_but_not_the_keyboard() {
        let mut held = Held::default();
        held.button(11, true);
        held.key(80, true);
        held.controller_removed();
        assert_eq!(held.direction(), (-1, 0));
    }

    #[test]
    fn other_keys_dont_scroll() {
        let mut held = Held::default();
        // W, A, S and D, the keypad's 8, and the A button.
        for scancode in [26, 4, 22, 7, 96] {
            held.key(scancode, true);
        }
        held.button(0, true);
        assert_eq!(held.direction(), (0, 0));
    }
}
