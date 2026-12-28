//! Higher resolutions for `WINZ.EXE`, in the original's 4:3 shape: more of the
//! map, with the panel and the bar as large on the screen as before.
//!
//! `--resolution=960x720` hands the size over as `RECOMP_RESOLUTION`;
//! with none, nothing here changes the game. The plan and what is known are in
//! the port's docs/higher-resolutions-plan.md.
//!
//! The game draws through DirectDraw with the pitch Lock gives it, and clips to
//! limits it keeps, so it draws a larger view into a larger screen once those
//! limits say so. Its own screen here is the larger view plus the panel's 96
//! columns and the bar's 32 rows, at the original's scale (1184x928 for
//! 1280x960). The runtime then lays that out for the window: the view pixel for
//! pixel, the panel and the bar enlarged (`layout_of`, `host/layout.rs`).
//!
//! The panel and bar code draws at fixed places. While it runs (0x46682f), the
//! back surface starts further right, so all of it lands beside the view, and
//! their click zones move along. So for the game, the pointer over the panel is
//! right of the view, as in the original.
//!
//! Screens other than missions draw at 640x480 in the same surface, and the
//! window shows them as before.
//!
//! Not raised: 0x59c555..0x59c561, the screen size in pixels and tiles, which
//! size buffers of the original's (raising them corrupted memory).

use crate::code::*;
use recomp_runtime::host::ddraw;
use recomp_runtime::Cpu;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const DISPLAY: (u32, u32) = (0x5df730, 0x5df734);
const SCREEN_HEIGHT: u32 = 0x4d6bcc;
const CLIP_RIGHT: u32 = 0x4d6ba4;
const CLIP_BOTTOM: u32 = 0x4d6ba8;
const CLIP_TOP: u32 = 0x4d6ba0;
/// How far down the screen's first row is, for turned sprites.
const ORIGIN_DOWN: u32 = 0x59c551;
const BLIT_LIMITS: (u32, u32) = (0x5e2468, 0x5e246c);
/// The surface shown, and the one drawn to, which Flip exchanges.
const FRONT: u32 = 0x5df700;
const BACK: u32 = 0x5df728;
const SCROLL: (u32, u32) = (0x4d6a00, 0x4d6a04);
/// Where the view is to glide to, or 0xffff in x for nowhere.
const SCROLL_TARGET: (u32, u32) = (0x4d675a, 0x4d675c);
/// Where the glide started.
const GLIDE_FROM: (u32, u32) = (0x4d675e, 0x4d6760);
/// The number of the unit the view follows, from 1, or 0.
const FOLLOWED: u32 = 0x4d6888;
/// What decides whether it does (0x4188be, 0x418a08): it follows while the first
/// is 0 or 2, and rests while the second isn't 0, or while the left button (bit 0
/// of the last) is down and the third isn't 0.
const FOLLOW_KIND: u32 = 0x4e15c1;
const FOLLOW_RESTS: u32 = 0x4e1568;
const BUTTON_RESTS: u32 = 0x4b929e;
const BUTTONS: u32 = 0x4e15a5;
const LEFT_BUTTON: u8 = 1;
/// Where the original keeps a followed unit on its view, and how far off it may be.
const FOLLOWED_AT: (i32, i32) = (296, 184);
const FOLLOW_SLACK: i32 = 32;
/// What the scroll limit routine (0x417eb0) leaves, besides ax and bx.
const LIMITED: (u32, u32) = (0x5b395e, 0x5b3960);
/// The places kept with Ctrl and a number, two words each.
const BOOKMARKS: u32 = 0x4d67fc;
const MAP_SIZE: (u32, u32) = (0x4d678e, 0x4d6790);
const MAP: u32 = 0x4d954c;
const EMPTY_TILE: u32 = 0x4ac40e;
const POINTER: (u32, u32) = (0x4d6752, 0x4d6754);
/// The pointer is drawn at a place handed over instead, once.
const POINTER_PLACED: u32 = 0x5ddbc0;
const PLACED_Y: u32 = 0x5ea26c;
/// What the pointer covered: a record with where it was drawn at +0x14, +0x18.
const POINTER_COVERED: u32 = 0x5ea274;
/// Not 0 while the menu of a mission is open.
const MENU_OPEN: u32 = 0x5b3d70;
/// The far corner of the selection frame.
const FRAME_CORNER: (u32, u32) = (0x4d6c78, 0x4d6c7c);
/// Which layout is up: 2 in a mission at 640x480.
const LAYOUT_KIND: u32 = 0x4e1fa1;
const MISSION: u8 = 2;
/// The click zones in use: records of 28 bytes, four words of them the left,
/// top, right and bottom, until a left of 0xffff.
const ZONES: u32 = 0x557680;
const ZONE_BYTES: u32 = 28;
const MOST_ZONES: u32 = 300;

/// The menus of a mission are 320x200 screens, drawn this far right and down.
const MENU_AT: (u32, u32) = (0x5a23b6, 0x5a23ba);
const MENU_OFFSET: (u32, u32) = (160, 100);
/// The menus' click zones in use, all lists of them, each ended by a left and
/// top of 0xffff. The yes/no questions' lists are the last ones.
const MENU_ZONES: std::ops::Range<u32> = 0x5a02ac..0x5a0ccc;
const QUESTION_ZONES: u32 = 0x5a0c00;
/// Where the text drawn last ends, in x: in the save dialog, the name's.
const NAME_END: u32 = 0x593005;
/// Not 0 while the picture behind a menu is kept, and put back each frame.
const PICTURE_KEPT: u32 = 0x5de71c;
/// Left, top, width, height.
type Rectangle = (u32, u32, u32, u32);
/// The window all menus of a mission have, in their 320x200 screen, and the
/// lower one of the yes/no questions.
const MENU_WINDOW: Rectangle = (72, 41, 112, 118);
const QUESTION_WINDOW: Rectangle = (72, 71, 112, 60);
/// The menu window's middle on the original's screen.
const MENU_MIDDLE: (u32, u32) = (MENU_OFFSET.0 + 128, MENU_OFFSET.1 + 100);

/// The game's whole screen behind a mission's menu. The game keeps 640x480 of
/// it. Empty when no such menu is open.
static BEHIND_MENU: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Whether a menu window has been drawn over that. A question then lies on it,
/// or else it was opened by itself, such as with Ctrl+R.
static WINDOW_DRAWN: AtomicBool = AtomicBool::new(false);

/// The window of a fort or factory: where it is on the view, which can be partly
/// outside, and its size.
const FACTORY_AT: (u32, u32) = (0x5b2dbc, 0x5b2dc0);
const FACTORY_WINDOW: (u32, u32) = (112, 78);
/// The message at the top of the view, such as "Vehicle Manufactured", how long
/// it still shows, and where the game puts its left edge each time it draws it.
const MESSAGE: Rectangle = (250, 8, 128, 14);
const MESSAGE_TIME: u32 = 0x5b358c;
const MESSAGE_LEFT: u32 = 0x5b385f;
/// What the game takes for the message when it looks for clicks (left, top,
/// right, bottom): wider than the message drawn.
const MESSAGE_CLICKS: (i32, i32, i32, i32) = (224, 8, 392, 22);
/// The pointer's place when the last button went down, used instead while this
/// isn't 0, and the pointer as the orders to units take it.
const POINTER_THEN: (u32, u32) = (0x4d67c8, 0x4d67ca);
const POINTER_THEN_USED: u32 = 0x4e15b8;
const ORDER_POINTER: (u32, u32) = (0x4d693c, 0x4d693e);

/// The box "Paused", in the middle of the view.
const PAUSED: Rectangle = (239, 180, 64, 13);

/// A unit's record (docs/formats.md).
struct Unit(u32);

impl Unit {
    const FIRST: u32 = 0x509290;
    const BYTES: u32 = 0xb8;
    const PLACE: (u32, u32) = (0x2c, 0x2e);

