//! DirectDraw, as COM objects in guest memory backed by plain buffers: 16 bits a
//! pixel, or 8 bits with a palette when the game sets such a display mode.
//! Everything is software here: a frame is whatever the primary surface holds.

use crate::cpu::{Cpu, GuestFn};
use std::collections::HashMap;

const DD_OK: u32 = 0;
const DDERR_GENERIC: u32 = 0x8000_4005;
const SURFACE_DESC_SIZE: u32 = 0x6c;
const PIXEL_FORMAT_SIZE: u32 = 32;
const DESC_PIXEL_FORMAT: u32 = 0x48;
const DESC_CAPS: u32 = 0x68;
const CAPS_PRIMARY: u32 = 0x200;
const DDSD_ALL: u32 = 0x100f;
const BLT_COLORFILL: u32 = 0x400;
const BLT_KEYSRC: u32 = 0x8000;
const FX_FILL_COLOR: u32 = 0x50;
const FAST_SRCCOLORKEY: u32 = 1;

#[derive(Clone, Copy, Default)]
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub pixels: u32,
    pub back: u32,
    pub key: u16,
    /// Bytes a pixel: 2, or 1 for a surface that holds palette indices.
    pub bytes: u32,
}

impl Surface {
    fn at(&self, x: u32, y: u32) -> u32 {
        self.pixels + (y * self.width + x) * self.bytes
    }
}

pub struct Draw {
    pub surfaces: HashMap<u32, Surface>,
    pub primary: u32,
    pub frames: u64,
    pub last_flip: std::time::Instant,
    /// When the last frame was due to be shown.
    pub last_target: std::time::Instant,
    pub display_vtable: u32,
    pub surface_vtable: u32,
    pub clipper_vtable: u32,
    pub palette_vtable: u32,
    /// The table of the later display interfaces, whose SetDisplayMode takes
    /// two more arguments than the first one's.
    pub display2_vtable: u32,
    /// Bits a pixel of the display mode, which new surfaces take.
    pub depth: u32,
    /// Each palette object's 256 colours, as red, green and blue.
    pub palettes: HashMap<u32, Vec<[u8; 3]>>,
    /// The palette set on the primary surface.
    pub shown_palette: u32,
    /// An 8-bit frame turned into 16-bit pixels for the window.
    pub converted: Vec<u16>,
    /// A picture the game drew on its window with GDI, as 16-bit pixels of the
    /// game's screen size. It is what the window shows until the next Flip.
    pub window_picture: Option<Vec<u16>>,
    /// A wider battlefield than the game's own, which a mod builds from
    /// extra drawing passes: width, height and 8-bit pixels in the shown
    /// palette. Only scripts look at it so far (`wide:NAME`).
    pub wide: Option<(u32, u32, Vec<u8>)>,
    /// How the window's picture is put together from a larger display that a
    /// mod gave the game. `None`, or a mark that lapsed, shows the top left
    /// 640x480 of the primary surface, which the game's other screens use.
    pub layout: Option<super::layout::Layout>,
    /// The flip count when the mod last drew a frame for `layout`.
    pub layout_mark: u64,
}

impl Default for Draw {
    fn default() -> Draw {
        Draw {
            surfaces: HashMap::new(),
            primary: 0,
            frames: 0,
            last_flip: std::time::Instant::now(),
            last_target: std::time::Instant::now(),
            display_vtable: 0,
            surface_vtable: 0,
            clipper_vtable: 0,
            palette_vtable: 0,
            display2_vtable: 0,
            depth: 16,
            palettes: HashMap::new(),
            shown_palette: 0,
            converted: Vec::new(),
            window_picture: None,
            wide: None,
            layout: None,
            layout_mark: 0,
        }
    }
}

pub type Method = (u32, u32, GuestFn);

pub fn build_vtable(cpu: &mut Cpu, name: &str, slots: u32, methods: &[Method]) -> u32 {
    let table = cpu.allocate(slots * 4);
    for slot in 0..slots {
        let offset = slot * 4;
        let method = methods.iter().find(|(at, _, _)| *at == offset);
        let label = format!("{name} method {offset:#x}");
        let address = cpu.thunk(&label, method.map(|(_, _, function)| *function));
        cpu.w32(table + offset, address);
    }
    table
}

pub fn object(cpu: &mut Cpu, vtable: u32) -> u32 {
    let at = cpu.allocate(8);
    cpu.w32(at, vtable);
    at
}

/// Most methods just succeed. The count includes `this`.
macro_rules! method {
    ($offset:expr, $arguments:expr, |$cpu:ident| $body:block) => {
        ($offset, $arguments, (|$cpu: &mut Cpu| { let result: u32 = $body; $cpu.finish(result, $arguments); }) as GuestFn)
    };
}

