//! A name for a save the player typed none for, such as with a controller only
//! (user, 2026-12-28): the date and time, "28 Dec 14:32". The games' save lists
//! already show the level in front of the name.
//!
//! The original writes "Untitled" for an empty slot, and only in English: other
//! languages keep the text of the empty slot. Several such saves look the same.
//!
//! The name stands in the save page's field as soon as a slot is chosen (user,
//! 2026-12-28), and the first key typed replaces it.

use crate::sys::{local_time, LocalTime};
use crate::Cpu;
use std::sync::Mutex;

/// The bytes the games copy between a slot and the save page's name field.
const FIELD: u32 = 16;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Where a game's save page keeps what it knows about the name.
pub struct SavePage {
    /// The name field, `FIELD` bytes.
    pub field: u32,
    /// The chosen slot, a byte.
    pub slot: u32,
    /// A byte for each slot: the level of its save, or `NO_SAVE`.
    pub levels: u32,
    /// The address of each slot's name.
    pub names: u32,
    /// The key pressed last, as a character.
    pub key: u32,
    /// 16 bits that aren't 0 while the field takes keys.
    pub typing: u32,
    /// Holds the address of an empty slot's text, in the game's language.
    pub empty: u32,
    /// Holds the address of the name the original gives such a save.
    pub untitled: u32,
}

const NO_SAVE: u8 = 0xff;
const BACKSPACE: u8 = 8;
/// The scan codes of up, left, right and down, on the number pad 8, 4, 6 and 2.
const ARROWS: [u8; 4] = [0x48, 0x4b, 0x4d, 0x50];

/// What the port remembers of the open save page.
struct Open {
    /// The slot chosen in the last frame; none before the first.
    slot: Option<u32>,
    /// Whether the player changed the field for that slot.
    edited: bool,
}

static OPEN: Mutex<Open> = Mutex::new(Open::NEW);

impl Open {
    const NEW: Open = Open { slot: None, edited: false };
}

/// Always 12 characters, all of which the games' small font has.
fn name_for(time: &LocalTime) -> Option<String> {
    let month = MONTHS.get((time.month as usize).checked_sub(1)?)?;
    Some(format!("{:02} {month} {:02}:{:02}", time.day, time.hour, time.minute))
}

/// Whether a name is one of ours. A player can't type one: the games take no colon.
fn is_automatic(name: &[u8]) -> bool {
    let digits = |at: usize| name[at].is_ascii_digit() && name[at + 1].is_ascii_digit();
    name.len() == 12 && digits(0) && digits(7) && digits(10) && name[2] == b' ' && name[6] == b' ' && name[9] == b':' && MONTHS.iter().any(|month| month.as_bytes() == &name[3..6])
}

/// The text at an address, up to its 0 or the field's length.
fn text_at(cpu: &Cpu, at: u32) -> Vec<u8> {
    (0..FIELD).map(|index| cpu.r8(at + index)).take_while(|byte| *byte != 0).collect()
}

fn write(cpu: &mut Cpu, at: u32, text: &[u8]) {
    for index in 0..FIELD {
        cpu.w8(at + index, text.get(index as usize).copied().unwrap_or(0));
    }
}

/// Whether the player gave no such name: an empty slot's text, or a name of ours. The
/// game's own flag for a typed character doesn't tell: it stays set from one save to the next.
fn unnamed(cpu: &Cpu, page: &SavePage, text: &[u8]) -> bool {
    is_automatic(text) || text == text_at(cpu, cpu.r32(page.empty))
}

/// The address of the name to save under: `name`, or the field with our name in it.
fn choose(cpu: &mut Cpu, page: &SavePage, name: u32, automatic: Option<String>) -> u32 {
    let Some(automatic) = automatic else { return name };
    let text = text_at(cpu, name);
    if name != cpu.r32(page.untitled) && !text.is_empty() && !unnamed(cpu, page, &text) {
        return name;
    }
    write(cpu, page.field, automatic.as_bytes());
    page.field
}

/// What a click on a slot puts into the field: its save's name, or the empty slot's text.
fn own_name(cpu: &Cpu, page: &SavePage, slot: u32) -> Vec<u8> {
    let from = if cpu.r8(page.levels + slot) == NO_SAVE { cpu.r32(page.empty) } else { cpu.r32(page.names + slot * 4) };
    text_at(cpu, from)
}

/// Lets the load page's field follow the arrow keys, which leave the last slot's name in it.
/// A field that holds anything else stays as it is.
fn follow(cpu: &mut Cpu, page: &SavePage, open: &mut Open) {
    let slot = cpu.r8(page.slot) as u32;
    let before = open.slot.replace(slot);
    if before.is_some_and(|before| before != slot && text_at(cpu, page.field) == own_name(cpu, page, before)) {
        let own = own_name(cpu, page, slot);
        write(cpu, page.field, &own);
    }
}

/// Whether the games' name fields take a key.
fn takes(key: u8) -> bool {
    matches!(key, b'a'..=b'z' | b'0'..=b'9' | b'.' | b' ' | b',' | BACKSPACE)
}