    /// Units count from 1.
    fn numbered(number: u16) -> Unit {
        Unit(Unit::FIRST + (number as u32 - 1) * Unit::BYTES)
    }

    /// Where it is on the map.
    fn place(&self, cpu: &Cpu) -> (i32, i32) {
        (signed(cpu, self.0 + Unit::PLACE.0), signed(cpu, self.0 + Unit::PLACE.1))
    }
}

/// Where a window is on the game's screen, and where the picture shows it.
type Enlarged = (Rectangle, Rectangle);

/// The windows over the view in the frame being drawn, the top one first, and
/// those of the last frame, which stay under a menu.
static OVER_VIEW: Mutex<Vec<Enlarged>> = Mutex::new(Vec::new());
static LAST_OVER_VIEW: Mutex<Vec<Enlarged>> = Mutex::new(Vec::new());

/// The original's layout: 640x480, the panel 96 wide at the right, the bar 32
/// high at the bottom.
const ORIGINAL: (u32, u32) = (640, 480);
const PANEL_WIDTH: u32 = 96;
const BAR_HEIGHT: u32 = 32;
const VIEW: (u32, u32) = (ORIGINAL.0 - PANEL_WIDTH, ORIGINAL.1 - BAR_HEIGHT);
/// The largest size offered: beyond it most maps are narrower than the view.
const LARGEST: u32 = 1280;

/// A chosen picture size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    /// Reads `WIDTHxHEIGHT`: 4:3, larger than the original, in steps of 80
    /// pixels, which keep every part a whole number of pixels.
    pub fn parse(text: &str) -> Option<Size> {
        let (width, height) = text.split_once('x')?;
        let (width, height): (u32, u32) = (width.trim().parse().ok()?, height.trim().parse().ok()?);
        let fits = width > ORIGINAL.0 && width <= LARGEST && width % 80 == 0 && width as u64 * 3 == height as u64 * 4;
        fits.then_some(Size { width, height })
    }

    /// The battlefield, which the game draws at its own scale.
    pub fn view(&self) -> (u32, u32) {
        (VIEW.0 * self.width / ORIGINAL.0, VIEW.1 * self.height / ORIGINAL.1)
    }

    /// The screen the game draws to.
    pub fn display(&self) -> (u32, u32) {
        let (width, height) = self.view();
        (width + PANEL_WIDTH, height + BAR_HEIGHT)
    }

    /// How far right the panel and the bar are from their old place, and how
    /// far down the bar is.
    pub fn shift(&self) -> (u32, u32) {
        let (width, height) = self.view();
        (width - VIEW.0, height - VIEW.1)
    }

    /// How far the menus of a mission move on the game's screen. It puts their
    /// middle where the window's picture has it, so that a window enlarged
    /// around it covers the place where the game drew it.
    pub fn menu_shift(&self) -> (u32, u32) {
        let gained = self.width - ORIGINAL.0;
        (MENU_MIDDLE.0 * gained / ORIGINAL.0, MENU_MIDDLE.1 * gained / ORIGINAL.0)
    }

    /// Where a menu window is on the game's screen, and where the window's
    /// picture shows it: at the same place and share of the picture as in the
    /// original.
    pub fn window(&self, (left, top, width, height): Rectangle) -> (Rectangle, Rectangle) {
        let (across, down) = self.menu_shift();
        let scaled = |value: u32| value * self.width / ORIGINAL.0;
        let (x, y) = (MENU_OFFSET.0 + left, MENU_OFFSET.1 + top);
        ((x + across, y + down, width, height), (scaled(x), scaled(y), scaled(width), scaled(height)))
    }

    fn scaled(&self, value: u32) -> u32 {
        value * self.width / ORIGINAL.0
    }

    /// A window at a fixed place of the view: enlarged at the same share of the
    /// picture as in the original, with the one the game draws moved to its middle.
    pub fn centred(&self, (left, top, width, height): Rectangle) -> Enlarged {
        let to = (self.scaled(left), self.scaled(top), self.scaled(width), self.scaled(height));
        ((to.0 + (to.2 - width) / 2, to.1 + (to.3 - height) / 2, width, height), to)
    }

    /// A window that moves with the map: enlarged up and to the left from its
    /// lower right corner, away from the building it belongs to, but not past the
    /// view's edges. None when it is outside.
    pub fn grown(&self, at: (i32, i32), (width, height): (u32, u32)) -> Option<Enlarged> {
        let view = self.view();
        let (x, across, to_x, to_across) = self.grown_along(at.0, width, view.0)?;
        let (y, down, to_y, to_down) = self.grown_along(at.1, height, view.1)?;
        Some(((x, y, across, down), (to_x, to_y, to_across, to_down)))
    }

    /// The same in one direction: the part in view and its length, and where that
    /// goes and its length there. What goes always covers what was there.
    fn grown_along(&self, at: i32, length: u32, view: u32) -> Option<(u32, u32, u32, u32)> {
        let end = at + length as i32;
        let (from, until) = (at.max(0), end.min(view as i32));
        if from >= until {
            return None;
        }
        let (from, until) = (from as u32, until as u32);
        let grown = self.scaled(until - from);
        let to_end = if at < 0 { grown } else { until.max(grown) };
        Some((from, until - from, to_end - grown, grown))
    }

    /// Where one of the original's click zones (left, top, right, bottom) goes:
    /// along with the panel or the bar, or as large as the view.
    /// The battlefield's own start at -2, -2.
    pub fn zone(&self, (left, top, right, bottom): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        /// The battlefield's zones end this close to its edges.
        const EDGE: i32 = 4;
        let (across, down) = (self.shift().0 as i32, self.shift().1 as i32);
        let (view_width, view_height) = (VIEW.0 as i32, VIEW.1 as i32);
        if left >= view_width {
            (left + across, top, right + across, bottom)
        } else if top >= view_height {
            (left + across, top + down, right + across, bottom + down)
        } else {
            let right = if right + EDGE >= view_width { right + across } else { right };
            let bottom = if bottom + EDGE >= view_height { bottom + down } else { bottom };
            (left, top, right, bottom)
        }
    }
}

/// How the window's picture is put together: the view pixel for pixel, the
/// panel and the bar enlarged to the picture's right and lower edge, and over
/// the view these windows, the top one first.
fn layout_of(size: Size, windows: &[Enlarged]) -> recomp_runtime::host::layout::Layout {
    use recomp_runtime::host::layout::{Area, Layout, Piece};
    let area = |(x, y, width, height): Rectangle| Area::new(x, y, width, height);
    let over = windows.iter().map(|&(from, to)| Piece { from: area(from), to: area(to) });
    let (view, shift) = (size.view(), size.shift());
    let view_area = Area::new(0, 0, view.0, view.1);
    Layout {
        size: (size.width, size.height),
        pieces: over
            .chain([
                Piece { from: view_area, to: view_area },
                Piece { from: Area::new(view.0, 0, PANEL_WIDTH, ORIGINAL.1), to: Area::new(view.0, 0, size.width - view.0, size.height) },
                Piece { from: Area::new(shift.0, view.1, VIEW.0, BAR_HEIGHT), to: Area::new(0, view.1, view.0, size.height - view.1) },
            ])
            .collect(),
    }
}

/// The windows shown while a menu is open: the menu's, and those of the mission
/// that were open before it. One the game drew its menu into would show a piece of
/// that, so it isn't enlarged.
pub fn with_menu(menu: Enlarged, before: &[Enlarged]) -> Vec<Enlarged> {
    std::iter::once(menu).chain(before.iter().copied().filter(|window| !overlap(window.0, menu.0))).collect()
}