fn query_interface(cpu: &mut Cpu) -> u32 {
    let (this, out) = (cpu.arg(0), cpu.arg(2));
    cpu.w32(out, this);
    DD_OK
}

fn common() -> [Method; 3] {
    [
        method!(0x00, 3, |cpu| { query_interface(cpu) }),
        method!(0x04, 1, |_cpu| { 1 }),
        method!(0x08, 1, |_cpu| { 0 }),
    ]
}

fn write_pixel_format(cpu: &mut Cpu, at: u32, bytes: u32) {
    const RGB: u32 = 0x40;
    const PALETTE_INDEXED_8: u32 = 0x20;
    cpu.fill(at, PIXEL_FORMAT_SIZE, 0);
    cpu.w32(at, PIXEL_FORMAT_SIZE);
    if bytes == 1 {
        cpu.w32(at + 4, RGB | PALETTE_INDEXED_8);
        cpu.w32(at + 12, 8);
        return;
    }
    cpu.w32(at + 4, RGB);
    cpu.w32(at + 12, 16);
    cpu.w32(at + 16, 0xf800);
    cpu.w32(at + 20, 0x07e0);
    cpu.w32(at + 24, 0x001f);
}

fn read_pixel(cpu: &Cpu, surface: &Surface, x: u32, y: u32) -> u16 {
    if surface.bytes == 1 { cpu.r8(surface.at(x, y)) as u16 } else { cpu.r16(surface.at(x, y)) }
}

fn write_pixel(cpu: &mut Cpu, surface: &Surface, x: u32, y: u32, value: u16) {
    if surface.bytes == 1 { cpu.w8(surface.at(x, y), value as u8) } else { cpu.w16(surface.at(x, y), value) }
}

fn write_description(cpu: &mut Cpu, at: u32, surface: &Surface) {
    cpu.fill(at, SURFACE_DESC_SIZE, 0);
    cpu.w32(at, SURFACE_DESC_SIZE);
    cpu.w32(at + 4, DDSD_ALL);
    cpu.w32(at + 8, surface.height);
    cpu.w32(at + 12, surface.width);
    cpu.w32(at + 16, surface.width * surface.bytes);
    cpu.w32(at + 0x24, surface.pixels);
    write_pixel_format(cpu, at + DESC_PIXEL_FORMAT, surface.bytes);
}

/// A surface with its pixels black, or 0 if the heap can't hold one of that size.
fn new_surface(cpu: &mut Cpu, width: u32, height: u32) -> u32 {
    let vtable = cpu.host.draw.surface_vtable;
    let bytes = cpu.host.draw.depth / 8;
    let size = width.checked_mul(height).and_then(|pixels| pixels.checked_mul(bytes)).unwrap_or(u32::MAX);
    let pixels = cpu.allocate(size);
    if pixels == 0 {
        return 0;
    }
    cpu.fill(pixels, size, 0);
    let at = object(cpu, vtable);
    cpu.host.draw.surfaces.insert(at, Surface { width, height, pixels, back: 0, key: 0, bytes });
    at
}

fn create_surface(cpu: &mut Cpu) -> u32 {
    const DDERR_OUTOFMEMORY: u32 = 0x8007_000e;
    const FLAG_BACK_BUFFERS: u32 = 0x20;
    let (desc, out) = (cpu.arg(1), cpu.arg(2));
    let flags = cpu.r32(desc + 4);
    let caps = cpu.r32(desc + DESC_CAPS);
    let primary = caps & CAPS_PRIMARY != 0;
    let (mut width, mut height) = (cpu.r32(desc + 12), cpu.r32(desc + 8));
    if primary {
        (width, height) = cpu.host.display;
    }
    let surface = new_surface(cpu, width, height);
    if surface == 0 {
        return DDERR_OUTOFMEMORY;
    }
    if primary {
        cpu.host.draw.primary = surface;
        if flags & FLAG_BACK_BUFFERS != 0 {
            let back = new_surface(cpu, width, height);
            cpu.host.draw.surfaces.get_mut(&surface).unwrap().back = back;
        }
    }
    cpu.w32(out, surface);
    DD_OK
}

fn surface_of(cpu: &Cpu, at: u32) -> Surface {
    *cpu.host.draw.surfaces.get(&at).unwrap_or_else(|| panic!("no surface at {at:#x}"))
}