/// Keeps the field right for the chosen slot, before the game draws it and takes the key.
fn show(cpu: &mut Cpu, page: &SavePage, open: &mut Open, automatic: Option<String>) {
    let slot = cpu.r8(page.slot) as u32;
    if open.slot != Some(slot) {
        // A click on a slot puts its name into the field, but the arrow keys leave the last one's.
        open.slot = Some(slot);
        let own = own_name(cpu, page, slot);
        if !open.edited || text_at(cpu, page.field) == own {
            write(cpu, page.field, &own);
            open.edited = false;
        }
    }
    let edits = cpu.r16(page.typing) != 0 && takes(cpu.r8(page.key));
    let shown = text_at(cpu, page.field);
    if unnamed(cpu, page, &shown) {
        if edits {
            write(cpu, page.field, b"");
        } else if let Some(automatic) = automatic {
            write(cpu, page.field, automatic.as_bytes());
        }
    }
    open.edited |= edits;
}

/// The DOS game takes an arrow key for its digit on the number pad as well: pressing up
/// typed an 8 into the name. With this it only moves. `scan` holds the key's scan code.
pub fn arrows_type_nothing(cpu: &mut Cpu, page: &SavePage, scan: u32) {
    if ARROWS.contains(&cpu.r8(scan)) {
        cpu.w8(page.key, 0);
    }
}

fn now() -> Option<String> {
    local_time().as_ref().and_then(name_for)
}

/// For the start of the game's save page or load page.
pub fn opens() {
    *OPEN.lock().unwrap() = Open::NEW;
}

/// For each frame of the save page, once the game has read the key and before it draws.
pub fn each_frame(cpu: &mut Cpu, page: &SavePage) {
    show(cpu, page, &mut OPEN.lock().unwrap(), now());
}

/// For each frame of the load page, before it draws.
pub fn load_frame(cpu: &mut Cpu, page: &SavePage) {
    follow(cpu, page, &mut OPEN.lock().unwrap());
}