/// Where the box "Paused" goes over these windows. The game draws it small, at a
/// place the enlarged picture hides: in the middle, or, if a window's own small
/// picture is there, in the corner that window gained. Drawn over that picture,
/// it would show in the enlarged window too. At 720x540, which the launcher
/// doesn't offer, that corner is too small: the window is small during a pause.
pub fn pause_window(size: Size, open: &[Enlarged]) -> Enlarged {
    let (middle, to) = size.centred(PAUSED);
    let corners = open.iter().map(|&(_, window)| (window.0, window.1, PAUSED.2, PAUSED.3));
    let free = |at: &Rectangle| open.iter().all(|window| !overlap(window.0, *at));
    (std::iter::once(middle).chain(corners).find(free).unwrap_or(middle), to)
}

fn overlap(one: Rectangle, other: Rectangle) -> bool {
    one.0 < other.0 + other.2 && other.0 < one.0 + one.2 && one.1 < other.1 + other.3 && other.1 < one.1 + one.3
}

/// Where the pointer is for code that looks for the message at its old place,
/// while the game draws it at `drawn`.
pub fn over_message((x, y): (i32, i32), drawn: Rectangle) -> (i32, i32) {
    /// Off everything, further down than any screen.
    const NOWHERE: i32 = 0x7000;
    let (left, top, right, bottom) = MESSAGE_CLICKS;
    if in_rectangle((x, y), drawn) {
        (x - drawn.0 as i32 + MESSAGE.0 as i32, y - drawn.1 as i32 + MESSAGE.1 as i32)
    } else if (left..=right).contains(&x) && (top..=bottom).contains(&y) {
        (x, NOWHERE)
    } else {
        (x, y)
    }
}

fn in_rectangle((x, y): (i32, i32), (left, top, width, height): Rectangle) -> bool {
    (left as i32..(left + width) as i32).contains(&x) && (top as i32..(top + height) as i32).contains(&y)
}

/// A view position within the map; a map smaller than the view starts at 0.
pub fn limited(position: i32, map: u32, view: u32) -> u32 {
    position.clamp(0, map.saturating_sub(view) as i32) as u32
}

/// Where the view, now at `scroll`, glides to for a unit it follows: with the unit
/// as far from the view's middle as in the original. None while it's near enough,
/// or the map ends.
pub fn follow(size: Size, unit: (i32, i32), scroll: (i32, i32), map: (u32, u32)) -> Option<(u32, u32)> {
    let (view, gained) = (size.view(), size.shift());
    let x = limited(unit.0 - FOLLOWED_AT.0 - gained.0 as i32 / 2, map.0, view.0);
    let y = limited(unit.1 - FOLLOWED_AT.1 - gained.1 as i32 / 2, map.1, view.1);
    let far = |to: u32, from: i32| (to as i32 - from).abs() > FOLLOW_SLACK;
    (far(x, scroll.0) || far(y, scroll.1)).then_some((x, y))
}

/// The clip rows from `top` to `bottom` in bands of the original's height: each
/// band's first row, and its top and bottom counted from there.
pub fn row_bands(top: u32, bottom: u32) -> Vec<(u32, u32, u32)> {
    (0..bottom)
        .step_by(ORIGINAL.1 as usize)
        .map(|first| (first, top.saturating_sub(first), (bottom - first).min(ORIGINAL.1)))
        .filter(|&(_, top, bottom)| top < bottom)
        .collect()
}

/// A surface's first pixel and its rows, moved right and down: it still ends where
/// it did. With all its rows, the pointer at the lower edge was drawn past the end,
/// over the surface's object and what lies behind it, and the game crashed later,
/// such as when it let its pictures go (user, 2026-12-28).
pub fn shifted((pixels, height): (u32, u32), pitch: u32, bytes: u32, (across, down): (i32, i32)) -> (u32, u32) {
    (pixels.wrapping_add_signed(down * pitch as i32 + across * bytes as i32), height.saturating_add_signed(-down))
}

/// The chosen size, or None for the original's.
pub fn size() -> Option<Size> {
    static SIZE: OnceLock<Option<Size>> = OnceLock::new();
    *SIZE.get_or_init(|| {
        let text = std::env::var("RECOMP_RESOLUTION").ok()?;
        let size = Size::parse(&text);
        match size {
            Some(size) => println!("resolution: {}x{}, the game draws {:?}, view {:?}", size.width, size.height, size.display(), size.view()),
            None => println!("resolution: {text} isn't one this game offers, so 640x480"),
        }
        size
    })
}

/// The chosen size while the game draws a mission's layout.
fn in_mission(cpu: &Cpu) -> Option<Size> {
    size().filter(|_| cpu.r8(LAYOUT_KIND) == MISSION)
}

fn signed(cpu: &Cpu, at: u32) -> i32 {
    cpu.r16(at) as i16 as i32
}

/// Keeps the view within the map.
pub fn limit_scroll(cpu: &mut Cpu) {
    let Some(size) = in_mission(cpu) else { return };
    let view = size.view();
    for (at, map, view) in [(SCROLL.0, MAP_SIZE.0, view.0), (SCROLL.1, MAP_SIZE.1, view.1)] {
        let (old, map) = (signed(cpu, at), cpu.r16(map) as u32);
        let new = limited(old, map, view);
        if new as i32 != old {
            cpu.w16(at, new as u16);
        }
    }
}

/// How far the map's edges keep the view from the last place it was to glide to.
static HELD_BACK: Mutex<(i32, i32)> = Mutex::new((0, 0));

/// How far off a view position within the map is from the wanted one.
pub fn held_back(wanted: i32, map: u32, view: u32) -> i32 {
    wanted - limited(wanted, map, view) as i32
}

/// Moves the place the view glides to by half of what the view gained.
fn centre_target(cpu: &mut Cpu, size: Size) {
    let ((across, down), view) = (size.shift(), size.view());
    let target = (signed(cpu, SCROLL_TARGET.0) - across as i32 / 2, signed(cpu, SCROLL_TARGET.1) - down as i32 / 2);
    let map = (cpu.r16(MAP_SIZE.0) as u32, cpu.r16(MAP_SIZE.1) as u32);
    *HELD_BACK.lock().unwrap() = (held_back(target.0, map.0, view.0), held_back(target.1, map.1, view.1));
    cpu.w16(SCROLL_TARGET.0, target.0.max(0) as u16);
    cpu.w16(SCROLL_TARGET.1, target.1.max(0) as u16);
}

/// The display mode the game sets, once at the start.
pub fn f_00403a50(cpu: &mut Cpu) {
    if let Some(size) = size() {
        let (width, height) = size.display();
        cpu.w32(DISPLAY.0, width);
        cpu.w32(DISPLAY.1, height);
    }
    o_00403a50(cpu);
}

/// The screen height the mission layout is built from.
pub fn f_004173cf(cpu: &mut Cpu) {
    o_004173cf(cpu);
    if let Some(size) = size() {
        cpu.w32(SCREEN_HEIGHT, size.display().1);
    }
}

/// The clip rectangle, which the mission layout then takes the panel and the
/// bar off.
pub fn f_00429846(cpu: &mut Cpu) {
    o_00429846(cpu);
    if let Some(size) = size() {
        let (width, height) = size.display();
        cpu.w32(CLIP_RIGHT, width);
        cpu.w32(CLIP_BOTTOM, height);
    }
}

/// The blit limits.
pub fn f_00405330(cpu: &mut Cpu) {
    o_00405330(cpu);
    if let Some(size) = size() {
        cpu.w32(BLIT_LIMITS.0, size.display().0);
    }
}

pub fn f_00405360(cpu: &mut Cpu) {
    o_00405360(cpu);
    if let Some(size) = size() {
        let (width, height) = size.display();
        cpu.w32(BLIT_LIMITS.0, width);
        cpu.w32(BLIT_LIMITS.1, height);
    }
}

/// Runs a routine that tells the original's two screen heights, 400 and 480,
/// apart, with 480.
fn at_original_height(cpu: &mut Cpu, routine: fn(&mut Cpu)) {
    let height = cpu.r32(SCREEN_HEIGHT);
    if size().is_some() {
        cpu.w32(SCREEN_HEIGHT, ORIGINAL.1);
    }
    routine(cpu);
    cpu.w32(SCREEN_HEIGHT, height);
}