fn flip(cpu: &mut Cpu) -> u32 {
    let this = cpu.arg(0);
    let front = surface_of(cpu, this);
    if front.back != 0 {
        let back = surface_of(cpu, front.back);
        cpu.host.draw.surfaces.get_mut(&this).unwrap().pixels = back.pixels;
        cpu.host.draw.surfaces.get_mut(&front.back).unwrap().pixels = front.pixels;
    }
    cpu.host.draw.frames += 1;
    cpu.host.draw.window_picture = None;
    cpu.host.menu_picked = false;
    wait_for_refresh(cpu);
    super::video::pump(cpu);
    DD_OK
}

/// A real Flip waits for the display, and game timing depends on that.
pub fn wait_for_refresh(cpu: &mut Cpu) {
    use std::time::{Duration, Instant};
    const STALE: Duration = Duration::from_millis(250);
    let (refresh, vsync, shown) = match cpu.host.video.as_ref() {
        Some(video) => (video.refresh(), video.vsync(), video.last_present()),
        None => (super::video::DEFAULT_REFRESH, false, cpu.host.draw.last_flip),
    };
    let period = cpu.host.frame_period.filter(|(_, set)| set.elapsed() < STALE).map(|(period, _)| period);
    let interval = period.unwrap_or(refresh);
    cpu.host.paced_since_limiter = true;
    let target = if vsync {
        // Presenting waits for the next refresh, so aiming half a refresh
        // early rounds the period to a whole number of refreshes, and every
        // frame stays on screen as long as the one before. The second bound
        // keeps the pace if presenting stops waiting, as some drivers do for a
        // hidden window.
        (shown + interval.saturating_sub(refresh / 2)).max(cpu.host.draw.last_target + interval.mul_f32(0.9))
    } else {
        cpu.host.draw.last_flip + interval
    };
    let now = Instant::now();
    if target > now {
        super::sleep(cpu, target - now);
    }
    cpu.host.draw.last_target = target;
    let finished = Instant::now();
    let frame = finished - cpu.host.draw.last_flip;
    cpu.host.draw.last_flip = finished;
    if cpu.trace_filter.as_deref() == Some("frames") {
        println!("frame took {:.1} ms", frame.as_secs_f64() * 1000.0);
    }
    // Kept for the script's `fps` step; a run with no script never reads them.
    const KEPT: usize = 1 << 16;
    if cpu.host.shown_frames.len() < KEPT && !cpu.host.script.steps.is_empty() {
        cpu.host.shown_frames.push(frame.as_secs_f32() * 1000.0);
    }
    if let Some(video) = cpu.host.video.as_mut() {
        video.record_frame(frame.as_secs_f32() * 1000.0);
    }
}

fn rectangle(cpu: &Cpu, at: u32, surface: &Surface) -> (u32, u32, u32, u32) {
    if at == 0 {
        (0, 0, surface.width, surface.height)
    } else {
        (cpu.r32(at), cpu.r32(at + 4), cpu.r32(at + 8), cpu.r32(at + 12))
    }
}

fn copy_pixels(cpu: &mut Cpu, target: &Surface, (x, y): (u32, u32), source: &Surface, (left, top, right, bottom): (u32, u32, u32, u32), key: Option<u16>) {
    for row in 0..bottom.saturating_sub(top) {
        if y + row >= target.height || top + row >= source.height {
            break;
        }
        for column in 0..right.saturating_sub(left) {
            if x + column >= target.width || left + column >= source.width {
                break;
            }
            let value = read_pixel(cpu, source, left + column, top + row);
            if key != Some(value) {
                write_pixel(cpu, target, x + column, y + row, value);
            }
        }
    }
}

fn blt(cpu: &mut Cpu) -> u32 {
    let (this, target_rect, source_at, source_rect, flags, fx) = (cpu.arg(0), cpu.arg(1), cpu.arg(2), cpu.arg(3), cpu.arg(4), cpu.arg(5));
    let target = surface_of(cpu, this);
    let (left, top, right, bottom) = rectangle(cpu, target_rect, &target);
    if flags & BLT_COLORFILL != 0 {
        let color = cpu.r32(fx + FX_FILL_COLOR) as u16;
        for y in top..bottom.min(target.height) {
            for x in left..right.min(target.width) {
                write_pixel(cpu, &target, x, y, color);
            }
        }
        return DD_OK;
    }
    if source_at != 0 {
        let source = surface_of(cpu, source_at);
        let area = rectangle(cpu, source_rect, &source);
        let key = (flags & BLT_KEYSRC != 0).then_some(source.key);
        copy_pixels(cpu, &target, (left, top), &source, area, key);
    }
    DD_OK
}