/// For the game's save routine: the address of the name to write.
pub fn for_save(cpu: &mut Cpu, page: &SavePage, name: u32) -> u32 {
    choose(cpu, page, name, now())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "28 Dec 14:32";
    const LATER: &str = "28 Dec 14:33";
    const LEVEL: u8 = 1;

    /// A save page with three slots: empty, the player's "Fort 2", and one we named.
    struct Page {
        cpu: Cpu,
        page: SavePage,
        open: Open,
    }

    impl Page {
        fn new(empty: &str) -> Page {
            let mut cpu = crate::cpu::test_cpu();
            let at = cpu.allocate(256);
            let page = SavePage { field: at, slot: at + 32, levels: at + 36, names: at + 40, key: at + 52, typing: at + 54, empty: at + 56, untitled: at + 60 };
            let texts = at + 64;
            for (index, text) in [empty, "Fort 2", "03 Jan 09:05", "Untitled"].iter().enumerate() {
                write(&mut cpu, texts + index as u32 * FIELD, text.as_bytes());
            }
            for slot in 0..3 {
                cpu.w8(page.levels + slot, if slot == 0 { NO_SAVE } else { LEVEL });
                cpu.w32(page.names + slot * 4, texts + slot * FIELD);
            }
            cpu.w32(page.empty, texts);
            cpu.w32(page.untitled, texts + 3 * FIELD);
            write(&mut cpu, at, empty.as_bytes());
            Page { cpu, page, open: Open::NEW }
        }

        fn field(&self) -> String {
            String::from_utf8(text_at(&self.cpu, self.page.field)).unwrap()
        }

        /// A frame at a time of day, with a key or 0; then the game takes the key, as both do.
        fn frame(&mut self, automatic: &str, key: u8) -> String {
            self.cpu.w8(self.page.key, key);
            show(&mut self.cpu, &self.page, &mut self.open, Some(automatic.to_string()));
            let mut field = self.field();
            if self.cpu.r16(self.page.typing) != 0 && key == BACKSPACE {
                field.pop();
            } else if self.cpu.r16(self.page.typing) != 0 && key != 0 {
                field.push(key as char);
            }
            write(&mut self.cpu, self.page.field, field.as_bytes());
            field
        }

        fn click_field(&mut self) {
            self.cpu.w16(self.page.typing, 1);
        }

        /// The arrow keys change the slot and nothing else.
        fn arrow_to(&mut self, slot: u8) {
            self.cpu.w8(self.page.slot, slot);
        }

        fn save(&mut self, automatic: Option<&str>) -> String {
            let name = choose(&mut self.cpu, &self.page, self.page.field, automatic.map(str::to_string));
            String::from_utf8(text_at(&self.cpu, name)).unwrap()
        }
    }

    #[test]
    fn the_automatic_name_is_the_date_and_time() {
        let time = LocalTime { month: 1, day: 3, hour: 9, minute: 5 };
        assert_eq!(name_for(&time).unwrap(), "03 Jan 09:05");
        assert_eq!(name_for(&LocalTime { month: 12, day: 28, hour: 14, minute: 32 }).unwrap(), NEW);
        assert_eq!(name_for(&LocalTime::default()), None);
    }

    #[test]
    fn the_system_knows_the_time_without_sdl() {
        // The zones run without SDL, which this asked at first: every save stayed "Untitled".
        let name = name_for(&local_time().unwrap()).unwrap();
        assert!(is_automatic(name.as_bytes()), "{name}");
    }

    #[test]
    fn an_empty_slot_shows_the_automatic_name_before_saving() {
        for empty in ["Empty Slot", "Leere Position"] {
            let mut page = Page::new(empty);
            assert_eq!(page.frame(NEW, 0), NEW);
            assert_eq!(page.frame(LATER, 0), LATER);
            assert_eq!(page.save(Some(LATER)), LATER);
            // The game's own texts stay as they are.
            assert_eq!(text_at(&page.cpu, page.cpu.r32(page.page.empty)), empty.as_bytes());
        }
    }

    #[test]
    fn the_first_key_replaces_the_automatic_name() {
        let mut page = Page::new("Empty Slot");
        page.frame(NEW, 0);
        // The field takes keys only after a click on it.
        page.cpu.w8(page.page.key, b'a');
        show(&mut page.cpu, &page.page, &mut page.open, Some(NEW.to_string()));
        assert_eq!(page.field(), NEW);
        page.click_field();
        assert_eq!(page.frame(NEW, b'a'), "a");
        assert_eq!(page.frame(NEW, b'b'), "ab");
        assert_eq!(page.frame(LATER, 0), "ab");
        assert_eq!(page.save(Some(LATER)), "ab");
    }

    #[test]
    fn backspace_empties_the_field_and_a_save_still_gets_a_name() {
        let mut page = Page::new("Empty Slot");
        page.click_field();
        page.frame(NEW, 0);
        assert_eq!(page.frame(NEW, BACKSPACE), "");
        assert_eq!(page.frame(NEW, 0), "");
        assert_eq!(page.save(Some(NEW)), NEW);
    }

    #[test]
    fn a_name_of_the_players_stays() {
        let mut page = Page::new("Empty Slot");
        page.frame(NEW, 0);
        page.arrow_to(1);
        assert_eq!(page.frame(NEW, 0), "Fort 2");
        assert_eq!(page.save(Some(NEW)), "Fort 2");
        page.click_field();
        assert_eq!(page.frame(NEW, b'1'), "Fort 21");
    }

    #[test]
    fn the_arrow_keys_show_the_name_of_each_slot() {
        let mut page = Page::new("Empty Slot");
        page.frame(NEW, 0);
        page.arrow_to(1);
        page.frame(NEW, 0);
        page.arrow_to(0);
        assert_eq!(page.frame(NEW, 0), NEW);
        // Saving over a name of ours gives it the new time.
        page.arrow_to(2);
        assert_eq!(page.frame(LATER, 0), LATER);
    }

    #[test]
    fn the_load_page_shows_the_name_of_the_chosen_slot() {
        let mut page = Page::new("Empty Slot");
        let mut shown = |slot| {
            page.arrow_to(slot);
            follow(&mut page.cpu, &page.page, &mut page.open);
            page.field()
        };
        // It never suggests a name: nothing is saved here.
        assert_eq!(shown(0), "Empty Slot");
        assert_eq!(shown(1), "Fort 2");
        assert_eq!(shown(2), "03 Jan 09:05");
        assert_eq!(shown(0), "Empty Slot");
        write(&mut page.cpu, page.page.field, b"other");
        page.arrow_to(1);
        follow(&mut page.cpu, &page.page, &mut page.open);
        assert_eq!(page.field(), "other");
    }

    #[test]
    fn an_arrow_key_types_no_digit() {
        let mut page = Page::new("Empty Slot");
        let scan = page.cpu.allocate(1);
        for (code, left) in [(0x48, 0), (0x50, 0), (0x09, b'8')] {
            page.cpu.w8(page.page.key, b'8');
            page.cpu.w8(scan, code);
            arrows_type_nothing(&mut page.cpu, &page.page, scan);
            assert_eq!(page.cpu.r8(page.page.key), left, "scan code {code:#x}");
        }
    }

    #[test]
    fn a_typed_name_comes_along_to_another_slot() {
        let mut page = Page::new("Empty Slot");
        page.click_field();
        page.frame(NEW, 0);
        page.frame(NEW, b'x');
        page.arrow_to(1);
        assert_eq!(page.frame(NEW, 0), "x");
    }

    #[test]
    fn the_games_untitled_becomes_the_automatic_name() {
        let mut page = Page::new("Empty Slot");
        let untitled = page.cpu.r32(page.page.untitled);
        assert_eq!(choose(&mut page.cpu, &page.page, untitled, Some(NEW.to_string())), page.page.field);
        assert_eq!(page.field(), NEW);
        // Without a clock the game names the save.
        assert_eq!(choose(&mut page.cpu, &page.page, untitled, None), untitled);
    }
}