/// The bar's click zones for the screen height, and back again.
pub fn f_0041795c(cpu: &mut Cpu) {
    at_original_height(cpu, o_0041795c);
}

pub fn f_00417874(cpu: &mut Cpu) {
    at_original_height(cpu, o_00417874);
}

/// The click zones of a mission, made anew.
pub fn f_0041b2d5(cpu: &mut Cpu) {
    o_0041b2d5(cpu);
    let Some(size) = in_mission(cpu) else { return };
    for index in 0..MOST_ZONES {
        let at = ZONES + index * ZONE_BYTES;
        if cpu.r16(at) == 0xffff {
            break;
        }
        let word = |offset: u32| signed(cpu, at + offset);
        let (left, top, right, bottom) = size.zone((word(0), word(2), word(4), word(6)));
        for (offset, value) in [(0, left), (2, top), (4, right), (6, bottom)] {
            cpu.w16(at + offset, value as u16);
        }
    }
}

/// 0x4296c0, the whole background, with as many 16-pixel tiles as the view
/// needs, none outside the map, and black where the map is smaller.
pub fn f_004296c0(cpu: &mut Cpu) {
    if in_mission(cpu).is_none() {
        return o_004296c0(cpu);
    }
    limit_scroll(cpu);
    // This replaces the function: pop its return address, which the caller
    // checks in `returned_to`.
    let return_address = cpu.pop();
    let saved = (cpu.eax, cpu.ebx, cpu.ecx, cpu.edx, cpu.esi, cpu.edi, cpu.ebp);
    let (scroll_x, scroll_y) = (cpu.r16(SCROLL.0) as u32, cpu.r16(SCROLL.1) as u32);
    let (map_width, map_height) = (cpu.r16(MAP_SIZE.0) as u32, cpu.r16(MAP_SIZE.1) as u32);
    let (view_width, view_height) = (cpu.r16(CLIP_RIGHT) as u32, cpu.r16(CLIP_BOTTOM) as u32);
    if map_width < view_width {
        clear(cpu, (map_width, 0, view_width - map_width, view_height));
    }
    if map_height < view_height {
        clear(cpu, (0, map_height, view_width, view_height - map_height));
    }
    // As 0x420989 finds it: 128 tiles a row.
    let map = MAP + (scroll_x >> 4) + (scroll_y & 0xfff0) * 8;
    let columns = (view_width / 16 + 2).min(map_width.saturating_sub(scroll_x & !0xf) / 16);
    let rows = (view_height / 16 + 2).min(map_height.saturating_sub(scroll_y & !0xf) / 16);
    let empty = cpu.r16(EMPTY_TILE) as u32;
    for row in 0..rows {
        for column in 0..columns {
            let at = map + row * 0x80 + column;
            let mut tile = (cpu.r8(at) as u32) << 6;
            if cpu.r8(at + 0x4000) & 0x80 != 0 {
                tile = (tile + 0x3c00) & 0xffff;
            }
            if tile == empty {
                continue;
            }
            let x = (column * 16).wrapping_sub(scroll_x & 0xf);
            let y = (row * 16).wrapping_sub(scroll_y & 0xf);
            // 0x4060b0(x, y, tile), which leaves its arguments to the caller,
            // and a return address for its `ret`.
            for value in [tile >> 6, y, x, 0] {
                cpu.push(value);
            }
            f_004060b0(cpu);
            cpu.esp = cpu.esp.wrapping_add(12);
        }
    }
    (cpu.eax, cpu.ebx, cpu.ecx, cpu.edx, cpu.esi, cpu.edi, cpu.ebp) = saved;
    cpu.returned_to = return_address;
}

/// Moves the back surface's start, so that drawing lands further right or down.
fn shift_back(cpu: &mut Cpu, by: (i32, i32)) {
    let handle = cpu.r32(BACK);
    if let Some(surface) = cpu.host.draw.surfaces.get_mut(&handle) {
        (surface.pixels, surface.height) = shifted((surface.pixels, surface.height), surface.width * surface.bytes, surface.bytes, by);
    }
}

/// Fills part of the back surface with colour 0, where nothing is drawn now.
fn clear(cpu: &mut Cpu, (left, top, width, height): (u32, u32, u32, u32)) {
    let handle = cpu.r32(BACK);
    let Some(surface) = cpu.host.draw.surfaces.get(&handle).copied() else { return };
    let width = width.min(surface.width.saturating_sub(left));
    for y in top..(top + height).min(surface.height) {
        cpu.fill(surface.pixels + (y * surface.width + left) * surface.bytes, width * surface.bytes, 0);
    }
}

/// A turned sprite: x, y, picture, size, angle. It keeps the left and right end
/// of each screen row in a table of 480 rows (0x5e0940), and what lies behind it
/// are the sound's and the pictures' pointers. So it draws in bands, each with
/// its rows counted from 0.
pub fn f_0040b7e0(cpu: &mut Cpu) {
    let (top, bottom) = (cpu.r32(CLIP_TOP), cpu.r32(CLIP_BOTTOM));
    if size().is_none() || bottom <= ORIGINAL.1 {
        return o_0040b7e0(cpu);
    }
    let return_address = cpu.pop();
    let stack = cpu.esp;
    let (y, origin) = (cpu.r32(stack + 4), cpu.r32(ORIGIN_DOWN));
    for (first, band_top, band_bottom) in row_bands(top, bottom) {
        cpu.w32(stack + 4, y.wrapping_sub(first));
        cpu.w32(ORIGIN_DOWN, origin + first);
        cpu.w32(CLIP_TOP, band_top);
        cpu.w32(CLIP_BOTTOM, band_bottom);
        cpu.push(return_address);
        o_0040b7e0(cpu);
    }
    cpu.w32(stack + 4, y);
    cpu.w32(ORIGIN_DOWN, origin);
    cpu.w32(CLIP_TOP, top);
    cpu.w32(CLIP_BOTTOM, bottom);
    cpu.returned_to = return_address;
}

/// The panel and the bar, once a mission frame, after the battlefield.
pub fn f_0046682f(cpu: &mut Cpu) {
    let Some(size) = in_mission(cpu) else { return o_0046682f(cpu) };
    let across = size.shift().0 as i32;
    // The panel's background is as tall as the screen height says.
    shift_back(cpu, (across, 0));
    at_original_height(cpu, o_0046682f);
    shift_back(cpu, (-across, 0));
    let windows = std::mem::take(&mut *OVER_VIEW.lock().unwrap());
    show(cpu, size, layout_of(size, &windows));
    *LAST_OVER_VIEW.lock().unwrap() = windows;
}

/// The window of a fort or factory, once a mission frame.
pub fn f_0044c8fc(cpu: &mut Cpu) {
    OVER_VIEW.lock().unwrap().clear();
    o_0044c8fc(cpu);
}

/// That window's place on the view.
pub fn f_0044cab9(cpu: &mut Cpu) {
    /// Before it's drawn, as opposed to when it opens.
    const TO_DRAW: u32 = 0x44c9cc;
    let caller = cpu.r32(cpu.esp);
    o_0044cab9(cpu);
    if let (TO_DRAW, Some(size)) = (caller, in_mission(cpu)) {
        let at = (cpu.r32(FACTORY_AT.0) as i32, cpu.r32(FACTORY_AT.1) as i32);
        if let Some(window) = size.grown(at, FACTORY_WINDOW) {
            OVER_VIEW.lock().unwrap().insert(0, window);
        }
    }
}