fn blt_fast(cpu: &mut Cpu) -> u32 {
    let (this, x, y, source_at, source_rect, flags) = (cpu.arg(0), cpu.arg(1), cpu.arg(2), cpu.arg(3), cpu.arg(4), cpu.arg(5));
    let target = surface_of(cpu, this);
    let source = surface_of(cpu, source_at);
    let area = rectangle(cpu, source_rect, &source);
    let key = (flags & FAST_SRCCOLORKEY != 0).then_some(source.key);
    copy_pixels(cpu, &target, (x, y), &source, area, key);
    DD_OK
}

/// Copies PALETTEENTRY values, which are red, green, blue and flags, into a palette.
fn set_palette_entries(cpu: &mut Cpu, palette: u32, start: u32, count: u32, entries: u32) {
    for index in 0..count.min(256u32.saturating_sub(start)) {
        let at = entries + index * 4;
        let color = [cpu.r8(at), cpu.r8(at + 1), cpu.r8(at + 2)];
        if let Some(colors) = cpu.host.draw.palettes.get_mut(&palette) {
            colors[(start + index) as usize] = color;
        }
    }
}

/// The first display interface hands out the later ones through QueryInterface.
/// They are the same object here, behind a table whose SetDisplayMode takes the
/// refresh rate and flags as well.
fn query_display(cpu: &mut Cpu) -> u32 {
    const IID_DIRECT_DRAW: u32 = 0x6c14_db80;
    let (this, id, out) = (cpu.arg(0), cpu.arg(1), cpu.arg(2));
    let object_at = if cpu.r32(id) == IID_DIRECT_DRAW {
        this
    } else {
        let vtable = cpu.host.draw.display2_vtable;
        object(cpu, vtable)
    };
    cpu.w32(out, object_at);
    DD_OK
}

fn set_display_mode(cpu: &mut Cpu) -> u32 {
    let (width, height, depth) = (cpu.arg(1), cpu.arg(2), cpu.arg(3));
    if depth != 8 && depth != 16 {
        return DDERR_GENERIC;
    }
    cpu.host.display = (width, height);
    cpu.host.draw.depth = depth;
    DD_OK
}

/// Calls the game back once for each display mode there is: the game's own
/// screen size, in 8 and 16 bits a pixel.
fn enumerate_modes(cpu: &mut Cpu) -> u32 {
    let (context, callback) = (cpu.arg(3), cpu.arg(4));
    let description = cpu.allocate(SURFACE_DESC_SIZE);
    for bytes in [1, 2] {
        let mode = Surface { width: super::GAME_WIDTH as u32, height: super::GAME_HEIGHT as u32, pixels: 0, back: 0, key: 0, bytes };
        write_description(cpu, description, &mode);
        const STOP: u32 = 0;
        if super::call_guest(cpu, callback, &[description, context]) == STOP {
            break;
        }
    }
    cpu.release(description);
    DD_OK
}

/// The frame for the window, as 16-bit pixels with no gaps between rows:
/// where they are, and its width and height: the top left 640x480 of the
/// primary surface, or what `Draw::layout` makes of a larger one.
pub fn frame_for_window(cpu: &mut Cpu) -> Option<(*const u8, u32, u32)> {
    let (game_width, game_height) = (super::GAME_WIDTH as u32, super::GAME_HEIGHT as u32);
    // A DOS program's picture is what it drew in video memory.
    if cpu.host.timers.dos {
        let picture = super::vga::frame(cpu)?;
        cpu.host.draw.converted = picture;
        return Some((cpu.host.draw.converted.as_ptr() as *const u8, game_width, game_height));
    }
    if let Some(picture) = &cpu.host.draw.window_picture {
        return Some((picture.as_ptr() as *const u8, game_width, game_height));
    }
    let surface = *cpu.host.draw.surfaces.get(&cpu.host.draw.primary)?;
    let (width, height) = (game_width.min(surface.width), game_height.min(surface.height));
    if surface.bytes == 2 && width == surface.width {
        return Some((unsafe { cpu.memory.add(surface.pixels as usize) } as *const u8, width, height));
    }
    let colors = shown_colors(cpu);
    let table: Vec<u16> = colors.iter().map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
    if let Some((size, indices)) = laid_out(cpu, &surface) {
        cpu.host.draw.converted = indices.iter().map(|&index| table[index as usize]).collect();
        return Some((cpu.host.draw.converted.as_ptr() as *const u8, size.0, size.1));
    }
    let mut converted = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let row = surface.pixels + y * surface.width * surface.bytes;
        if surface.bytes == 2 {
            converted.extend((0..width).map(|x| cpu.r16(row + x * 2)));
        } else {
            converted.extend(cpu.bytes(row, width).iter().map(|&index| table[index as usize]));
        }
    }
    cpu.host.draw.converted = converted;
    Some((cpu.host.draw.converted.as_ptr() as *const u8, width, height))
}

