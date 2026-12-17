//! Controller buttons for the game's own keys, in a mission.
//!
//! A mod hands the keys over where the mission loop asks for one, so they work
//! in a mission and nowhere else: in menus, videos and panels with a key loop
//! of their own the buttons stay what they were, such as Start for Escape.

use super::gamepad;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Keys as the PC's BIOS names them, the form both programs use: the scan code
/// in the high byte, the character in the low one.
const KEY_M: u16 = 0x326d;
const KEY_SPACE: u16 = 0x3920;
const KEY_A: u16 = 0x1e61;
const KEY_F5: u16 = 0x3f00;
const KEY_RETURN: u16 = 0x1c0d;
const KEY_F1: u16 = 0x3b00;

/// What each button does in a mission. Another button is another line here.
const KEYS: &[(u8, u16)] = &[
    (gamepad::BUTTON_START, KEY_M),               // The game's menu.
    (gamepad::BUTTON_WEST, KEY_SPACE),            // Deselects, and selects the last unit again.
    (gamepad::BUTTON_NORTH, KEY_A),               // Groups the units on screen.
    (gamepad::BUTTON_LEFT_SHOULDER, KEY_F5),      // The next unit under attack.
    (gamepad::BUTTON_LEFT_STICK, KEY_RETURN),     // To the fort.
    (gamepad::BUTTON_RIGHT_STICK, KEY_F1),        // The next robot.
];

/// The mission loop asks for a key every frame, 56 ms. When it hasn't for this
/// long, something else is on screen; a key it didn't take in this time is
/// dropped, so it can't turn up after a menu.
const RECENT: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct PadKeys {
    /// When the mission loop last asked.
    asked: Option<Instant>,
    waiting: VecDeque<(u16, Instant)>,
    /// Buttons whose press went to the mission: so does their release.
    held: Vec<u8>,
}

impl PadKeys {
    /// A button went down or up. Whether it was a mission's key, and so means
    /// nothing else.
    pub fn button(&mut self, button: u8, down: bool, now: Instant) -> bool {
        if !down {
            let before = self.held.len();
            self.held.retain(|held| *held != button);
            return self.held.len() != before;
        }
        let Some((_, key)) = KEYS.iter().find(|(bound, _)| *bound == button) else { return false };
        if !self.asked.is_some_and(|asked| now.duration_since(asked) < RECENT) {
            return false;
        }
        self.waiting.push_back((*key, now));
        if !self.held.contains(&button) {
            self.held.push(button);
        }
        true
    }

    /// The mission loop asks for a key, and had none from the keyboard unless
    /// `busy`: the next button's, if one waits.
    pub fn ask(&mut self, busy: bool, now: Instant) -> Option<u16> {
        self.asked = Some(now);
        self.waiting.retain(|(_, pressed)| now.duration_since(*pressed) < RECENT);
        if busy {
            return None;
        }
        self.waiting.pop_front().map(|(key, _)| key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(56);

    #[test]
    fn each_button_is_its_key_in_a_mission() {
        for (button, key) in [(6, KEY_M), (2, KEY_SPACE), (3, KEY_A), (9, KEY_F5), (7, KEY_RETURN), (8, KEY_F1)] {
            let (mut keys, start) = (PadKeys::default(), Instant::now());
            assert_eq!(keys.ask(false, start), None);
            assert!(keys.button(button, true, start));
            assert_eq!(keys.ask(false, start + FRAME), Some(key));
            assert_eq!(keys.ask(false, start + 2 * FRAME), None);
            assert!(keys.button(button, false, start + 3 * FRAME));
            assert!(!keys.button(button, false, start + 3 * FRAME));
        }
    }

    #[test]
    fn outside_a_mission_the_buttons_stay_what_they_were() {
        let (mut keys, start) = (PadKeys::default(), Instant::now());
        assert!(!keys.button(gamepad::BUTTON_START, true, start));
        keys.ask(false, start);
        // A menu opened: the mission no longer asks.
        let later = start + RECENT;
        assert!(!keys.button(gamepad::BUTTON_START, true, later));
        assert!(!keys.button(gamepad::BUTTON_START, false, later));
        assert_eq!(keys.ask(false, later + FRAME), None);
    }

    #[test]
    fn the_mouses_buttons_and_the_d_pad_are_never_keys() {
        let (mut keys, start) = (PadKeys::default(), Instant::now());
        keys.ask(false, start);
        for button in [gamepad::BUTTON_SOUTH, gamepad::BUTTON_EAST, gamepad::BUTTON_DPAD_UP, gamepad::BUTTON_DPAD_LEFT] {
            assert!(!keys.button(button, true, start));
        }
    }

    #[test]
    fn a_button_waits_for_the_keyboard_but_not_for_long() {
        let (mut keys, start) = (PadKeys::default(), Instant::now());
        keys.ask(false, start);
        assert!(keys.button(gamepad::BUTTON_WEST, true, start));
        assert!(keys.button(gamepad::BUTTON_NORTH, true, start));
        assert_eq!(keys.ask(true, start + FRAME), None);
        assert_eq!(keys.ask(false, start + 2 * FRAME), Some(KEY_SPACE));
        assert_eq!(keys.ask(false, start + RECENT), None);
    }
}