/// The message at the top of the view, once a mission frame, after that window.
/// The game lights it up under the pointer.
pub fn f_0044e390(cpu: &mut Cpu) {
    const NOT_DRAWN: u16 = 0xffff;
    let Some(size) = in_mission(cpu) else { return o_0044e390(cpu) };
    let window = size.centred(MESSAGE);
    let by = ((window.0 .0 - MESSAGE.0) as i32, (window.0 .1 - MESSAGE.1) as i32);
    let pointer = if cpu.r8(POINTER_THEN_USED) != 0 { POINTER_THEN } else { POINTER };
    let place = (cpu.r16(pointer.0), cpu.r16(pointer.1));
    let there = over_message((place.0 as i16 as i32, place.1 as i16 as i32), window.0);
    cpu.w16(pointer.0, there.0 as u16);
    cpu.w16(pointer.1, there.1 as u16);
    let left = cpu.r16(MESSAGE_LEFT);
    cpu.w16(MESSAGE_LEFT, NOT_DRAWN);
    shift_back(cpu, by);
    o_0044e390(cpu);
    shift_back(cpu, (-by.0, -by.1));
    cpu.w16(pointer.0, place.0);
    cpu.w16(pointer.1, place.1);
    if cpu.r16(MESSAGE_LEFT) == NOT_DRAWN {
        cpu.w16(MESSAGE_LEFT, left);
    } else {
        OVER_VIEW.lock().unwrap().insert(0, window);
    }
}

/// The pointer's place (ax, bx) for a click on the message.
fn pointer_for_message(cpu: &mut Cpu, size: Size) {
    let (x, y) = over_message((cpu.eax as i16 as i32, cpu.ebx as i16 as i32), size.centred(MESSAGE).0);
    cpu.eax = (cpu.eax & !0xffff) | x as u16 as u32;
    cpu.ebx = (cpu.ebx & !0xffff) | y as u16 as u32;
}

/// The pointer's place, for the click that goes to what the message is about.
pub fn f_00418c13(cpu: &mut Cpu) {
    const FOR_MESSAGE: u32 = 0x4197f3;
    let caller = cpu.r32(cpu.esp);
    o_00418c13(cpu);
    if let (FOR_MESSAGE, Some(size)) = (caller, in_mission(cpu)) {
        pointer_for_message(cpu, size);
    }
}

/// Orders to units, none of which go to the ground under the message.
pub fn f_0042d195(cpu: &mut Cpu) {
    let Some(size) = in_mission(cpu).filter(|_| cpu.r32(MESSAGE_TIME) != 0) else { return o_0042d195(cpu) };
    let place = (cpu.r16(ORDER_POINTER.0), cpu.r16(ORDER_POINTER.1));
    let there = over_message((place.0 as i16 as i32, place.1 as i16 as i32), size.centred(MESSAGE).0);
    let there = (there.0 as u16, there.1 as u16);
    if there == place {
        return o_0042d195(cpu);
    }
    if in_rectangle((there.0 as i32, there.1 as i32), MESSAGE) {
        // On the message: the game leaves the order out by itself. It looks at
        // the message's upper rows only.
        let on_it = (there.0, MESSAGE.1 as u16);
        cpu.w16(ORDER_POINTER.0, on_it.0);
        cpu.w16(ORDER_POINTER.1, on_it.1);
        o_0042d195(cpu);
        if (cpu.r16(ORDER_POINTER.0), cpu.r16(ORDER_POINTER.1)) == on_it {
            cpu.w16(ORDER_POINTER.0, place.0);
            cpu.w16(ORDER_POINTER.1, place.1);
        }
    } else {
        // Where the message was in the original: an order like any other.
        let time = cpu.r32(MESSAGE_TIME);
        cpu.w32(MESSAGE_TIME, 0);
        o_0042d195(cpu);
        if cpu.r32(MESSAGE_TIME) == 0 {
            cpu.w32(MESSAGE_TIME, time);
        }
    }
}

/// Shows the game's screen this way from the next frame on.
fn show(cpu: &mut Cpu, size: Size, layout: recomp_runtime::host::layout::Layout) {
    if ddraw::layout(cpu).is_none() {
        // The window's picture changes its size: the pointer stays where it is.
        let (x, y) = cpu.host.pointer;
        cpu.host.pointer = (x * size.width / ORIGINAL.0, y * size.height / ORIGINAL.1);
    }
    cpu.host.draw.layout = Some(layout);
    cpu.host.draw.layout_mark = cpu.host.draw.frames;
}

/// Moves the place of a mission's menus, once the game has set it.
fn place_menus(cpu: &mut Cpu) {
    let Some(size) = in_mission(cpu) else { return };
    if (cpu.r32(MENU_AT.0), cpu.r32(MENU_AT.1)) == MENU_OFFSET {
        let (across, down) = size.menu_shift();
        cpu.w32(MENU_AT.0, MENU_OFFSET.0 + across);
        cpu.w32(MENU_AT.1, MENU_OFFSET.1 + down);
    }
}

/// Before a menu opens, and the same for one of the network game's.
pub fn f_0042b792(cpu: &mut Cpu) {
    o_0042b792(cpu);
    place_menus(cpu);
}

pub fn f_0043505d(cpu: &mut Cpu) {
    o_0043505d(cpu);
    place_menus(cpu);
}

/// The menus' click zones, made anew from the game's own for each menu.
pub fn f_0043a626(cpu: &mut Cpu) {
    o_0043a626(cpu);
    let Some(size) = in_mission(cpu) else { return };
    let (across, down) = size.menu_shift();
    let mut at = MENU_ZONES.start;
    while at < MENU_ZONES.end {
        if cpu.r32(at) == 0xffff_ffff {
            at += 4;
            continue;
        }
        for (offset, by) in [(0, across), (2, down), (4, across), (6, down)] {
            let value = cpu.r16(at + offset);
            cpu.w16(at + offset, value.wrapping_add(by as u16));
        }
        at += ZONE_BYTES;
    }
}

/// A key typed into a save's name. The game takes it while the name ends left of a
/// fixed place on the original's screen, so it's given the end without the shift:
/// the name can be as long as in the original.
pub fn f_00438d6b(cpu: &mut Cpu) {
    let Some(size) = in_mission(cpu) else { return o_00438d6b(cpu) };
    let end = cpu.r16(NAME_END);
    cpu.w16(NAME_END, end.wrapping_sub(size.menu_shift().0 as u16));
    o_00438d6b(cpu);
    cpu.w16(NAME_END, end);
}

/// Takes a list of click zones (esi), as a menu does before each of its frames.
pub fn f_0041b447(cpu: &mut Cpu) {
    let list = cpu.esi;
    o_0041b447(cpu);
    let Some(size) = in_mission(cpu) else { return };
    if menu_open(cpu) && MENU_ZONES.contains(&list) {
        if list < QUESTION_ZONES {
            WINDOW_DRAWN.store(true, Ordering::Relaxed);
        }
        let window = if WINDOW_DRAWN.load(Ordering::Relaxed) { MENU_WINDOW } else { QUESTION_WINDOW };
        let windows = with_menu(size.window(window), &LAST_OVER_VIEW.lock().unwrap());
        show(cpu, size, layout_of(size, &windows));
    }
}

/// A box with a text, at eax and ebx: "Paused", or one of the network game's.
pub fn f_00447120(cpu: &mut Cpu) {
    /// Where the pause (0x42ba60) calls it, before and in its loop. It has kept
    /// the picture behind it as the menus do.
    const FOR_PAUSE: [u32; 2] = [0x42babb, 0x42bb20];
    let caller = cpu.r32(cpu.esp);
    if let (true, Some(size)) = (FOR_PAUSE.contains(&caller), in_mission(cpu)) {
        let open = LAST_OVER_VIEW.lock().unwrap().clone();
        let window = pause_window(size, &open);
        cpu.eax = cpu.eax.wrapping_add(window.0 .0).wrapping_sub(PAUSED.0);
        cpu.ebx = cpu.ebx.wrapping_add(window.0 .1).wrapping_sub(PAUSED.1);
        let windows = with_menu(window, &open);
        show(cpu, size, layout_of(size, &windows));
    }
    o_00447120(cpu);
}

/// Whether a menu is open over a mission.
fn menu_open(cpu: &Cpu) -> bool {
    cpu.r32(PICTURE_KEPT) != 0 && !BEHIND_MENU.lock().unwrap().is_empty()
}