/// The game's whole surface and the layout it is shown with, for a window that
/// puts the parts together itself: pixels as `frame_for_window` gives them,
/// width and height. None when no mod lays the screen out.
pub fn parts_for_window(cpu: &mut Cpu) -> Option<(*const u8, u32, u32, super::layout::Layout)> {
    let surface = *cpu.host.draw.surfaces.get(&cpu.host.draw.primary)?;
    let layout = layout(cpu).filter(|_| surface.bytes == 1)?.clone();
    let table: Vec<u16> = shown_colors(cpu).iter().map(|c| (c[0] as u16 >> 3) << 11 | (c[1] as u16 >> 2) << 5 | c[2] as u16 >> 3).collect();
    cpu.host.draw.converted = cpu.bytes(surface.pixels, surface.width * surface.height).iter().map(|&index| table[index as usize]).collect();
    Some((cpu.host.draw.converted.as_ptr() as *const u8, surface.width, surface.height, layout))
}

/// How many flips `Draw::layout` lasts after the mod last marked a frame.
const LAYOUT_FRAMES: u64 = 2;

/// The layout in use: only while the mod still marks frames as drawn for it.
pub fn layout(cpu: &Cpu) -> Option<&super::layout::Layout> {
    let draw = &cpu.host.draw;
    draw.layout.as_ref().filter(|_| draw.frames <= draw.layout_mark + LAYOUT_FRAMES && draw.window_picture.is_none())
}

/// The size of the picture the window shows, which `host.pointer` is in.
pub fn picture_size(cpu: &Cpu) -> (u32, u32) {
    layout(cpu).map_or((super::GAME_WIDTH as u32, super::GAME_HEIGHT as u32), |layout| layout.size)
}

/// The picture `layout` makes of an 8-bit surface: its size and pixels.
fn laid_out(cpu: &Cpu, surface: &Surface) -> Option<((u32, u32), Vec<u8>)> {
    let layout = layout(cpu).filter(|_| surface.bytes == 1)?;
    Some((layout.size, layout.compose(cpu.bytes(surface.pixels, surface.width * surface.height), surface.width)))
}

/// Rows of a `.JV` video's picture on the screen: Z's files are 320x200 (the
/// header after the copyright text), and its player doubles them to 640x400.
const VIDEO_ROWS: u32 = 400;