/// Makes the back surface the same as the shown one, as before a menu or a pause,
/// which draws only its own window in each frame. The game copies 640x480: beyond
/// that, two frames of the mission took turns, and all that blinks flickered.
pub fn f_00404b90(cpu: &mut Cpu) {
    o_00404b90(cpu);
    if in_mission(cpu).is_none() {
        return;
    }
    let front = cpu.host.draw.surfaces.get(&cpu.r32(FRONT)).copied();
    if let (Some(front), Some(back)) = (front, back_surface(cpu)) {
        let size = |surface: &ddraw::Surface| surface.width * surface.height * surface.bytes;
        if size(&front) == size(&back) {
            let shown = cpu.bytes(front.pixels, size(&front)).to_vec();
            cpu.bytes_mut(back.pixels, size(&back)).copy_from_slice(&shown);
        }
    }
}

/// Keeps the picture behind a menu, or another screen's: the upper left
/// 640x480 of the back surface.
pub fn f_004058d0(cpu: &mut Cpu) {
    /// Where the two calls for a mission's menus return to (0x40bca0's caller).
    const FOR_MENU: [u32; 2] = [0x42b7eb, 0x43618a];
    let caller = cpu.r32(cpu.esp + 8);
    let mut kept = Vec::new();
    if in_mission(cpu).is_some() && FOR_MENU.contains(&caller) {
        if let Some(surface) = back_surface(cpu) {
            kept = cpu.bytes(surface.pixels, surface.width * surface.height * surface.bytes).to_vec();
        }
    }
    WINDOW_DRAWN.store(false, Ordering::Relaxed);
    *BEHIND_MENU.lock().unwrap() = kept;
    o_004058d0(cpu);
}

/// Puts that picture back.
pub fn f_00405950(cpu: &mut Cpu) {
    o_00405950(cpu);
    if in_mission(cpu).is_none() {
        return;
    }
    let kept = BEHIND_MENU.lock().unwrap();
    if let Some(surface) = back_surface(cpu) {
        let size = surface.width * surface.height * surface.bytes;
        if kept.len() == size as usize {
            cpu.bytes_mut(surface.pixels, size).copy_from_slice(&kept);
        }
    }
}

fn back_surface(cpu: &Cpu) -> Option<ddraw::Surface> {
    cpu.host.draw.surfaces.get(&cpu.r32(BACK)).copied()
}

/// The unit under the pointer on the minimap, which the panel's code asks for
/// with the original's place in mind.
pub fn f_004651f2(cpu: &mut Cpu) {
    with_panel_in_place(cpu, o_004651f2);
}

/// Runs a routine that measures the pointer from the panel's original place.
/// Over the battlefield, the pointer is at the far left for it, off the panel.
fn with_panel_in_place(cpu: &mut Cpu, routine: fn(&mut Cpu)) {
    let Some(size) = in_mission(cpu) else { return routine(cpu) };
    let x = cpu.r16(POINTER.0);
    let there = if x as u32 >= size.view().0 { x - size.shift().0 as u16 } else { 0 };
    cpu.w16(POINTER.0, there);
    routine(cpu);
    cpu.w16(POINTER.0, x);
}

/// The pointer's place, for the code that asks whether it's over the
/// battlefield (0x41ae53, which takes x up to 544).
pub fn f_00418beb(cpu: &mut Cpu) {
    const IN_VIEW_TEST: u32 = 0x41ae58;
    /// Whether a click on the view is on the message.
    const FOR_MESSAGE: u32 = 0x419a23;
    let caller = cpu.r32(cpu.esp);
    o_00418beb(cpu);
    let Some(size) = in_mission(cpu) else { return };
    if caller == IN_VIEW_TEST && (VIEW.0 + 1..=size.view().0).contains(&(cpu.eax & 0xffff)) {
        cpu.eax = (cpu.eax & !0xffff) | VIEW.0;
    }
    if caller == FOR_MESSAGE {
        pointer_for_message(cpu, size);
    }
}

/// The selection frame's units: `a` takes all in view, with a frame of the
/// original's size (0x41a1b1).
pub fn f_00419f96(cpu: &mut Cpu) {
    const ALL_IN_VIEW: u32 = 0x41a22f;
    if let (ALL_IN_VIEW, Some(size)) = (cpu.r32(cpu.esp), in_mission(cpu)) {
        let (width, height) = size.view();
        cpu.w32(FRAME_CORNER.0, width - 4);
        cpu.w32(FRAME_CORNER.1, height - 4);
    }
    o_00419f96(cpu);
}

/// A view position within the map, ax and bx.
pub fn f_00417eb0(cpu: &mut Cpu) {
    /// Going to a place kept with Ctrl and a number, less half the original's
    /// view in x (0x41801b).
    const TO_BOOKMARK: u32 = 0x418064;
    let caller = cpu.r32(cpu.esp);
    let (x, y) = (cpu.eax as i16 as i32, cpu.ebx as i16 as i32);
    o_00417eb0(cpu);
    let Some(size) = in_mission(cpu) else { return };
    let across = if caller == TO_BOOKMARK { size.shift().0 as i32 / 2 } else { 0 };
    let view = size.view();
    let x = limited(x - across, cpu.r16(MAP_SIZE.0) as u32, view.0);
    let y = limited(y, cpu.r16(MAP_SIZE.1) as u32, view.1);
    cpu.w16(LIMITED.0, x as u16);
    cpu.w16(LIMITED.1, y as u16);
    cpu.eax = (cpu.eax & !0xffff) | x;
    cpu.ebx = (cpu.ebx & !0xffff) | y;
}

/// Keeps the middle of the view under a number, ah less 0x40.
pub fn f_0041808c(cpu: &mut Cpu) {
    let index = (cpu.eax >> 8 & 0xff).wrapping_sub(0x40) & 0xff;
    o_0041808c(cpu);
    if let Some(size) = in_mission(cpu) {
        let at = BOOKMARKS + index * 4;
        let x = cpu.r16(at);
        cpu.w16(at, x + (size.shift().0 / 2) as u16);
    }
}

/// The place on the map under the pointer on the minimap, eax and ebx.
pub fn f_00418237(cpu: &mut Cpu) {
    /// Going there, less half the original's view in x (0x4181a0).
    const TO_PLACE: u32 = 0x4181d4;
    let caller = cpu.r32(cpu.esp);
    with_panel_in_place(cpu, o_00418237);
    if let (TO_PLACE, Some(size)) = (caller, in_mission(cpu)) {
        cpu.eax = cpu.eax.wrapping_sub(size.shift().0 / 2);
    }
}

/// Going to a unit.
pub fn f_00419d49(cpu: &mut Cpu) {
    o_00419d49(cpu);
    if let Some(size) = in_mission(cpu) {
        centre_target(cpu, size);
    }
}

/// The glide's step.
pub fn f_0041843d(cpu: &mut Cpu) {
    o_0041843d(cpu);
    limit_scroll(cpu);
}

/// Going to the player's fort: for Return, for a finished gun, and when a mission
/// starts.
pub fn f_00457106(cpu: &mut Cpu) {
    o_00457106(cpu);
    if let Some(size) = in_mission(cpu) {
        centre_target(cpu, size);
    }
}

/// Puts the pointer somewhere, ax and bx.
pub fn f_0041c26e(cpu: &mut Cpu) {
    /// Beside the building the view goes to, to set a gun down. The game takes the
    /// height from its screen, but has the original's place across built in, and
    /// expects the building in the view's middle. In a larger view, the map's edge
    /// often keeps it from there.
    const BESIDE_BUILDING: u32 = 0x419979;
    if let (BESIDE_BUILDING, Some(size)) = (cpu.r32(cpu.esp), in_mission(cpu)) {
        let (across, down) = *HELD_BACK.lock().unwrap();
        let x = cpu.eax as i16 as i32 + size.shift().0 as i32 / 2 + across;
        let y = cpu.ebx as i16 as i32 + down;
        cpu.eax = x.clamp(0, size.view().0 as i32 - 1) as u32;
        cpu.ebx = y.clamp(0, size.view().1 as i32 - 1) as u32;
    }
    o_0041c26e(cpu);
}