/// While a Windows game plays a video (a `.JV` file is open, as in Z), the
/// height of the black bars the player leaves above and below the video's
/// 640x400 picture, so the window can show the picture as large as it fits,
/// keeping its shape. Always the same, not measured from the frames: many of
/// Z's scenes have black bars of their own, and a measured crop zoomed in on
/// a video's dark first scene and out again at the next one (user,
/// 2026-12-16). Those bars of the video's own stay, as in the original.
///
/// Z's pictures between the videos (YOU WON, the level's name while it
/// loads) are 640x400 between the same bars, so they get the same crop, and
/// keep the videos' size (user, 2026-12-16). They aren't marked as such in
/// the game, so a frame counts as one when both bars are wholly black and the
/// picture between them isn't: the missions' control bar fills the bottom
/// rows, and the title and menus fill the screen.
pub fn video_bar(cpu: &Cpu) -> Option<u32> {
    if cpu.host.timers.dos || cpu.host.draw.window_picture.is_some() || layout(cpu).is_some() {
        return None;
    }
    let surface = cpu.host.draw.surfaces.get(&cpu.host.draw.primary)?;
    // A mod's larger display holds these screens in its top left 640x480.
    let (width, height) = (surface.width.min(super::GAME_WIDTH as u32), surface.height.min(super::GAME_HEIGHT as u32));
    if surface.bytes != 1 || surface.width == 0 || height <= VIDEO_ROWS {
        return None;
    }
    let bar = (height - VIDEO_ROWS) / 2;
    let playing = cpu.host.files.values().any(|open| open.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jv")));
    if playing {
        return Some(bar);
    }
    let colors = shown_colors(cpu);
    let black = |rows: std::ops::Range<u32>| {
        let mut rows = rows.map(|y| cpu.bytes(surface.pixels + y * surface.width, width));
        rows.all(|row| row.iter().all(|&i| colors[i as usize] == [0, 0, 0]))
    };
    let bars_black = black(0..bar) && black(height - bar..height);
    (bars_black && !black(bar..height - bar)).then_some(bar)
}

/// The palette on screen: the one set on the primary surface, or grey steps
/// before the game sets one.
fn shown_colors(cpu: &Cpu) -> Vec<[u8; 3]> {
    let draw = &cpu.host.draw;
    draw.palettes.get(&draw.shown_palette).cloned().unwrap_or_else(|| (0..=255).map(|v| [v; 3]).collect())
}

fn build_tables(cpu: &mut Cpu) {
    if cpu.host.draw.display_vtable != 0 {
        return;
    }
    let mut display = common().to_vec();
    display.extend([
        method!(0x10, 4, |cpu| {
            let vtable = cpu.host.draw.clipper_vtable;
            let clipper = object(cpu, vtable);
            let out = cpu.arg(2);
            cpu.w32(out, clipper);
            DD_OK
        }),
        method!(0x14, 5, |cpu| {
            let vtable = cpu.host.draw.palette_vtable;
            let palette = object(cpu, vtable);
            let (entries, out) = (cpu.arg(2), cpu.arg(3));
            cpu.host.draw.palettes.insert(palette, vec![[0; 3]; 256]);
            if entries != 0 {
                set_palette_entries(cpu, palette, 0, 256, entries);
            }
            cpu.w32(out, palette);
            DD_OK
        }),
        method!(0x18, 4, |cpu| { create_surface(cpu) }),
        method!(0x20, 5, |cpu| { enumerate_modes(cpu) }),
        method!(0x28, 1, |_cpu| { DD_OK }),
        method!(0x2c, 3, |cpu| {
            // The game's own drawing does everything: no hardware help is claimed
            // beyond plain copies and colour fills.
            const CAPS_BLT: u32 = 0x40;
            const CAPS_BLT_COLOR_FILL: u32 = 0x0400_0000;
            for at in [cpu.arg(1), cpu.arg(2)] {
                if at != 0 {
                    let size = cpu.r32(at);
                    cpu.fill(at + 4, size.saturating_sub(4), 0);
                    cpu.w32(at + 4, CAPS_BLT | CAPS_BLT_COLOR_FILL);
                }
            }
            DD_OK
        }),
        method!(0x4c, 1, |_cpu| { DD_OK }),
        method!(0x50, 3, |_cpu| { DD_OK }),
        method!(0x54, 4, |cpu| { set_display_mode(cpu) }),
        method!(0x58, 3, |_cpu| { DD_OK }),
    ]);
    display[0] = method!(0x00, 3, |cpu| { query_display(cpu) });
    let mut display2 = display.clone();
    let mode = display2.iter().position(|(offset, _, _)| *offset == 0x54).unwrap();
    display2[mode] = method!(0x54, 6, |cpu| { set_display_mode(cpu) });
    let mut surface = common().to_vec();
    surface.extend([
        method!(0x14, 6, |cpu| { blt(cpu) }),
        method!(0x1c, 6, |cpu| { blt_fast(cpu) }),
        method!(0x2c, 3, |cpu| { flip(cpu) }),
        method!(0x30, 3, |cpu| {
            let (this, out) = (cpu.arg(0), cpu.arg(2));
            let back = surface_of(cpu, this).back;
            cpu.w32(out, back);
            if back != 0 { DD_OK } else { DDERR_GENERIC }
        }),
        method!(0x34, 2, |_cpu| { DD_OK }),
        method!(0x48, 2, |_cpu| { DD_OK }),
        method!(0x54, 2, |cpu| {
            let (this, at) = (cpu.arg(0), cpu.arg(1));
            let bytes = surface_of(cpu, this).bytes;
            write_pixel_format(cpu, at, bytes);
            DD_OK
        }),
        method!(0x58, 2, |cpu| {
            let (this, at) = (cpu.arg(0), cpu.arg(1));
            let surface = surface_of(cpu, this);
            write_description(cpu, at, &surface);
            DD_OK
        }),
        method!(0x60, 1, |_cpu| { DD_OK }),
        method!(0x64, 5, |cpu| {
            let (this, at) = (cpu.arg(0), cpu.arg(2));
            let surface = surface_of(cpu, this);
            write_description(cpu, at, &surface);
            DD_OK
        }),
        method!(0x6c, 1, |_cpu| { DD_OK }),
        method!(0x70, 2, |_cpu| { DD_OK }),
        method!(0x74, 3, |cpu| {
            let (this, key) = (cpu.arg(0), cpu.arg(2));
            if key != 0 {
                let value = cpu.r32(key) as u16;
                cpu.host.draw.surfaces.get_mut(&this).unwrap().key = value;
            }
            DD_OK
        }),
        method!(0x7c, 2, |cpu| {
            let palette = cpu.arg(1);
            if palette != 0 {
                cpu.host.draw.shown_palette = palette;
            }
            DD_OK
        }),
        method!(0x80, 2, |_cpu| { DD_OK }),
    ]);
    let mut clipper = common().to_vec();
    clipper.extend([method!(0x20, 3, |_cpu| { DD_OK })]);
    let mut palette = common().to_vec();
    palette.extend([
        method!(0x10, 5, |cpu| {
            let (this, start, count, out) = (cpu.arg(0), cpu.arg(2), cpu.arg(3), cpu.arg(4));
            let colors = cpu.host.draw.palettes.get(&this).cloned().unwrap_or_default();
            for (index, color) in colors.iter().enumerate().skip(start as usize).take(count as usize) {
                let at = out + (index as u32 - start) * 4;
                cpu.w32(at, u32::from_le_bytes([color[0], color[1], color[2], 0]));
            }
            DD_OK
        }),
        method!(0x18, 5, |cpu| {
            let (this, start, count, entries) = (cpu.arg(0), cpu.arg(2), cpu.arg(3), cpu.arg(4));
            set_palette_entries(cpu, this, start, count, entries);
            DD_OK
        }),
    ]);

    cpu.host.draw.display_vtable = build_vtable(cpu, "IDirectDraw", 23, &display);
    cpu.host.draw.display2_vtable = build_vtable(cpu, "IDirectDraw2", 24, &display2);
    cpu.host.draw.surface_vtable = build_vtable(cpu, "IDirectDrawSurface", 36, &surface);
    cpu.host.draw.clipper_vtable = build_vtable(cpu, "IDirectDrawClipper", 9, &clipper);
    cpu.host.draw.palette_vtable = build_vtable(cpu, "IDirectDrawPalette", 7, &palette);
}

/// The primary surface's pixels as RGB, for a screenshot or the window.
/// `DrawDibDraw`: the game draws a Windows bitmap on its window, as Z does with
/// its title picture. `header` is a BITMAPINFOHEADER followed by its colours,
/// and `bits` the pixels, or 0 when they follow the colours. Bitmaps of 8 and
/// 24 bits a pixel are drawn, from the top left, cut to the game's screen.
pub fn draw_dib(cpu: &mut Cpu, header: u32, bits: u32) -> bool {
    let (width, height, depth) = (cpu.r32(header + 4), cpu.r32(header + 8) as i32, cpu.r16(header + 14) as u32);
    if depth != 8 && depth != 24 || width == 0 || height == 0 || width > 4096 || height.unsigned_abs() > 4096 {
        return false;
    }
    let colors = if depth == 8 { match cpu.r32(header + 32) { 0 => 256, used => used.min(256) } } else { 0 };
    let table = header + cpu.r32(header);
    let bits = if bits != 0 { bits } else { table + colors * 4 };
    let stride = (width * depth / 8 + 3) & !3;
    let to_565 = |blue: u8, green: u8, red: u8| (red as u16 >> 3) << 11 | (green as u16 >> 2) << 5 | blue as u16 >> 3;
    let (screen_width, screen_height) = (super::GAME_WIDTH as u32, super::GAME_HEIGHT as u32);
    let mut picture = vec![0u16; (screen_width * screen_height) as usize];
    for y in 0..height.unsigned_abs().min(screen_height) {
        // A positive height means the rows are stored bottom first.
        let row = bits + stride * if height > 0 { height as u32 - 1 - y } else { y };
        for x in 0..width.min(screen_width) {
            let at = if depth == 8 { table + cpu.r8(row + x) as u32 * 4 } else { row + x * 3 };
            picture[(y * screen_width + x) as usize] = to_565(cpu.r8(at), cpu.r8(at + 1), cpu.r8(at + 2));
        }
    }
    cpu.host.draw.window_picture = Some(picture);
    cpu.host.draw.frames += 1;
    true
}

/// The wider battlefield a mod built, as RGB.
pub fn wide_frame(cpu: &Cpu) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height, indices) = cpu.host.draw.wide.as_ref()?;
    let colors = shown_colors(cpu);
    Some((*width, *height, indices.iter().flat_map(|&index| colors[index as usize]).collect()))
}

pub fn current_frame(cpu: &Cpu) -> Option<(u32, u32, Vec<u8>)> {
    if let Some(picture) = &cpu.host.draw.window_picture {
        let bytes = picture.iter().flat_map(|p| [((p >> 11) as u32 * 255 / 31) as u8, ((p >> 5 & 63) as u32 * 255 / 63) as u8, ((p & 31) as u32 * 255 / 31) as u8]);
        return Some((super::GAME_WIDTH as u32, super::GAME_HEIGHT as u32, bytes.collect()));
    }
    let from_card = super::glide::front_from_card(cpu);
    let front = from_card.as_ref().map(|(width, height, pixels)| (*width, *height, &pixels[..]));
    if let Some((width, height, pixels)) = front.or_else(|| super::glide::front(cpu)) {
        let bytes = pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        return Some((width as u32, height as u32, bytes));
    }
    let surface = *cpu.host.draw.surfaces.get(&cpu.host.draw.primary)?;
    let colors = shown_colors(cpu);
    if let Some((size, indices)) = laid_out(cpu, &surface) {
        return Some((size.0, size.1, indices.iter().flat_map(|&index| colors[index as usize]).collect()));
    }
    let (width, height) = ((super::GAME_WIDTH as u32).min(surface.width), (super::GAME_HEIGHT as u32).min(surface.height));
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        let row = surface.pixels + y * surface.width * surface.bytes;
        for x in 0..width {
            if surface.bytes == 1 {
                pixels.extend(colors[cpu.r8(row + x) as usize]);
            } else {
                let value = cpu.r16(row + x * 2) as u32;
                pixels.push(((value >> 11) * 255 / 31) as u8);
                pixels.push((((value >> 5) & 63) * 255 / 63) as u8);
                pixels.push(((value & 31) * 255 / 31) as u8);
            }
        }
    }
    Some((width, height, pixels))
}