/// For `arrow_scroll`, which has the scroll step (0x4188be): what the step does
/// while the view follows a unit (0x418a08), with the larger view's middle. False
/// when it doesn't follow one.
pub fn follow_step(cpu: &mut Cpu) -> bool {
    let Some(size) = in_mission(cpu) else { return false };
    let followed = cpu.r16(FOLLOWED);
    if followed == 0 || !matches!(cpu.r8(FOLLOW_KIND), 0 | 2) {
        return false;
    }
    let held = cpu.r8(BUTTON_RESTS) != 0 && cpu.r8(BUTTONS) & LEFT_BUTTON != 0;
    if cpu.r8(FOLLOW_RESTS) == 0 && !held {
        let unit = Unit::numbered(followed).place(cpu);
        let scroll = (signed(cpu, SCROLL.0), signed(cpu, SCROLL.1));
        let map = (cpu.r16(MAP_SIZE.0) as u32, cpu.r16(MAP_SIZE.1) as u32);
        if let Some(target) = follow(size, unit, scroll, map) {
            cpu.w16(SCROLL_TARGET.0, target.0 as u16);
            cpu.w16(SCROLL_TARGET.1, target.1 as u16);
            cpu.w16(GLIDE_FROM.0, scroll.0 as u16);
            cpu.w16(GLIDE_FROM.1, scroll.1 as u16);
        }
    }
    true
}

/// The pointer's x (cx) while a selection frame is drawn: kept over the
/// battlefield.
pub fn f_0041c458(cpu: &mut Cpu) {
    held_over_view(cpu, o_0041c458);
}

/// The same while something is placed.
pub fn f_0041c4ca(cpu: &mut Cpu) {
    held_over_view(cpu, o_0041c4ca);
}

fn held_over_view(cpu: &mut Cpu, routine: fn(&mut Cpu)) {
    let before = cpu.ecx as i16 as i32;
    routine(cpu);
    if let Some(size) = in_mission(cpu) {
        let held = held_x(before, cpu.ecx as i16 as i32, size.view().0 as i32);
        cpu.ecx = (cpu.ecx & !0xffff) | held as u16 as u32;
    }
}

/// Where a pointer at x `before` is held, given where the original held it.
pub fn held_x(before: i32, original: i32, view: i32) -> i32 {
    /// How far from the view's right edge the original stops the pointer.
    const MARGIN: i32 = 4;
    if original < before && original == VIEW.0 as i32 - MARGIN { before.min(view - MARGIN) } else { original }
}

/// The pointer, drawn last. Its clipping ends at row 480 whatever the screen
/// (0x404b21), so further down the surface's start moves instead.
pub fn f_00405030(cpu: &mut Cpu) {
    const LOWEST: u16 = 400;
    // A mission hands over the place, with the picture's own offset in it.
    let at = if cpu.r32(POINTER_PLACED) != 0 { PLACED_Y } else { POINTER.1 };
    let y = cpu.r16(at);
    if in_mission(cpu).is_none() || (y as i16) <= LOWEST as i16 {
        return o_00405030(cpu);
    }
    let down = y - LOWEST;
    cpu.w16(at, LOWEST);
    shift_back(cpu, (0, down as i32));
    o_00405030(cpu);
    shift_back(cpu, (0, -(down as i32)));
    cpu.w16(at, y);
    let covered = cpu.r32(POINTER_COVERED);
    if covered != 0 {
        let drawn = cpu.r32(covered + 0x18);
        cpu.w32(covered + 0x18, drawn + down as u32);
    }
}

/// Keeps the layout while the mission's menu is open, which stops the panel's
/// drawing. Called for each read of the mouse.
pub fn keep_layout(cpu: &mut Cpu) {
    let open = cpu.r8(MENU_OPEN) != 0 || menu_open(cpu);
    if in_mission(cpu).is_some() && open && ddraw::layout(cpu).is_some() {
        cpu.host.draw.layout_mark = cpu.host.draw.frames;
    }
}

/// Where the game sees the real pointer.
pub fn to_game(cpu: &Cpu, (x, y): (u32, u32)) -> (u32, u32) {
    ddraw::layout(cpu).map_or((x, y), |layout| layout.to_game(x, y))
}

/// Where the window's picture shows a place of the game's screen.
pub fn to_picture(cpu: &Cpu, (x, y): (u32, u32)) -> (u32, u32) {
    ddraw::layout(cpu).map_or((x, y), |layout| layout.to_picture(x, y))
}