pub fn find(name: &str) -> Option<GuestFn> {
    super::table! { name;
        "DirectDrawCreate" 3 |cpu| {
            build_tables(cpu);
            let vtable = cpu.host.draw.display_vtable;
            let at = object(cpu, vtable);
            let out = cpu.arg(1);
            cpu.w32(out, at);
            DD_OK
        }
        "DirectDrawCreateClipper" 3 |cpu| {
            build_tables(cpu);
            let vtable = cpu.host.draw.clipper_vtable;
            let at = object(cpu, vtable);
            let out = cpu.arg(1);
            cpu.w32(out, at);
            DD_OK
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIXELS: u32 = 0x10_0000;

    /// A 640x480 8-bit primary surface, its rows filled with grey from
    /// `top` to `bottom` and black elsewhere (no palette set: index 0 is black).
    fn frame(cpu: &mut Cpu, top: u32, bottom: u32) {
        cpu.host.draw.primary = 1;
        cpu.host.draw.surfaces.insert(1, Surface { width: 640, height: 480, pixels: PIXELS, bytes: 1, ..Default::default() });
        for y in 0..480 {
            let index = if (top..bottom).contains(&y) { 200 } else { 0 };
            for x in 0..640 {
                cpu.w8(PIXELS + y * 640 + x, index);
            }
        }
    }

    fn open_video(cpu: &mut Cpu) {
        let file = super::super::FileData::Memory(std::io::Cursor::new(Vec::new()));
        cpu.host.files.insert(7, super::super::OpenFile::new(file, "CUTS/E_DWINT2.JV".into()));
    }

    #[test]
    fn a_video_is_cropped_to_its_640x400_picture_whatever_a_frame_shows() {
        let mut cpu = crate::cpu::test_cpu();
        open_video(&mut cpu);
        // A scene with black bars of its own, a frame reaching the screen's
        // edges, an all-black frame and a full picture: always the same 40 rows.
        for (top, bottom) in [(100, 380), (0, 480), (0, 0), (40, 440)] {
            frame(&mut cpu, top, bottom);
            assert_eq!(video_bar(&cpu), Some(40), "picture rows {top} to {bottom}");
        }
    }

    #[test]
    fn a_picture_between_the_videos_bars_gets_their_crop() {
        // YOU WON and the level's name: 640x400 between 40 black rows.
        let mut cpu = crate::cpu::test_cpu();
        frame(&mut cpu, 40, 440);
        assert_eq!(video_bar(&cpu), Some(40));
        // A dark picture, black near its own edges, still counts.
        frame(&mut cpu, 100, 380);
        assert_eq!(video_bar(&cpu), Some(40));
    }

    #[test]
    fn missions_menus_and_black_frames_keep_the_whole_screen() {
        let mut cpu = crate::cpu::test_cpu();
        // The title or a menu, filling the screen.
        frame(&mut cpu, 0, 480);
        assert_eq!(video_bar(&cpu), None);
        // A mission scrolled to the map's black top edge: the control bar
        // still fills the bottom rows.
        frame(&mut cpu, 60, 480);
        assert_eq!(video_bar(&cpu), None);
        // A picture reaching into one bar.
        frame(&mut cpu, 20, 440);
        assert_eq!(video_bar(&cpu), None);
        // An all-black frame, as between screens.
        frame(&mut cpu, 0, 0);
        assert_eq!(video_bar(&cpu), None);
    }
}