/// Whether the game's screen is larger than its pointer's own limits say.
pub fn larger(cpu: &Cpu) -> bool {
    ddraw::layout(cpu).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOUBLE: Size = Size { width: 1280, height: 960 };

    #[test]
    fn only_larger_4_3_sizes_are_taken() {
        assert_eq!(Size::parse("1280x960"), Some(DOUBLE));
        assert_eq!(Size::parse("960x720"), Some(Size { width: 960, height: 720 }));
        assert_eq!(Size::parse("800x600"), Some(Size { width: 800, height: 600 }));
        for text in ["640x480", "1280x720", "1920x1440", "1024x768", "", "x", "axb"] {
            assert_eq!(Size::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_view_grows_and_the_panel_keeps_the_games_size() {
        assert_eq!((DOUBLE.view(), DOUBLE.display(), DOUBLE.shift()), ((1088, 896), (1184, 928), (544, 448)));
        let size = Size { width: 960, height: 720 };
        assert_eq!((size.view(), size.display(), size.shift()), ((816, 672), (912, 704), (272, 224)));
    }

    #[test]
    fn click_zones_go_along_with_what_they_belong_to() {
        // On the panel, on the bar, and the battlefield's own.
        assert_eq!(DOUBLE.zone((552, 100, 632, 140)), (1096, 100, 1176, 140));
        assert_eq!(DOUBLE.zone((490, 454, 526, 478)), (1034, 902, 1070, 926));
        // As the game has them: the battlefield and the whole screen.
        assert_eq!(DOUBLE.zone((-2, -2, 544, 448)), (-2, -2, 1088, 896));
        assert_eq!(DOUBLE.zone((-2, -2, 640, 480)), (-2, -2, 1184, 928));
        assert_eq!(DOUBLE.zone((40, 40, 200, 90)), (40, 40, 200, 90));
    }

    #[test]
    fn turned_sprites_never_reach_past_480_rows() {
        assert_eq!(row_bands(0, 448), [(0, 0, 448)]);
        assert_eq!(row_bands(0, 896), [(0, 0, 480), (480, 0, 416)]);
        assert_eq!(row_bands(500, 672), [(480, 20, 192)]);
        assert_eq!(row_bands(100, 480), [(0, 100, 480)]);
        assert_eq!(row_bands(10, 10), []);
        for (first, top, bottom) in row_bands(16, 928) {
            assert!(top < bottom && bottom <= 480 && first % 480 == 0);
        }
    }

    #[test]
    fn a_menu_is_where_and_as_large_as_in_the_original() {
        // At 640x480 the menu window is at 232, 141.
        assert_eq!(DOUBLE.window(MENU_WINDOW), ((520, 341, 112, 118), (464, 282, 224, 236)));
        for width in (720..=LARGEST).step_by(80) {
            let size = Size { width, height: width * 3 / 4 };
            for window in [MENU_WINDOW, QUESTION_WINDOW] {
                // The enlarged window covers the one the game drew.
                let (from, to) = size.window(window);
                assert!(to.0 <= from.0 && to.1 <= from.1, "{width}: {from:?} {to:?}");
                assert!(to.0 + to.2 >= from.0 + from.2 && to.1 + to.3 >= from.1 + from.3, "{width}: {from:?} {to:?}");
            }
        }
    }

    /// The sizes from the smallest step to the largest.
    fn sizes() -> impl Iterator<Item = Size> {
        (720..=LARGEST).step_by(80).map(|width| Size { width, height: width * 3 / 4 })
    }

    fn covers(to: Rectangle, from: Rectangle) -> bool {
        to.0 <= from.0 && to.1 <= from.1 && to.0 + to.2 >= from.0 + from.2 && to.1 + to.3 >= from.1 + from.3
    }

    #[test]
    fn a_shifted_screen_still_ends_where_it_did() {
        for size in sizes() {
            let (pitch, height) = size.display();
            let start = (0x2000_0000, height);
            let end = |(pixels, rows): (u32, u32)| pixels + rows * pitch;
            for down in [0, 1, 15, height as i32 - 401] {
                let moved = shifted(start, pitch, 1, (0, down));
                assert_eq!(end(moved), end(start), "{size:?} {down}");
                assert_eq!(shifted(moved, pitch, 1, (0, -down)), start, "{size:?} {down}");
            }
            // Only across, as for the panel: every row stays.
            assert_eq!(shifted(start, pitch, 1, (96, 0)), (start.0 + 96, height));
        }
    }

    #[test]
    fn a_factorys_window_grows_away_from_its_building_and_stays_in_view() {
        // In the open: its lower right corner stays.
        assert_eq!(DOUBLE.grown((336, 545), FACTORY_WINDOW), Some(((336, 545, 112, 78), (224, 467, 224, 156))));
        // At the upper left edge there is no room that way.
        assert_eq!(DOUBLE.grown((10, 20), FACTORY_WINDOW), Some(((10, 20, 112, 78), (0, 0, 224, 156))));
        // Partly outside, on either side.
        assert_eq!(DOUBLE.grown((-100, 100), FACTORY_WINDOW).unwrap(), ((0, 100, 12, 78), (0, 22, 24, 156)));
        assert_eq!(DOUBLE.grown((1080, 890), FACTORY_WINDOW).unwrap(), ((1080, 890, 8, 6), (1072, 884, 16, 12)));
        assert_eq!(DOUBLE.grown((-112, 100), FACTORY_WINDOW), None);
        assert_eq!(DOUBLE.grown((1088, 100), FACTORY_WINDOW), None);
        for size in sizes() {
            let view = size.view();
            for x in (-120..view.0 as i32 + 10).step_by(7) {
                for y in (-90..view.1 as i32 + 10).step_by(11) {
                    let Some((from, to)) = size.grown((x, y), FACTORY_WINDOW) else { continue };
                    assert!(covers(to, from), "{size:?} {x},{y}: {from:?} {to:?}");
                    assert!(to.0 + to.2 <= view.0 && to.1 + to.3 <= view.1, "{size:?} {x},{y}: {to:?}");
                }
            }
        }
    }

    #[test]
    fn a_message_is_where_and_as_large_as_in_the_original() {
        assert_eq!(DOUBLE.centred(MESSAGE), ((564, 23, 128, 14), (500, 16, 256, 28)));
        for size in sizes() {
            let (from, to) = size.centred(MESSAGE);
            assert!(covers(to, from), "{size:?}: {from:?} {to:?}");
        }
    }

    #[test]
    fn the_pause_box_is_in_the_views_middle() {
        assert_eq!(DOUBLE.centred(PAUSED), ((510, 366, 64, 13), (478, 360, 128, 26)));
        for size in sizes() {
            let (from, to) = size.centred(PAUSED);
            assert!(covers(to, from), "{size:?}: {from:?} {to:?}");
            let middle = to.0 + to.2 / 2;
            assert!(middle.abs_diff(size.view().0 / 2) <= 2, "{size:?}: {to:?}");
        }
    }

    #[test]
    fn a_factorys_window_stays_enlarged_under_the_pause_box() {
        for size in sizes().filter(|size| size.width >= 800) {
            let (middle, shown) = size.centred(PAUSED);
            assert_eq!(pause_window(size, &[]), (middle, shown));
            // A window whose own small picture has the box's place in it.
            let at = (middle.0 as i32 - 30, middle.1 as i32 - 20);
            let window = size.grown(at, FACTORY_WINDOW).unwrap();
            let pause = pause_window(size, &[window]);
            assert_eq!(pause.1, shown);
            assert_eq!(with_menu(pause, &[window]), [pause, window], "{size:?}");
            // What the game draws there doesn't show.
            assert!(covers(window.1, pause.0), "{size:?}: {window:?} {pause:?}");
        }
    }

    #[test]
    fn a_followed_unit_is_near_the_larger_views_middle() {
        let map = (2048, 2048);
        // 24 right of and 40 above the middle, as in the original.
        assert_eq!(follow(DOUBLE, (1000, 1000), (0, 0), map), Some((432, 592)));
        assert_eq!((1000 - 432, 1000 - 592), (1088 / 2 + 24, 896 / 2 - 40));
        // It isn't set again on the way, nor for a small step.
        assert_eq!(follow(DOUBLE, (1000, 1000), (432, 592), map), None);
        assert_eq!(follow(DOUBLE, (1030, 970), (432, 592), map), None);
        assert_eq!(follow(DOUBLE, (1033, 1000), (432, 592), map), Some((465, 592)));
        // At the map's edges there is nowhere to go.
        assert_eq!(follow(DOUBLE, (50, 60), (0, 0), map), None);
        assert_eq!(follow(DOUBLE, (2040, 2040), (960, 1152), map), None);
        // Level 1 at 960x720: the robots at the fort's gate (2026-12-27).
        let size = Size { width: 960, height: 720 };
        assert_eq!(follow(size, (500, 1000), (196, 704), (1024, 1376)), Some((68, 704)));
    }

    #[test]
    fn clicks_find_the_message_where_it_is_drawn() {
        let drawn = DOUBLE.centred(MESSAGE).0;
        assert_eq!(over_message((564, 23), drawn), (250, 8));
        assert_eq!(over_message((691, 36), drawn), (377, 21));
        // Its old place is ground like any other now.
        let there = over_message((300, 12), drawn);
        assert!(there.1 > MESSAGE_CLICKS.3);
        assert_eq!(over_message((700, 30), drawn), (700, 30));
    }

    #[test]
    fn a_menu_leaves_the_other_windows_as_they_were() {
        let menu = DOUBLE.window(MENU_WINDOW);
        let apart = DOUBLE.grown((336, 545), FACTORY_WINDOW).unwrap();
        let under = DOUBLE.grown((500, 400), FACTORY_WINDOW).unwrap();
        assert_eq!(with_menu(menu, &[apart, under]), [menu, apart]);
    }

    #[test]
    fn a_selection_frame_reaches_the_larger_views_edge() {
        assert_eq!(held_x(600, 540, 1088), 600);
        assert_eq!(held_x(1150, 540, 1088), 1084);
        assert_eq!(held_x(300, 300, 1088), 300);
        // No frame is drawn, so the original leaves the pointer alone.
        assert_eq!(held_x(1150, 1150, 1088), 1150);
        assert_eq!(held_x(-5, 2, 1088), 2);
    }

    #[test]
    fn a_view_held_back_by_the_maps_edge_says_how_far() {
        assert_eq!(held_back(100, 1024, 816), 0);
        // Level 1's fort at 1280x960: beyond the left and the lower edge.
        assert_eq!(held_back(-100, 1024, 1088), -100);
        assert_eq!(held_back(660, 1376, 896), 180);
    }

    #[test]
    fn the_view_stays_within_the_map() {
        assert_eq!(limited(-5, 1024, 816), 0);
        assert_eq!(limited(100, 1024, 816), 100);
        assert_eq!(limited(400, 1024, 816), 208);
        // Level 1 is narrower than the view at 1280x960. The unchecked limit
        // was negative there.
        assert_eq!(limited(50, 1024, 1088), 0);
    }
}
