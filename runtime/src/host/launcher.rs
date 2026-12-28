//! A settings screen before the game starts: the game folder, how sharp 3D is,
//! window or fullscreen, the game's own switches, and the mods that can be
//! turned off, on tabs (Main, Graphics, Sound, Hotkeys, Advanced). It writes in the
//! shared host crate's bitmap fonts (`recomp_host::font`), works with the mouse, the keyboard
//! and a controller (LB and RB change tabs), and keeps the choices for next time.

use crate::host::{disc, hotkeys, midi};
use crate::host::video::{symbol, Event};
use crate::loader::{self, Game, Settings};
use crate::sys;
use recomp_host::font;
// The launcher's logical screen, the same in every runtime.
use recomp_host::screen::{HEIGHT, MARGIN, WIDTH};
use recomp_host::tabs::{self, Tab};
// Where settings and files go is the host crate's, the same code in every runtime.
pub(crate) use recomp_host::settings::{files_folder, program_folder, program_name, xdg_on};
use recomp_host::settings::{settings_beside_program, with_setting, OLD_SETTINGS_FILE, SETTINGS_HEADER, SETTINGS_OWNER, USER_SETTINGS_FILE, XDG_OFFERED};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Mutex;

mod message;

type Pointer = *mut c_void;

const INIT_VIDEO: u32 = 0x20;
const INIT_GAMEPAD: u32 = 0x2000;
const WINDOW_RESIZABLE: u64 = 0x20;
const LOGICAL_LETTERBOX: c_int = 2;
const PIXELFORMAT_RGBA32: u32 = 0x1676_2004;
const ICON_SIZE: c_int = 64;
const EVENT_QUIT: u32 = 0x100;
const EVENT_KEY_DOWN: u32 = 0x300;
const EVENT_MOUSE_MOTION: u32 = 0x400;
const EVENT_MOUSE_BUTTON_DOWN: u32 = 0x401;
const EVENT_GAMEPAD_BUTTON_DOWN: u32 = 0x651;
const EVENT_GAMEPAD_ADDED: u32 = 0x653;
const EVENT_DROP_FILE: u32 = 0x1000;
const KEY_RETURN: u32 = 13;
const KEY_ESCAPE: u32 = 27;
const KEY_SPACE: u32 = 32;
const KEY_RIGHT: u32 = 0x4000_004f;
const KEY_LEFT: u32 = 0x4000_0050;
const KEY_DOWN: u32 = 0x4000_0051;
const KEY_UP: u32 = 0x4000_0052;
const BUTTON_SOUTH: u8 = 0;
const BUTTON_EAST: u8 = 1;
const BUTTON_WEST: u8 = 2;
const KEY_BACKSPACE: u32 = 8;
const KEY_DELETE: u32 = 0x7f;
const BUTTON_START: u8 = 6;
const BUTTON_UP: u8 = 11;
const BUTTON_DOWN: u8 = 12;
const BUTTON_LEFT: u8 = 13;
const BUTTON_RIGHT: u8 = 14;

/// The screen is laid out at 320x240 (`recomp_host::screen`), and scaled up to the window.
/// How many characters of the usual font fit a row's line.
const LONGEST_TEXT: usize = ((WIDTH - 2.0 * MARGIN - 8.0) / 8.0) as usize;
/// The window opens at the largest whole scale of 320x240 that fits the screen's usable area
/// with room for a title bar, up to this.
const WINDOW_SCALE: c_int = 4;
/// When the screen's size isn't known: 640x480, which fits a 1024x768 screen.
const FALLBACK_WINDOW_SCALE: c_int = 2;
/// Room for the window's title bar and frame, which the usable area doesn't take off.
const WINDOW_FRAME: c_int = 48;

/// The window's scale for a usable screen area of `usable` (width, height), if known.
fn window_scale(usable: Option<(c_int, c_int)>) -> c_int {
    match usable {
        Some((width, height)) if width > 0 && height > 0 => {
            let fits = (width / WIDTH as c_int).min((height - WINDOW_FRAME) / HEIGHT as c_int);
            fits.clamp(1, WINDOW_SCALE)
        }
        _ => FALLBACK_WINDOW_SCALE,
    }
}
/// How many characters of the small font (6 pixels wide) fit a line, such as the game folder's
/// path, which is written small so a long one fits on two lines.
const SMALL_LONGEST: usize = ((WIDTH - 2.0 * MARGIN - 8.0) / 6.0) as usize;
/// The header line `TITLE - RUST - version` gets the window's width less 4
/// pixels at each side. The recompiler refuses a title too long for it even in
/// the small font (`HEADER_LONGEST` in its `main.rs`), so it's never cut off.
const HEADER_ROOM: f32 = WIDTH - 8.0;
/// The height of the header's text line for the plain look; the leather plaque and the metal
/// bar have their own middles.
const HEADER_MIDDLE: f32 = 16.0;

/// Z's iron header bar: as wide as the rows below it (user, 2026-12-11), not the whole window.
const IRON_BAR: [f32; 4] = [MARGIN, 4.0, WIDTH - 2.0 * MARGIN, 22.0];
/// The middles of its two lamps, 15 pixels in from the bar's ends; each lamp is 7 wide each way.
const IRON_LAMPS: [f32; 2] = [MARGIN + 15.0, WIDTH - MARGIN - 16.0];
const IRON_LAMP_RADIUS: f32 = 7.0;

/// The font the header is written in: the usual one, or the small one when that doesn't fit.
fn header_font(title: &str, rest: &str) -> &'static font::Font {
    let characters = title.chars().count() + rest.chars().count();
    if characters as f32 * font::NORMAL.width <= HEADER_ROOM { &font::NORMAL } else { &font::SMALL }
}

/// What follows the title in the header: ` - RUST - version`, but ` - RUST` alone in the pictures
/// of the README (`snapshot`), so that a release doesn't make them stale (user, 2026-12-20).
fn header_rest(version: &str, picture: bool) -> String {
    if picture { " - RUST".to_string() } else { format!(" - RUST - {version}") }
}
const FRAME_MILLISECONDS: u32 = 16;
const FIRST_SCALE: u32 = 1;
const LAST_SCALE: u32 = 6;

pub enum Outcome {
    Start(Settings),
    Quit,
    /// SDL couldn't open a window, so the game goes on with what it had.
    Unavailable(Settings),
}

/// The launcher shows unless `--play` is given, or a run is scripted or headless.
pub fn wanted(arguments: &[String]) -> bool {
    let scripted = std::env::var("RECOMP_SCRIPT").is_ok_and(|script| !script.trim().is_empty());
    let play = arguments.iter().any(|argument| argument.eq_ignore_ascii_case("--play"));
    !play && !scripted && std::env::var_os("RECOMP_HEADLESS").is_none()
}

/// Whether this start skips the launcher, as its "Skip launcher next time" row chose, and if so
/// fills `settings` with what was saved. The launcher still opens with `--launcher`, with Shift
/// held as the program starts, and when the saved game folder no longer checks out.
pub fn skipped(game: &Game, arguments: &[String], settings: &mut Settings) -> bool {
    if arguments.iter().any(|argument| argument.eq_ignore_ascii_case("--launcher")) {
        return false;
    }
    let gave_folder = arguments.iter().any(|argument| !argument.starts_with("--"));
    load(game, settings, gave_folder);
    if !settings.skip_launcher {
        return false;
    }
    if shift_held() {
        note("Shift held: showing the launcher");
        return false;
    }
    let (status, ok) = folder_status(game, &settings.folder);
    if !ok {
        note(&format!("launcher skipping is on, but the game folder no longer checks out ({status}): showing it"));
        return false;
    }
    // A disc image or a read-only folder needs the launcher to unpack or copy it.
    let path = std::path::Path::new(&settings.folder);
    if disc::is_image(path) || !disc::is_writable(path) {
        return false;
    }
    note("skipped, as chosen; --launcher or Shift at start brings it back");
    note_settings(game, settings);
    true
}

/// Whether a Shift key is held now, before any window of ours is open.
fn shift_held() -> bool {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetAsyncKeyState(key: i32) -> i16;
        }
        const VK_SHIFT: i32 = 0x10;
        unsafe { GetAsyncKeyState(VK_SHIFT) < 0 }
    }
    #[cfg(not(windows))]
    unsafe {
        // SDL knows the keyboard only for a window that has the focus, so on Linux this
        // finds Shift only where the system tells SDL at once; `--launcher` always works.
        let library = sys::open_sdl();
        if library.is_null() {
            return false;
        }
        let init: unsafe extern "C" fn(u32) -> bool = symbol(library, "SDL_Init");
        if !init(INIT_VIDEO) {
            return false;
        }
        let pump: unsafe extern "C" fn() = symbol(library, "SDL_PumpEvents");
        let modifiers: unsafe extern "C" fn() -> u16 = symbol(library, "SDL_GetModState");
        pump();
        const SHIFT: u16 = 0x0003;
        modifiers() & SHIFT != 0
    }
}

/// Reads the hotkeys from the saved settings, for every start, the launcher's or not.
pub fn load_hotkeys(game: &Game) {
    let beside = read_beside_program(game);
    let Some(text) = beside.or_else(|| settings_path(game).and_then(|path| std::fs::read_to_string(path).ok())) else { return };
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            hotkeys::read_setting(key.trim(), value);
        }
    }
}

/// A step of the launcher in `<program>.log`, written at once in case the next one crashes.
pub(crate) fn note(text: &str) {
    crate::runlog::line(&format!("launcher: {text}"));
}

fn note_settings(game: &Game, settings: &Settings) {
    let renderer = game.renderers.get(settings.renderer).map_or("the game's only one", |(_, label)| *label);
    note(&format!("game {:?}, renderer {renderer}, scale {}, fullscreen {}, vsync {}, 3D on the processor {}", settings.folder, settings.scale, settings.fullscreen, settings.vsync, settings.processor));
    if !settings.disc.is_empty() {
        note(&format!("disc {:?}", settings.disc));
    }
    if !settings.soundfont.is_empty() {
        note(&format!("music bank {:?}", settings.soundfont));
    }
}

/// Why SDL couldn't do what was asked.
fn sdl_error() -> String {
    unsafe {
        let library = sys::open_sdl();
        if library.is_null() {
            return "SDL3 couldn't be loaded".to_string();
        }
        let error: unsafe extern "C" fn() -> *const c_char = symbol(library, "SDL_GetError");
        CStr::from_ptr(error()).to_string_lossy().into_owned()
    }
}

/// The folder `settings_path` is in, for `recomp.log` when the program's folder is read-only.
pub(crate) fn settings_folder(game: &Game) -> Option<std::path::PathBuf> {
    Some(settings_path(game)?.parent()?.to_path_buf())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    /// Picks a folder in a folder dialog. The folder itself is shown above the rows, as
    /// information.
    Folder,
    /// Picks a disc image, or a folder by a file in it.
    File,
    /// Picks the disc of an installed DOS copy, which the game reads as its CD drive.
    Disc,
    Scale,
    /// The picture's size, for a mod that shows more of the map (Z's Windows version).
    Resolution,
    /// Whether the graphics card or the processor draws Glide.
    Drawing,
    Display,
    Renderer,
    /// Whether each picture waits for the display's refresh. Off by default (user, 2026-12-11).
    Vsync,
    Language,
    Switch(usize),
    Mod(usize),
    /// The SoundFont bank the MIDI music plays on: built in, or a `.sf2` the player picks.
    Bank,
    /// Where settings, `recomp.log` and unpacked discs go: beside the program or in the XDG
    /// folders (Linux only).
    Files,
    /// Whether later starts go straight into the game. Offered once the game folder checks out.
    SkipLauncher,
    /// A key the port adds, on the Hotkeys tab: Enter waits for its new key.
    Hotkey(usize),
    /// Puts every hotkey back to its default.
    HotkeysReset,
    Start,
    Quit,
}

/// What the player picked or dropped, as the game's place: a disc image stays
/// as it is, any other file stands for the folder it's in, and a folder inside
/// the game, such as the one holding the program on a copy of a disc, stands
/// for the folder above it when only that one has the game's files.
fn game_place(game: &Game, picked: &str) -> String {
    let path = std::path::Path::new(picked);
    if disc::is_image(path) && disc::Disc::open(path).is_ok() {
        return picked.to_string();
    }
    let folder = if path.is_dir() { path.to_path_buf() } else { path.parent().map(|p| p.to_path_buf()).unwrap_or_default() };
    // A mounted CD or DVD stands for its drive, read like an image.
    if let Some(drive) = loader::disc_drive(&folder) {
        return drive.display().to_string();
    }
    let passes = |folder: &std::path::Path| loader::check_files(game, &folder.to_string_lossy()).is_ok();
    // A folder that holds only the disc image, such as a `.bin` and its `.cue`.
    if !passes(&folder) {
        if let Some(image) = disc::image_in(&folder).filter(|image| disc::Disc::open(image).is_ok()) {
            return image.display().to_string();
        }
    }
    match folder.parent() {
        Some(above) if !passes(&folder) && passes(above) => above.display().to_string(),
        _ => folder.display().to_string(),
    }
}

/// What Start does before the launcher closes: unpacks a chosen disc image beside the
/// program (see `loader::unpack_target`), copies a game folder that can't be written to,
/// such as a mounted disc whose drive can't be read, and unpacks an installed copy's
/// disc, unless an earlier start did. The image, folder and disc chosen stay what's
/// saved, and `loader::run` finds each copy again (user, 2026-11-22, in Extreme
/// Assault: the launcher forgot the image's path). Gives the title and text of a
/// failure.
fn prepare_start(game: &Game, settings: &Settings, unpacking: &mut dyn FnMut(u64, u64), copying: &mut dyn FnMut(u64, u64)) -> Result<(), (&'static str, String)> {
    let chosen = std::path::Path::new(&settings.folder);
    let copied = chosen.is_dir() && loader::disc_drive(chosen).is_none() && loader::check_files(game, &settings.folder).is_ok();
    let folder = if copied {
        loader::playable_folder(game, &settings.folder, copying).map_err(|problem| (message::COPY_FAILED, problem))?
    } else {
        loader::playable_folder(game, &settings.folder, &mut *unpacking).map_err(|problem| (message::UNPACK_FAILED, problem))?
    };
    if installed(game, &folder) {
        loader::playable_disc(game, &settings.disc, unpacking).map_err(|problem| (message::UNPACK_FAILED, problem))?;
    }
    Ok(())
}

fn progress_screen<'a>(sdl: &'a Sdl, game: &'a Game, label: &'a str) -> impl FnMut(u64, u64) + 'a {
    let mut shown = u64::MAX;
    let mut event = Event([0; 128]);
    move |written, total| {
        let percent = written * 100 / total.max(1);
        if percent == shown {
            return;
        }
        shown = percent;
        // Reading the events keeps the system from calling the window frozen.
        while unsafe { (sdl.poll)(&mut event) } {}
        sdl.background();
        sdl.header(&game.title.to_uppercase(), game.version);
        let text = format!("{label}: {percent}%");
        sdl.write((WIDTH - font::NORMAL.text_width(&text)) / 2.0, HEIGHT / 2.0 - 22.0, &text, theme().text);
        let bar = [MARGIN, HEIGHT / 2.0 + 4.0, WIDTH - 2.0 * MARGIN, 10.0];
        sdl.rect(bar, theme().panel, true);
        sdl.rect([bar[0], bar[1], bar[2] * percent as f32 / 100.0, bar[3]], theme().border, true);
        unsafe { (sdl.present)(sdl.renderer) };
    }
}

/// Where a dialog opens: the chosen folder, or the folder of the chosen image, if it's there,
/// else the program's folder. A folder that doesn't exist, such as the default `game`, makes
/// some dialogs fail to open.
fn dialog_start(chosen: &str) -> CString {
    let path = std::path::Path::new(chosen);
    let folder = if path.is_dir() { Some(path.to_path_buf()) } else if path.is_file() { path.parent().map(|p| p.to_path_buf()) } else { None };
    let start = match folder {
        Some(folder) => absolute(&folder.display().to_string()),
        None => program_folder().map(|p| p.display().to_string()).unwrap_or_default(),
    };
    let start = if start.ends_with(std::path::MAIN_SEPARATOR) { start } else { format!("{start}{}", std::path::MAIN_SEPARATOR) };
    CString::new(start).unwrap_or_default()
}

/// The end of a text, at most `longest` characters, with "..." for the rest.
fn shorten_to(text: &str, longest: usize) -> String {
    let count = text.chars().count();
    if count <= longest {
        return text.to_string();
    }
    let tail: String = text.chars().skip(count - (longest - 3)).collect();
    format!("...{tail}")
}

/// A path in two lines of the small font, broken after a separator. A path too long even for
/// that loses its start, which is the least telling part.
fn path_lines(path: &str) -> [String; 2] {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= SMALL_LONGEST {
        return [path.to_string(), String::new()];
    }
    let chars = if chars.len() > 2 * SMALL_LONGEST {
        let mut short: Vec<char> = "...".chars().collect();
        short.extend(&chars[chars.len() - (2 * SMALL_LONGEST - 3)..]);
        short
    } else {
        chars
    };
    let earliest = chars.len().saturating_sub(SMALL_LONGEST);
    let split = (earliest..=SMALL_LONGEST.min(chars.len())).rev().find(|&at| at > 0 && matches!(chars[at - 1], '/' | '\\')).unwrap_or(SMALL_LONGEST.min(chars.len()));
    [chars[..split].iter().collect(), chars[split..].iter().collect()]
}

/// Where a folder chosen in SDL's dialog arrives, from its callback.
static PICKED: Mutex<Option<String>> = Mutex::new(None);

unsafe extern "C" fn folder_picked(_: *mut c_void, list: *const *const c_char, _: c_int) {
    if list.is_null() || (*list).is_null() {
        return; // Cancelled, or the system has no folder dialog.
    }
    let folder = CStr::from_ptr(*list).to_string_lossy().into_owned();
    *PICKED.lock().unwrap() = Some(folder);
}

/// Where the disc of an installed copy arrives from the file dialog.
static PICKED_DISC: Mutex<Option<String>> = Mutex::new(None);

unsafe extern "C" fn disc_picked(_: *mut c_void, list: *const *const c_char, _: c_int) {
    if list.is_null() || (*list).is_null() {
        return;
    }
    *PICKED_DISC.lock().unwrap() = Some(CStr::from_ptr(*list).to_string_lossy().into_owned());
}

/// Where the music bank arrives from the file dialog.
static PICKED_BANK: Mutex<Option<String>> = Mutex::new(None);

unsafe extern "C" fn bank_picked(_: *mut c_void, list: *const *const c_char, _: c_int) {
    if list.is_null() || (*list).is_null() {
        return;
    }
    *PICKED_BANK.lock().unwrap() = Some(CStr::from_ptr(*list).to_string_lossy().into_owned());
}

/// What the player's pick of a music bank leaves chosen: the file, if it's a bank that can
/// be played, or what to tell them instead.
fn pick_bank(picked: &str) -> Result<String, String> {
    match midi::read_bank(std::path::Path::new(picked)) {
        Ok(_) => Ok(absolute(picked)),
        Err(reason) => Err(format!("{picked}\n\nThis file can't be used: {reason}.\n\nThe music takes a SoundFont 2 (.sf2) bank. The one chosen before stays.")),
    }
}

/// The room beside the music bank row's label for the file's name.
const BANK_NAME_LONGEST: usize = LONGEST_TEXT - BANK_LABEL.len() - 2;
const BANK_LABEL: &str = "Music bank";
const BANK_HINT: &str = "Enter: pick .sf2  Del/X: built in";

/// What the music bank row shows for the saved choice, and whether that file is there.
fn bank_value(chosen: &str) -> (String, bool) {
    if chosen.is_empty() {
        return ("Built in".to_string(), true);
    }
    let path = std::path::Path::new(chosen);
    let name = path.file_name().map_or_else(|| chosen.to_string(), |name| name.to_string_lossy().into_owned());
    // The built-in font has only ASCII.
    let name: String = name.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' }).collect();
    (shorten_to(&name, BANK_NAME_LONGEST), path.is_file())
}

struct Sdl {
    window: Pointer,
    renderer: Pointer,
    set_color: unsafe extern "C" fn(Pointer, u8, u8, u8, u8) -> bool,
    fill_rect: unsafe extern "C" fn(Pointer, *const f32) -> bool,
    outline: unsafe extern "C" fn(Pointer, *const f32) -> bool,
    /// Fills many rectangles at once: how the bitmap fonts' letters are drawn.
    fill_rects: unsafe extern "C" fn(Pointer, *const [f32; 4], c_int) -> bool,
    present: unsafe extern "C" fn(Pointer) -> bool,
    poll: unsafe extern "C" fn(*mut Event) -> bool,
    convert: unsafe extern "C" fn(Pointer, *mut Event) -> bool,
    /// The file dialog: callback, its data, the window, the file kinds and
    /// their count, where to start, and whether several files may be picked.
    /// The folder dialog: callback, its data, the window, where to start, and
    /// whether several folders may be picked.
    pick_folder: unsafe extern "C" fn(unsafe extern "C" fn(*mut c_void, *const *const c_char, c_int), *mut c_void, Pointer, *const c_char, bool),
    pick_file: unsafe extern "C" fn(unsafe extern "C" fn(*mut c_void, *const *const c_char, c_int), *mut c_void, Pointer, *const c_void, c_int, *const c_char, bool),

    open_gamepad: unsafe extern "C" fn(u32) -> Pointer,
    delay: unsafe extern "C" fn(u32),
    destroy_renderer: unsafe extern "C" fn(Pointer),
    destroy_window: unsafe extern "C" fn(Pointer),
    /// For the `launcher:NAME` script step: the drawn screen as a surface,
    /// turned into RGB.
    read_pixels: unsafe extern "C" fn(Pointer, *const c_void) -> Pointer,
    convert_surface: unsafe extern "C" fn(Pointer, u32) -> Pointer,
    destroy_surface: unsafe extern "C" fn(Pointer),
}

impl Sdl {
    fn open(game: &Game) -> Option<Sdl> {
        unsafe {
            let library = sys::open_sdl();
            if library.is_null() {
                return None;
            }
            let init: unsafe extern "C" fn(u32) -> bool = symbol(library, "SDL_Init");
            if !init(INIT_VIDEO) {
                return None;
            }
            init(INIT_GAMEPAD);
            let create_window: unsafe extern "C" fn(*const c_char, c_int, c_int, u64) -> Pointer = symbol(library, "SDL_CreateWindow");
            let title = CString::new(format!("{} - Rust - {} - Launcher", game.title, game.version)).unwrap();
            let primary: unsafe extern "C" fn() -> u32 = symbol(library, "SDL_GetPrimaryDisplay");
            let usable_bounds: unsafe extern "C" fn(u32, *mut [c_int; 4]) -> bool = symbol(library, "SDL_GetDisplayUsableBounds");
            let mut bounds = [0; 4];
            let usable = usable_bounds(primary(), &mut bounds).then_some((bounds[2], bounds[3]));
            let scale = window_scale(usable);
            let window = create_window(title.as_ptr(), WIDTH as c_int * scale, HEIGHT as c_int * scale, WINDOW_RESIZABLE);
            if window.is_null() {
                return None;
            }
            if game.icon.len() == (ICON_SIZE * ICON_SIZE * 4) as usize {
                let create_surface: unsafe extern "C" fn(c_int, c_int, u32, *const u8, c_int) -> Pointer = symbol(library, "SDL_CreateSurfaceFrom");
                let set_icon: unsafe extern "C" fn(Pointer, Pointer) -> bool = symbol(library, "SDL_SetWindowIcon");
                let surface = create_surface(ICON_SIZE, ICON_SIZE, PIXELFORMAT_RGBA32, game.icon.as_ptr(), ICON_SIZE * 4);
                if !surface.is_null() {
                    set_icon(window, surface);
                }
            }
            let create_renderer: unsafe extern "C" fn(Pointer, *const c_char) -> Pointer = symbol(library, "SDL_CreateRenderer");
            let renderer = create_renderer(window, std::ptr::null());
            if renderer.is_null() {
                return None;
            }
            let set_logical: unsafe extern "C" fn(Pointer, c_int, c_int, c_int) -> bool = symbol(library, "SDL_SetRenderLogicalPresentation");
            set_logical(renderer, WIDTH as c_int, HEIGHT as c_int, LOGICAL_LETTERBOX);
            Some(Sdl {
                window,
                renderer,
                set_color: symbol(library, "SDL_SetRenderDrawColor"),
                fill_rect: symbol(library, "SDL_RenderFillRect"),
                outline: symbol(library, "SDL_RenderRect"),
                fill_rects: symbol(library, "SDL_RenderFillRects"),
                present: symbol(library, "SDL_RenderPresent"),
                poll: symbol(library, "SDL_PollEvent"),
                convert: symbol(library, "SDL_ConvertEventToRenderCoordinates"),
                pick_folder: symbol(library, "SDL_ShowOpenFolderDialog"),
                pick_file: symbol(library, "SDL_ShowOpenFileDialog"),

                open_gamepad: symbol(library, "SDL_OpenGamepad"),
                delay: symbol(library, "SDL_Delay"),
                destroy_renderer: symbol(library, "SDL_DestroyRenderer"),
                destroy_window: symbol(library, "SDL_DestroyWindow"),
                read_pixels: symbol(library, "SDL_RenderReadPixels"),
                convert_surface: symbol(library, "SDL_ConvertSurface"),
                destroy_surface: symbol(library, "SDL_DestroySurface"),
            })
        }
    }

    fn color(&self, (red, green, blue): (u8, u8, u8)) {
        unsafe { (self.set_color)(self.renderer, red, green, blue, 255) };
    }

    fn rect(&self, area: [f32; 4], colour: (u8, u8, u8), filled: bool) {
        self.color(colour);
        unsafe {
            if filled {
                (self.fill_rect)(self.renderer, area.as_ptr());
            } else {
                (self.outline)(self.renderer, area.as_ptr());
            }
        }
    }

    /// Draws `text` in `font`, its top left at (`x`, `y`): one filled rectangle for each run of
    /// lit pixels (`recomp_host::font`), which has Latin-1, so accents show.
    fn write_in(&self, font: &font::Font, x: f32, y: f32, text: &str, colour: (u8, u8, u8)) {
        let fill = |rectangles: &[[f32; 4]], colour: (u8, u8, u8)| {
            if !rectangles.is_empty() {
                self.color(colour);
                unsafe { (self.fill_rects)(self.renderer, rectangles.as_ptr(), rectangles.len() as c_int) };
            }
        };
        fill(&font.rectangles(x, y, text), colour);
    }

    /// Writes in the usual font, 8 by 16: the title and the Start and Quit buttons.
    fn write(&self, x: f32, y: f32, text: &str, colour: (u8, u8, u8)) {
        self.write_in(&font::NORMAL, x, y, text, colour);
    }

    /// Writes in the small font, 6 by 12.
    fn write_small(&self, x: f32, y: f32, text: &str, colour: (u8, u8, u8)) {
        self.write_in(&font::SMALL, x, y, text, colour);
    }

    /// A line of the folder's state, in the small font; of one longer than fits, its end.
    fn write_whole(&self, x: f32, y: f32, text: &str, colour: (u8, u8, u8)) {
        self.write_small(x, y, &shorten_to(text, SMALL_LONGEST), colour);
    }

    /// A row's text, which is smaller than the title's and the buttons'.
    fn write_row(&self, x: f32, y: f32, text: &str, colour: (u8, u8, u8)) {
        self.write_in(&font::ROW, x, y, text, colour);
    }

    /// A row's value, against its right edge.
    fn write_right(&self, y: f32, text: &str, colour: (u8, u8, u8)) {
        self.write_row(WIDTH - MARGIN - 4.0 - font::ROW.text_width(text), y, text, colour);
    }

    fn close(self) {
        unsafe {
            (self.destroy_renderer)(self.renderer);
            (self.destroy_window)(self.window);
        }
    }
}


/// How the launcher looks, from the game's `launcherTheme` (port.json): every
/// port gets one in the look of its game, drawn here in code, with no art of
/// the game's. `style=plain` is flat panels; `style=metal` is riveted metal
/// plates with bevelled edges and a striped header, for games with metal
/// menus; `style=iron` is Z's own: a starfield in deep space (the DOS menu)
/// behind heavy slabs of scratched dark iron (the Z logo and the menu's
/// blocks), the title cut into an iron slab with hazard stripes at its ends,
/// and the chosen row's slab lit along its edge in the accent, Z's red.
/// Colours are six hex digits: `background`, `panel`,
/// `selected`, `border` (also the accent: the header stripes and the chosen
/// row's frame), `text`, `value`, `good`, `bad` and `dim`.
#[derive(Clone, Copy)]
pub struct Theme {
    pub metal: bool,
    /// `style=iron`; also sets `metal`, so the plain metal parts are the fallback.
    pub iron: bool,
    pub background: (u8, u8, u8),
    pub panel: (u8, u8, u8),
    pub selected: (u8, u8, u8),
    pub border: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub value: (u8, u8, u8),
    pub good: (u8, u8, u8),
    pub bad: (u8, u8, u8),
    pub dim: (u8, u8, u8),
}

impl Theme {
    const PLAIN: Theme = Theme {
        metal: false,
        iron: false,
        background: (14, 18, 16),
        panel: (26, 34, 30),
        selected: (46, 92, 64),
        border: (90, 150, 110),
        text: (225, 230, 220),
        value: (235, 205, 110),
        good: (110, 225, 120),
        bad: (245, 105, 90),
        dim: (120, 130, 125),
    };

    /// `name=value` pairs split by `;`; what's missing keeps the plain look.
    pub fn parse(text: &str) -> Theme {
        let mut theme = Theme::PLAIN;
        for pair in text.split(';') {
            let Some((name, value)) = pair.split_once('=') else { continue };
            let value = value.trim().trim_start_matches('#');
            let colour = (value.len() == 6)
                .then(|| u32::from_str_radix(value, 16).ok())
                .flatten()
                .map(|rgb| ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
            match (name.trim(), colour) {
                ("style", _) => {
                    theme.iron = value.eq_ignore_ascii_case("iron");
                    theme.metal = theme.iron || value.eq_ignore_ascii_case("metal");
                }
                ("background", Some(c)) => theme.background = c,
                ("panel", Some(c)) => theme.panel = c,
                ("selected", Some(c)) => theme.selected = c,
                ("border", Some(c)) => theme.border = c,
                ("text", Some(c)) => theme.text = c,
                ("value", Some(c)) => theme.value = c,
                ("good", Some(c)) => theme.good = c,
                ("bad", Some(c)) => theme.bad = c,
                ("dim", Some(c)) => theme.dim = c,
                _ => {}
            }
        }
        theme
    }
}

static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();

/// The game's theme, set when the launcher opens.
fn theme() -> Theme {
    *THEME.get().unwrap_or(&Theme::PLAIN)
}

/// A colour made lighter (`by` > 0) or darker, for bevelled edges.
fn shade((red, green, blue): (u8, u8, u8), by: i32) -> (u8, u8, u8) {
    let step = |c: u8| (c as i32 + by).clamp(0, 255) as u8;
    (step(red), step(green), step(blue))
}

impl Sdl {
    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, colour: (u8, u8, u8)) {
        self.rect([x1.min(x2), y1.min(y2), (x2 - x1).abs() + 1.0, (y2 - y1).abs() + 1.0], colour, true);
    }

    /// A rivet: a bright dot with a shadow, at its top left.
    fn rivet(&self, x: f32, y: f32) {
        let base = theme().panel;
        self.rect([x + 1.0, y + 1.0, 2.0, 2.0], shade(base, -40), true);
        self.rect([x, y, 2.0, 2.0], shade(base, 70), true);
    }

    /// The screen behind everything: flat, or metal plates with seams and rivets.
    fn background(&self) {
        let theme = theme();
        self.rect([0.0, 0.0, WIDTH, HEIGHT], theme.background, true);
        if theme.iron {
            self.space();
            return;
        }
        if !theme.metal {
            return;
        }
        // Plates 80 pixels square, their seams a dark line over a light one.
        let mut y = 0.0;
        while y < HEIGHT {
            self.line(0.0, y, WIDTH, y, shade(theme.background, -12));
            self.line(0.0, y + 1.0, WIDTH, y + 1.0, shade(theme.background, 14));
            y += 80.0;
        }
        let mut x = 0.0;
        while x < WIDTH {
            self.line(x, 0.0, x, HEIGHT, shade(theme.background, -12));
            self.line(x + 1.0, 0.0, x + 1.0, HEIGHT, shade(theme.background, 14));
            x += 80.0;
        }
    }

    /// Deep space as behind Z's DOS menu: a few soft nebula patches in the
    /// accent's dull purple-red, then stars of three brightnesses, all from a
    /// fixed sequence so every frame looks the same.
    fn space(&self) {
        let theme = theme();
        let mut seed: u32 = 0x5a5a_1996;
        let mut next = |range: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % range.max(1)
        };
        let nebula = (
            ((theme.background.0 as u32 * 7 + theme.border.0 as u32) / 8) as u8,
            theme.background.1,
            ((theme.background.2 as u32 * 7 + theme.border.0 as u32 / 2) / 8) as u8,
        );
        // Small, dim specks clustered round two centres, so they read as haze.
        for (cx, cy, spread) in [(70.0f32, 330.0f32, 70u32), (450.0, 80.0, 50)] {
            for _ in 0..500 {
                let dx = next(spread) as f32 - next(spread) as f32;
                let dy = (next(spread) as f32 - next(spread) as f32) * 0.6;
                self.rect([cx + dx, cy + dy, 2.0, 1.0], shade(nebula, next(5) as i32 - 2), true);
            }
        }
        for _ in 0..220 {
            let (x, y) = (next(WIDTH as u32) as f32, next(HEIGHT as u32) as f32);
            let star = match next(10) {
                0 => (235, 235, 245),
                1..=3 => (150, 150, 165),
                _ => (80, 80, 92),
            };
            self.rect([x, y, 1.0, 1.0], star, true);
        }
    }

    /// A slab of dark iron, as the Z logo: bevelled, lit at the top and left,
    /// with fine scratches across it from a sequence seeded by its place.
    fn slab(&self, [x, y, w, h]: [f32; 4], colour: (u8, u8, u8)) {
        self.rect([x, y, w, h], colour, true);
        let mut seed: u32 = (x as u32).wrapping_mul(7919) ^ (y as u32).wrapping_mul(104_729) ^ 0x2e;
        let mut next = |range: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % range.max(1)
        };
        let count = ((w * h) / 90.0) as u32;
        for _ in 0..count {
            let (mut sx, mut sy) = (x + 2.0 + next((w - 4.0).max(1.0) as u32) as f32, y + 2.0 + next((h - 4.0).max(1.0) as u32) as f32);
            let light = next(3) == 0;
            for _ in 0..(2 + next(6)) {
                if sx >= x + w - 2.0 || sy >= y + h - 2.0 {
                    break;
                }
                self.rect([sx, sy, 1.0, 1.0], shade(colour, if light { 16 } else { -12 }), true);
                sx += 1.0;
                sy += if next(3) == 0 { 1.0 } else { 0.0 };
            }
        }
        self.line(x, y, x + w - 1.0, y, shade(colour, 50));
        self.line(x, y + 1.0, x + w - 1.0, y + 1.0, shade(colour, 22));
        self.line(x, y, x, y + h - 1.0, shade(colour, 35));
        self.line(x, y + h - 1.0, x + w - 1.0, y + h - 1.0, shade(colour, -40));
        self.line(x + w - 1.0, y, x + w - 1.0, y + h - 1.0, shade(colour, -40));
        self.rect([x - 1.0, y - 1.0, w + 2.0, h + 2.0], (6, 6, 8), false);
    }

    /// The title's band at the top: plain text, or a metal bar with hazard
    /// stripes at both ends (Z: lamps), with no line along its bottom.
    /// The line reads `TITLE - RUST - version` in every port.
    fn header(&self, title: &str, version: &str) {
        let theme = theme();
        let rest = header_rest(version, TAKING_PICTURE.load(std::sync::atomic::Ordering::Relaxed));
        let header_font = header_font(title, &rest);
        let width = header_font.text_width(title) + header_font.text_width(&rest);
        let left = (WIDTH - width) / 2.0;
        if theme.metal {
            let bar = [0.0, 4.0, WIDTH, 22.0];
            if theme.iron {
                self.slab(IRON_BAR, theme.panel);
            } else {
                self.plate(bar, theme.panel);
            }
            // No accent line along the bar's bottom (user, 2026-12-11): the bar's own edge is
            // enough above the tabs.
            if theme.iron {
                // A lit orange lamp in a dark iron socket at each end, as the
                // lights on Z's machines, with a soft glow round it.
                for x in IRON_LAMPS {
                    let y = 15.0;
                    let lamp = theme.value;
                    self.disc(x, y, IRON_LAMP_RADIUS, shade(theme.panel, -14));
                    self.disc(x, y, 6.0, (12, 12, 14));
                    self.disc(x, y, 4.0, shade(lamp, -90));
                    self.disc(x, y, 3.0, lamp);
                    self.rect([x - 1.0, y - 2.0, 2.0, 1.0], shade(lamp, 110), true);
                    self.line(x - 6.0, y + 7.0, x + 6.0, y + 7.0, shade(theme.panel, 30));
                }
                return self.title_text(header_font, left, title, &rest);
            }
            // Diagonal stripes in the accent colour, up to 30 pixels at each
            // end, shorter when a long title needs the room.
            let reach = (left - 6.0).clamp(0.0, 30.0);
            // The right end is the left one mirrored, so they lean towards the title.
            let mut x = 2.0f32;
            while x < 2.0 + reach {
                for step in 0..18 {
                    let (px, py) = (x + step as f32 * 0.5, 23.0 - step as f32);
                    if px < 2.0 + reach {
                        self.rect([px, py, 3.0, 1.0], theme.border, true);
                        self.rect([WIDTH - px - 3.0, py, 3.0, 1.0], theme.border, true);
                    }
                }
                x += 8.0;
            }
        }
        self.title_text(header_font, left, title, &rest);
    }

    /// `TITLE - RUST - version`, the title in the value colour, centred on the band's line.
    fn title_text(&self, header_font: &font::Font, left: f32, title: &str, rest: &str) {
        let theme = theme();
        // Centred on the line the plaques share, whichever size.
        let middle = if theme.metal { 15.0 } else { HEADER_MIDDLE };
        let top = middle - header_font.height / 2.0;
        self.write_in(header_font, left, top, title, theme.value);
        self.write_in(header_font, left + header_font.text_width(title), top, &rest, theme.dim);
    }

    /// A filled disc, drawn as one line per pixel row.
    fn disc(&self, cx: f32, cy: f32, radius: f32, colour: (u8, u8, u8)) {
        let mut dy = -radius;
        while dy <= radius {
            let half = (radius * radius - dy * dy).max(0.0).sqrt().round();
            self.rect([cx - half, cy + dy, 2.0 * half + 1.0, 1.0], colour, true);
            dy += 1.0;
        }
    }

    /// A raised metal plate: lit at the top and left, shadowed at the other
    /// sides, with a rivet in each corner when it's tall enough.
    fn plate(&self, [x, y, w, h]: [f32; 4], colour: (u8, u8, u8)) {
        self.rect([x, y, w, h], colour, true);
        self.line(x, y, x + w - 1.0, y, shade(colour, 45));
        self.line(x, y, x, y + h - 1.0, shade(colour, 30));
        self.line(x, y + h - 1.0, x + w - 1.0, y + h - 1.0, shade(colour, -35));
        self.line(x + w - 1.0, y, x + w - 1.0, y + h - 1.0, shade(colour, -35));
        // Rows are too low for rivets beside their text.
        if h >= 20.0 {
            for (rx, ry) in [(x + 3.0, y + 3.0), (x + w - 5.0, y + 3.0), (x + 3.0, y + h - 5.0), (x + w - 5.0, y + h - 5.0)] {
                self.rivet(rx, ry);
            }
        }
    }

    /// A row's panel, the chosen one in the chosen colour and framed.
    fn panel(&self, area: [f32; 4], chosen: bool) {
        self.panel_with(area, chosen, true);
    }

    /// `panel`, with or without the marker left of an iron row's chosen slab: the tabs and the
    /// folder's information aren't rows.
    fn panel_with(&self, area: [f32; 4], chosen: bool, marked: bool) {
        let theme = theme();
        let colour = if chosen { theme.selected } else { theme.panel };
        if theme.iron {
            // An iron slab; the chosen one lit red along its edge, with a
            // red marker at its left, as Z's red team colours a selection.
            self.slab(area, colour);
            if chosen {
                let [x, y, w, h] = area;
                self.rect([x - 1.0, y - 1.0, w + 2.0, h + 2.0], theme.border, false);
                self.rect([x - 2.0, y - 2.0, w + 4.0, h + 4.0], shade(theme.border, -110), false);
                if marked {
                    for step in 0..4 {
                        let s = step as f32;
                        self.rect([x - 8.0 + s, y + h / 2.0 - 3.0 + s * 0.75, 1.0, 6.0 - s * 1.5], theme.border, true);
                    }
                }
            }
            return;
        }
        if theme.metal {
            self.plate(area, colour);
            if chosen {
                self.rect([area[0] - 1.0, area[1] - 1.0, area[2] + 2.0, area[3] + 2.0], theme.border, false);
            }
        } else {
            self.rect(area, colour, true);
            if chosen {
                self.rect(area, theme.border, false);
            }
        }
    }
}

/// Which version of Z a folder or disc image holds, told from its file names alone, so a
/// version the port can't start yet is still named.
fn recognised_version(place: &str) -> Option<String> {
    let path = std::path::Path::new(place);
    let has: Box<dyn Fn(&str) -> bool> = if disc::is_image(path) {
        let names: Vec<String> = disc::open_disc(path).ok()?.files().into_iter().map(|entry| entry.path.to_lowercase()).collect();
        Box::new(move |name: &str| {
            let name = name.to_lowercase();
            names.iter().any(|path| *path == name || path.starts_with(&format!("{name}/")))
        })
    } else {
        let folder = place.to_string();
        Box::new(move |name: &str| loader::find_file(&folder, name).is_some())
    };
    let named = |language: &loader::Language| format!(" ({})", language.name);
    if has("Z/WINZ.EXE") {
        // English goes unsaid, as the one release the Windows version came in first.
        let language = loader::windows_language(|file| has(file)).filter(|language| language.letter != 'E').map(named).unwrap_or_default();
        return Some(format!("Windows 95 version{language}"));
    }
    if !has("ZED.EXE") && !has("Z.PAC") {
        return None;
    }
    let language = loader::dos_language(|file| has(file)).map(named).unwrap_or_default();
    let gold = if has("HANDBUCH") { ", Gold Games" } else { "" };
    Some(format!("DOS version{language}{gold}"))
}

/// The game's state: the folder's, and for an installed copy also its disc's.
fn game_status(game: &Game, settings: &Settings) -> (String, bool) {
    let status = folder_status(game, &settings.folder);
    if !status.1 || !installed(game, &settings.folder) {
        return status;
    }
    match found_disc(game, &settings.disc) {
        Ok(_) => (format!("{}, installed", status.0), true),
        Err(_) if settings.disc.is_empty() => ("Installed copy: choose its CD".to_string(), false),
        Err(problem) => {
            note(&format!("the installed copy's CD can't be used: {problem}"));
            (DISC_PROBLEM.to_string(), false)
        }
    }
}

/// The folder's state, in a line short enough for the screen.
fn folder_status(game: &Game, folder: &str) -> (String, bool) {
    let recognised = recognised_version(folder);
    let named = |problem: String| match &recognised {
        Some(version) => format!("{version}: {problem}"),
        None => problem,
    };
    if disc::is_image(std::path::Path::new(folder)) {
        return match loader::check_image(game, std::path::Path::new(folder)) {
            Ok(()) => match loader::version_in(game, folder).map(str::to_string).or(recognised.clone()) {
                Some(name) => (format!("Found: {name}, disc image"), true),
                None => ("Disc image found, unpacked at start".to_string(), true),
            },
            Err(problem) => {
                note(&format!("the disc image can't be used: {problem}"));
                (message::IMAGE_PROBLEM.to_string(), false)
            }
        };
    }
    match loader::check_files(game, folder) {
        Ok(()) => {
            let disc = if disc::is_writable(std::path::Path::new(folder)) { "" } else { ", on disc" };
            match loader::version_in(game, folder).map(str::to_string).or(recognised.clone()) {
                Some(name) => (format!("Found: {name}{disc}"), true),
                None if disc.is_empty() => ("Game files found".to_string(), true),
                None => ("Game found on disc, copied at start".to_string(), true),
            }
        }
        Err(text) => {
            let problem = text.lines().find(|line| line.starts_with("Missing") || line.starts_with("From a different")).unwrap_or("Game files not found");
            // A long list doesn't fit, and names a wrong folder better than any file does.
            let files = problem.split_once(": ").map_or(0, |(_, list)| list.split(", ").count());
            let short = match problem {
                _ if files <= 2 && problem.len() <= LONGEST_TEXT => problem,
                _ if problem.starts_with("Missing") => "Game files are missing",
                _ => "Game files are from a different version",
            };
            (named(short.to_string()), false)
        }
    }
}

/// What the message page (`message.rs`) takes from this launcher's look: the colours of a
/// problem's title, of its text and of the hint under it,
fn message_colours() -> ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8)) {
    (theme().bad, theme().text, theme().dim)
}

/// the screen behind it,
fn message_backdrop(sdl: &Sdl, game: &Game) {
    sdl.background();
    sdl.header(&game.title.to_uppercase(), game.version);
}

/// and its panel and buttons.
fn message_panel(sdl: &Sdl, area: [f32; 4], chosen: bool) {
    sdl.panel(area, chosen);
}

/// Remembers a file or folder dropped onto the window.
fn take_drop(event: &Event) {
    let pointer = usize::from_le_bytes(event.0[40..48].try_into().unwrap()) as *const c_char;
    if !pointer.is_null() {
        let dropped = unsafe { CStr::from_ptr(pointer) }.to_string_lossy().into_owned();
        *PICKED.lock().unwrap() = Some(dropped);
    }
}

/// The folder row's line when an installed copy's chosen CD can't be used.
const DISC_PROBLEM: &str = "The copy's CD can't be used";

/// Everything there is to say about game files that can't be used, which the folder row's
/// one line only sums up. Read when it's shown, since it reads a disc image again.
fn problem_text(game: &Game, settings: &Settings) -> Option<String> {
    let folder = &settings.folder;
    if folder_status(game, folder).1 {
        // An installed copy: its CD is what's missing or wrong.
        if !installed(game, folder) {
            return None;
        }
        return match found_disc(game, &settings.disc) {
            Ok(_) => None,
            Err(_) if settings.disc.is_empty() => Some("This is an installed copy, which needs its CD too. Choose the CD, or an image of it, with the disc's row.".to_string()),
            Err(problem) => Some(format!("The CD can't be used:\n{}\n\n{problem}", settings.disc)),
        };
    }
    let files = loader::check_files(game, folder).err()?;
    let path = std::path::Path::new(folder);
    let problem = match disc::is_image(path) {
        true => format!("{folder}\n\n{}", loader::check_image(game, path).err()?),
        false => files,
    };
    Some(match recognised_version(folder) {
        Some(version) => format!("{version}\n\n{problem}"),
        None => problem,
    })
}

/// Counts names in the game folder that another name in the same folder matches when case is
/// ignored. Windows can't hold both, so copying a patch over the game there replaces the old file,
/// but on Linux both stay, such as a translation's speech beside the original's, and the game
/// gets either one.
fn case_duplicates(folder: &str) -> usize {
    let mut count = 0;
    let mut folders = vec![std::path::PathBuf::from(folder)];
    while let Some(path) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else { continue };
        let mut names = Vec::new();
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            }
            names.push(entry.file_name().to_string_lossy().to_lowercase());
        }
        names.sort();
        let all = names.len();
        names.dedup();
        if names.len() < all {
            eprintln!("launcher: {} has names that differ only in case", path.display());
        }
        count += all - names.len();
    }
    count
}

/// A warning about the folder or disc image, in two short lines: a release nobody tried, or
/// else files of a patch beside the ones it was meant to replace.
fn folder_warning(game: &Game, folder: &str) -> Option<[String; 2]> {
    if loader::untested_in(game, folder) {
        return Some(["Untested release: it may not work".to_string(), "Please report how it goes on GitHub".to_string()]);
    }
    match case_duplicates(folder) {
        0 => None,
        1 => Some(["Warning: 1 file is there twice".to_string(), "Patch not copied over the old one?".to_string()]),
        count => Some([format!("Warning: {count} files are there twice"), "Patch not copied over the old ones?".to_string()]),
    }
}

/// The disc row's value: the last part of the disc's path, which fits beside the label.
fn disc_name(place: &str) -> String {
    let name = std::path::Path::new(place).file_name().map_or(place.to_string(), |name| name.to_string_lossy().into_owned());
    let count = name.chars().count();
    if count <= DISC_NAME_LONGEST {
        return name;
    }
    let start: String = name.chars().take(DISC_NAME_LONGEST - 3).collect();
    format!("{start}...")
}

/// Characters of a disc's name on the disc row, right of its label.
const DISC_NAME_LONGEST: usize = 28;

fn absolute(folder: &str) -> String {
    let full = std::fs::canonicalize(folder).map_or(folder.to_string(), |path| path.display().to_string());
    // Windows gives the long-path form, which nobody types.
    full.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(full)
}

/// Where settings and files go is the host crate's (`recomp_host::settings`); these two only
/// log what it says. Called once at the start, before anything is written.
pub(crate) fn choose_folders(game: &Game, arguments: &[String]) {
    if let Err(problem) = recomp_host::settings::choose_folders(game.title, arguments) {
        note(&problem);
    }
}

/// Switches between the XDG folders and the program's (see `recomp_host::settings::set_xdg`).
fn set_xdg(game: &Game, on: bool) {
    if let Err(problem) = recomp_host::settings::set_xdg(game.title, on) {
        note(&problem);
    }
}

/// The saved settings beside the program (or in the XDG settings folder): the program's own
/// file, else the `settings.ini` of earlier builds when it's the launcher's and this game's.
fn read_beside_program(game: &Game) -> Option<String> {
    let path = settings_beside_program()?;
    std::fs::read_to_string(&path).ok().or_else(|| {
        let old = std::fs::read_to_string(path.with_file_name(OLD_SETTINGS_FILE)).ok()?;
        // Every port's launcher wrote that name with that first line. The XDG folder is
        // this game's own; beside the program, the game folder it names tells whose it is.
        let ours = |folder: &str| xdg_on() || folder_status(game, folder).1;
        (old.starts_with(SETTINGS_HEADER) && names_folder(&old, ours)).then_some(old)
    })
}

/// Whether saved settings name a game folder that `ours` takes.
fn names_folder(settings: &str, ours: impl Fn(&str) -> bool) -> bool {
    let folder = settings.lines().filter_map(|line| line.split_once('=')).find(|(key, _)| key.trim() == "folder");
    folder.is_some_and(|(_, value)| !value.trim().is_empty() && ours(value.trim()))
}

/// SDL's settings folder for the game, used when the program's folder can't be written, and
/// where earlier builds kept their settings.
fn settings_path(game: &Game) -> Option<std::path::PathBuf> {
    settings_path_for(game.title)
}

fn settings_path_for(title: &str) -> Option<std::path::PathBuf> {
    unsafe {
        let library = sys::open_sdl();
        if library.is_null() {
            return None;
        }
        let pref_path: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char = symbol(library, "SDL_GetPrefPath");
        let (owner, title) = (CString::new(SETTINGS_OWNER).unwrap(), CString::new(title).unwrap_or_default());
        let folder = pref_path(owner.as_ptr(), title.as_ptr());
        if folder.is_null() {
            return None;
        }
        Some(std::path::PathBuf::from(CStr::from_ptr(folder).to_string_lossy().into_owned()).join(USER_SETTINGS_FILE))
    }
}

/// Keeps a choice made in the game for the next start: in the settings file
/// the launcher reads, beside the program or in SDL's settings folder,
/// wherever the last start's settings are.
pub(crate) fn save_setting(title: &str, key: &str, value: &str) {
    let beside = settings_beside_program().filter(|path| path.exists());
    let Some(path) = beside.or_else(|| settings_path_for(title)) else { return };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| SETTINGS_HEADER.to_string());
    let _ = std::fs::write(&path, with_setting(&text, key, value));
}

/// Fills in what the last run chose, where the command line didn't say.
fn load(game: &Game, settings: &mut Settings, arguments_gave_folder: bool) {
    let beside = read_beside_program(game);
    let Some(text) = beside.or_else(|| settings_path(game).and_then(|path| std::fs::read_to_string(path).ok())) else { return };
    let arguments: Vec<String> = std::env::args().collect();
    apply_saved(game, settings, &text, &arguments, arguments_gave_folder);
}

/// Takes up the saved settings in `text`, except where `arguments` say otherwise.
fn apply_saved(game: &Game, settings: &mut Settings, text: &str, arguments: &[String], arguments_gave_folder: bool) {
    let given = |prefix: &str| arguments.iter().any(|argument| argument.starts_with(prefix));
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key.trim() {
            "folder" if !arguments_gave_folder && !value.trim().is_empty() => settings.folder = value.trim().to_string(),
            "disc" if settings.disc.is_empty() => settings.disc = value.trim().to_string(),
            "soundfont" if !given("--soundfont=") => settings.soundfont = value.trim().to_string(),
            "scale" => settings.scale = value.trim().parse().unwrap_or(settings.scale).clamp(FIRST_SCALE, LAST_SCALE),
            "resolution" if !given("--resolution=") => settings.resolution = loader::size_from(value).unwrap_or((0, 0)),
            "fullscreen" => settings.fullscreen = value.trim() == "1",
            "vsync" if !given("--vsync=") => settings.vsync = value.trim() != "0",
            "skip_launcher" => settings.skip_launcher = value.trim() == "1",
            name if hotkeys::read_setting(name, value) => {}
            "drawing" if !given("--drawing=") => settings.processor = value.trim() == "processor",
            "renderer" if !given("--renderer=") => settings.renderer = loader::find_choice(game.renderers, value.trim()).unwrap_or(settings.renderer),
            "language" if !given("--language=") => settings.language = loader::find_choice(game.languages, value.trim()).unwrap_or(settings.language),
            name => {
                if let Some(index) = game.switches.iter().position(|(switch, _, _)| *switch == name) {
                    settings.switches[index] = value.trim() == "1";
                }
                let file = name.strip_prefix("mod.").unwrap_or_default();
                let named_on_command_line = arguments.iter().any(|argument| {
                    argument.strip_prefix("--mod-off=").or_else(|| argument.strip_prefix("--mod-on=")).is_some_and(|named| named.eq_ignore_ascii_case(file))
                });
                if let Some(index) = game.mods.iter().position(|(mod_file, ..)| *mod_file == file) {
                    if !named_on_command_line {
                        settings.mods[index] = value.trim() == "1";
                    }
                }
            }
        }
    }
}

/// The settings file's text.
fn settings_text(game: &Game, settings: &Settings) -> String {
    let mut text = format!("{SETTINGS_HEADER}folder={}\nscale={}\nfullscreen={}\nvsync={}\n", absolute(&settings.folder), settings.scale, settings.fullscreen as u8, settings.vsync as u8);
    if settings.resolution != (0, 0) {
        text.push_str(&format!("resolution={}x{}\n", settings.resolution.0, settings.resolution.1));
    }
    if !settings.disc.is_empty() {
        text.push_str(&format!("disc={}\n", absolute(&settings.disc)));
    }
    if !settings.soundfont.is_empty() {
        text.push_str(&format!("soundfont={}\n", absolute(&settings.soundfont)));
    }
    text.push_str(&format!("drawing={}\n", if settings.processor { "processor" } else { "card" }));
    if let Some((_, label)) = game.renderers.get(settings.renderer) {
        text.push_str(&format!("renderer={label}\n"));
    }
    if let Some((_, label)) = game.languages.get(settings.language) {
        text.push_str(&format!("language={label}\n"));
    }
    for ((name, _, _), on) in game.switches.iter().zip(&settings.switches) {
        text.push_str(&format!("{name}={}\n", *on as u8));
    }
    for ((file, ..), on) in game.mods.iter().zip(&settings.mods) {
        text.push_str(&format!("mod.{file}={}\n", *on as u8));
    }
    text.push_str(&format!("skip_launcher={}\n", settings.skip_launcher as u8));
    text.push_str(&hotkeys::setting_lines());
    text
}

fn save(game: &Game, settings: &Settings) {
    let text = settings_text(game, settings);
    // The "Files kept" row moves the settings, and later logs and unpacked discs; this run's
    // log stays where it was opened.
    if settings.xdg != xdg_on() {
        note(&format!("files kept {}", if settings.xdg { "in the XDG folders" } else { "beside the program" }));
        set_xdg(game, settings.xdg);
    }
    // A folder such as Program Files can refuse the write.
    let written = settings_beside_program().is_some_and(|path| std::fs::write(path, &text).is_ok());
    if !written {
        if let Some(path) = settings_path(game) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// Where the tab bar sits: under the header's plaque.
const BAR_TOP: f32 = 29.0;
/// The folder's information, at the top of the main tab: a caption, the path on two lines, and
/// what was found. It's information, not a row.
const INFO_TOP: f32 = BAR_TOP + tabs::BAR_HEIGHT + 4.0;
const INFO_HEIGHT: f32 = 54.0;
const ROW_HEIGHT: f32 = 18.0;
const ROW_GAP: f32 = 2.0;
/// Where a tab's rows start under the bar, and on the main tab under the folder's information.
const ROWS_TOP: f32 = BAR_TOP + tabs::BAR_HEIGHT + 4.0;
const MAIN_ROWS_TOP: f32 = INFO_TOP + INFO_HEIGHT + 4.0;
/// Start and Quit sit in a footer of their own on every tab.
const FOOTER_TOP: f32 = 190.0;
const FOOTER_HEIGHT: f32 = 16.0;
const START_WIDTH: f32 = 188.0;
const FOOTER_GAP: f32 = 8.0;
/// Where the rows must end, above the footer.
const ROWS_BOTTOM: f32 = FOOTER_TOP - 4.0;

/// Whether the folder is an installed DOS copy that needs its disc chosen too, remembered for
/// the last folder asked about, since the rows are drawn every frame and the check reads the
/// whole program.
fn installed(game: &Game, folder: &str) -> bool {
    static LAST: Mutex<Option<(String, bool)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    match &*last {
        Some((known, answer)) if known == folder => *answer,
        _ => {
            let answer = loader::installed_without_disc(game, folder);
            *last = Some((folder.to_string(), answer));
            answer
        }
    }
}

/// The disc found for an installed copy, as `loader::disc_for` finds it, remembered as
/// `installed` is: it may look through every unpacked disc beside the program.
fn found_disc(game: &Game, chosen: &str) -> Result<String, String> {
    static LAST: Mutex<Option<(String, bool, Result<String, String>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((known, home, answer)) = &*last {
        if known == chosen && *home == xdg_on() {
            return answer.clone();
        }
    }
    let answer = loader::disc_for(game, chosen);
    *last = Some((chosen.to_string(), xdg_on(), answer.clone()));
    answer
}

/// The mods (files in `mods/`) of the Sound tab, in the order they are shown: the
/// original's sound options under the names of its dialog, then the speakers.
const SOUND_PAGE: [&str; 4] = ["sound", "eax", "a3d", "speakers"];

/// The tabs this game has, in the bar's order. A tab with no rows isn't shown: the main one
/// always has some, and so do Graphics and Hotkeys; Sound and Advanced only for a game whose
/// mods or files put rows there.
fn tabs(game: &Game, settings: &Settings) -> Vec<Tab> {
    let mut shown = vec![Tab::Main];
    shown.extend([Tab::Graphics, Tab::Sound, Tab::Hotkeys, Tab::Advanced].into_iter().filter(|tab| rows(game, settings, *tab).len() > FOOTER_ROWS));
    shown
}

/// The sizes the Resolution row offers, all 4:3; (0, 0) is the original's 640x480. The mod
/// `hires` takes more, by `--resolution=`.
const RESOLUTIONS: [(u32, u32); 4] = [(0, 0), (800, 600), (960, 720), (1280, 960)];
const RESOLUTION_HINT: &str = "Larger shows more of the map";
/// The DOS version's sizes, both its own: (0, 0) is the 640x400 it starts with. The mod
/// `lines_dos` sets the other.
const RESOLUTIONS_DOS: [(u32, u32); 2] = [(0, 0), (640, 480)];
const RESOLUTION_HINT_DOS: &str = "480 lines show more of the map";

/// The size a version uses for the one chosen. One setting serves both versions: a larger size
/// chosen for the Windows version is the DOS version's 640x480, and 640x480 is the Windows
/// version's original.
fn used_resolution(size: (u32, u32), dos: bool) -> (u32, u32) {
    match (size, dos) {
        ((0, 0), true) => (640, 400),
        (_, true) => (640, 480),
        ((0, 0), false) => (640, 480),
        (size, false) => size,
    }
}

/// The resolution after `step` more, round and round.
fn next_resolution(size: (u32, u32), step: i32, dos: bool) -> (u32, u32) {
    let offered: &[(u32, u32)] = if dos { &RESOLUTIONS_DOS } else { &RESOLUTIONS };
    let used = used_resolution(size, dos);
    let at = offered.iter().position(|size| used_resolution(*size, dos) == used).unwrap_or(0) as i32;
    offered[(at + if step == 0 { 1 } else { step }).rem_euclid(offered.len() as i32) as usize]
}

/// Whether the chosen game is the DOS version, which has sizes of its own. Remembered for the
/// last folder asked about, as `installed` is: a disc image has to be opened for it.
fn dos_version(folder: &str) -> bool {
    static LAST: Mutex<Option<(String, bool)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    match &*last {
        Some((known, answer)) if known == folder => *answer,
        _ => {
            let answer = recognised_version(folder).is_some_and(|version| version.starts_with("DOS"));
            *last = Some((folder.to_string(), answer));
            answer
        }
    }
}

/// Start and Quit, the last rows of every tab.
const FOOTER_ROWS: usize = 2;

/// The rows of a tab, ending with Start and Quit. The Advanced tab holds what the defaults get
/// right for nearly everyone: the mods marked `launcher-advanced`, and where files are kept.
/// The 3D resolution, the renderer and VSync are on Graphics, the original's sound options on
/// Sound.
fn rows(game: &Game, settings: &Settings, tab: Tab) -> Vec<Row> {
    let mods = |on: Tab| {
        let mut shown: Vec<usize> = (0..game.mods.len()).filter(|index| mod_label(game, *index).1 == on).collect();
        // The Sound tab's mods in the order of `SOUND_PAGE`.
        shown.sort_by_key(|index| SOUND_PAGE.iter().position(|file| *file == game.mods[*index].0));
        shown.into_iter().map(Row::Mod)
    };
    let switches = |on: Tab| (0..game.switches.len()).filter(move |index| switch_label(game, *index).1 == on).map(Row::Switch);
    // Only rows that change something: the 3D resolution is Glide's, so only a game that draws
    // with it gets the row.
    let glide = game.renderers.iter().any(|(_, label)| label.eq_ignore_ascii_case("Glide"));
    let mut rows = Vec::new();
    match tab {
        Tab::Main => {
            rows.extend([Row::Folder, Row::File]);
            // Only an installed DOS copy needs its disc chosen too.
            if installed(game, &settings.folder) {
                rows.push(Row::Disc);
            }
            if game.languages.len() > 1 {
                rows.push(Row::Language);
            }
            rows.extend(switches(tab));
            rows.extend(mods(tab));
        }
        Tab::Graphics => {
            if glide {
                rows.push(Row::Scale);
                // Only Glide is drawn by the runtime, so only it can go to the graphics card.
                rows.push(Row::Drawing);
            }
            rows.push(Row::Resolution);
            rows.push(Row::Display);
            if game.renderers.len() > 1 {
                rows.push(Row::Renderer);
            }
            rows.push(Row::Vsync);
            rows.extend(switches(tab));
            rows.extend(mods(tab));
        }
        Tab::Sound => {
            rows.extend(switches(tab));
            rows.extend(mods(tab));
            rows.push(Row::Bank);
        }
        Tab::Hotkeys => {
            rows.extend((0..hotkeys::HOTKEYS.len()).map(Row::Hotkey));
            rows.push(Row::HotkeysReset);
        }
        Tab::Advanced => {
            rows.extend(switches(tab));
            rows.extend(mods(tab));
            rows.push(Row::SkipLauncher);
            if XDG_OFFERED {
                rows.push(Row::Files);
            }
        }
    }
    rows.extend([Row::Start, Row::Quit]);
    rows
}

/// A switch's label and its tab: a label that starts `advanced:`, `graphics:` or `sound:` in
/// `recompSwitches` sits on that tab.
fn switch_label(game: &Game, index: usize) -> (&'static str, Tab) {
    Tab::split_label(game.switches[index].2)
}

/// A mod's label and its tab: the original's sound options (`SOUND_PAGE`) are on Sound, a
/// `//! launcher-advanced:` mod on Advanced, and a label may start `graphics:` or `sound:` as a
/// switch's does.
fn mod_label(game: &Game, index: usize) -> (&'static str, Tab) {
    let row = &game.mods[index];
    let (label, tab) = Tab::split_label(row.1);
    let tab = match tab {
        Tab::Main if SOUND_PAGE.contains(&row.0) => Tab::Sound,
        Tab::Main if row.3 => Tab::Advanced,
        other => other,
    };
    (label, tab)
}

/// A row's rectangle. A tab's rows get shorter when there are too many to fit at the usual
/// height, down to a little more than the font; Start and Quit have the footer.
fn row_area(rows: &[Row], index: usize, tab: Tab) -> [f32; 4] {
    match rows[index] {
        Row::Start => return [MARGIN, FOOTER_TOP, START_WIDTH, FOOTER_HEIGHT],
        Row::Quit => {
            let left = MARGIN + START_WIDTH + FOOTER_GAP;
            return [left, FOOTER_TOP, WIDTH - MARGIN - left, FOOTER_HEIGHT];
        }
        _ => {}
    }
    let top = if tab == Tab::Main { MAIN_ROWS_TOP } else { ROWS_TOP };
    let count = rows.len().saturating_sub(FOOTER_ROWS).max(1);
    let pitch = ((ROWS_BOTTOM - top) / count as f32).min(ROW_HEIGHT + ROW_GAP);
    let gap = (pitch * ROW_GAP / (ROW_HEIGHT + ROW_GAP)).max(1.0);
    [MARGIN, top + index as f32 * pitch, WIDTH - 2.0 * MARGIN, pitch - gap]
}

/// A row's label.
fn label_of(game: &Game, row: Row) -> &'static str {
    match row {
        Row::Folder => "Choose folder...",
        Row::File => "Choose a disc image or game file",
        Row::Scale => "3D resolution",
        Row::Resolution => "Resolution",
        Row::Drawing => "3D drawn by",
        Row::Disc => "CD",
        Row::Bank => BANK_LABEL,
        Row::Display => "Display",
        Row::Renderer => "Renderer",
        Row::Vsync => "VSync",
        Row::Language => "Text language",
        Row::Switch(switch) => switch_label(game, switch).0,
        Row::Mod(index) => mod_label(game, index).0,
        Row::Files => "Files kept",
        Row::SkipLauncher => "Skip launcher next time",
        Row::Hotkey(index) => hotkeys::HOTKEYS[index].label,
        Row::HotkeysReset => "Reset to defaults",
        Row::Start => "Start game",
        Row::Quit => "Quit",
    }
}

/// The tab bar: the tabs, the open one in the chosen colour, and the marks that say LB and RB
/// change tabs.
fn draw_tab_bar(sdl: &Sdl, tabs: &[Tab], open: Tab) {
    for (area, tab) in tabs::areas(tabs, BAR_TOP).into_iter().zip(tabs) {
        let [x, y, width, _] = area;
        let is_open = *tab == open;
        sdl.panel_with(area, is_open, false);
        let label = tab.label();
        sdl.write_small(x + (width - font::SMALL.text_width(label)) / 2.0, y + 1.0, label, if is_open { theme().value } else { theme().dim });
    }
    for (area, label) in tabs::badges(BAR_TOP).into_iter().zip(["LB", "RB"]) {
        sdl.rect(area, theme().dim, false);
        sdl.write_small(area[0] + (area[2] - font::SMALL.text_width(label)) / 2.0, area[1] + 1.0, label, theme().dim);
    }
}

/// The game's folder and what was found in it, at the top of the main tab: information, not a
/// row.
fn draw_info(sdl: &Sdl, settings: &Settings, status: &(String, bool)) {
    let theme = theme();
    sdl.panel_with([MARGIN, INFO_TOP, WIDTH - 2.0 * MARGIN, INFO_HEIGHT], false, false);
    let left = MARGIN + 4.0;
    sdl.write_small(left, INFO_TOP + 3.0, "Game files", theme.text);
    let [first, second] = path_lines(&absolute(&settings.folder));
    sdl.write_small(left, INFO_TOP + 15.0, &first, theme.value);
    sdl.write_small(left, INFO_TOP + 26.0, &second, theme.value);
    sdl.write_whole(left, INFO_TOP + 38.0, &status.0, if status.1 { theme.good } else { theme.bad });
}

/// The hint under the footer on tabs without a line of their own.
const TAB_HINT: [&str; 2] = ["LB/RB or Q/E: change tab", "Arrows/d-pad, Enter/A, Esc: back"];

fn draw(sdl: &Sdl, game: &Game, settings: &Settings, status: &(String, bool), warning: &Option<[String; 2]>, selected: usize, tab: Tab, tabs: &[Tab], waiting: bool) {
    sdl.background();
    sdl.header(&game.title.to_uppercase(), game.version);
    draw_tab_bar(sdl, tabs, tab);
    let all = rows(game, settings, tab);
    if tab == Tab::Main {
        draw_info(sdl, settings, status);
    }
    for (index, row) in all.iter().enumerate() {
        let area = row_area(&all, index, tab);
        let [x, top, width, height] = area;
        sdl.panel(area, index == selected);
        // Start and Quit are the buttons of the footer, in the usual size; the rows' text is
        // smaller.
        let text_font = if matches!(row, Row::Start | Row::Quit) { &font::NORMAL } else { &font::ROW };
        let line = top + (height - text_font.height) / 2.0;
        let left = MARGIN + 4.0;
        let label = label_of(game, *row);
        let centred = x + (width - text_font.text_width(label)) / 2.0;
        // What is greyed out has nothing to choose: its label and value are dim.
        let greyed = match row {
            Row::SkipLauncher => !status.1,
            Row::Scale | Row::Drawing => fixed_resolution(game, settings),
            _ => false,
        };
        let right = right_text(game, settings, status, *row, waiting && index == selected);
        match row {
            Row::HotkeysReset => sdl.write_row(centred, line, label, theme().text),
            Row::Quit => sdl.write(centred, line, label, theme().text),
            Row::Start => sdl.write(centred, line, label, if status.1 { theme().good } else { theme().dim }),
            _ => {
                sdl.write_row(left, line, label, if greyed { theme().dim } else { theme().text });
                if let Some(right) = right {
                    // A disc or a music bank that can't be found shows in the warning colour.
                    let missing = match row {
                        Row::Disc => found_disc(game, &settings.disc).is_err(),
                        Row::Bank => !bank_value(&settings.soundfont).1,
                        _ => false,
                    };
                    let colour = if greyed { theme().dim } else if missing { theme().bad } else { theme().value };
                    sdl.write_right(line, &right, colour);
                }
            }
        }
    }
    for (index, (text, colour)) in footer_lines(game, settings, status, warning, tab, all.get(selected).copied(), waiting).iter().enumerate() {
        // Between the last row and the frame's inner edge, clear of the gold (user, 2026-11-30).
        sdl.write_small((WIDTH - font::SMALL.text_width(text)) / 2.0, HEIGHT - 33.0 + index as f32 * 10.0, text, *colour);
    }
    if !TAKING_PICTURE.load(std::sync::atomic::Ordering::Relaxed) {
        unsafe { (sdl.present)(sdl.renderer) };
    }
}

/// What a row shows at its right, between its arrows or as its value: what `draw` writes there,
/// and what `fingerprint` lists. `waiting_here` is a hotkey row that awaits its new key.
fn right_text(game: &Game, settings: &Settings, status: &(String, bool), row: Row, waiting_here: bool) -> Option<String> {
    match row {
        Row::Disc => Some(match found_disc(game, &settings.disc) {
            Ok(place) => disc_name(&place),
            Err(_) => "Choose disc image...".to_string(),
        }),
        Row::Bank => Some(bank_value(&settings.soundfont).0),
        // Offered only once the game folder checks out.
        Row::SkipLauncher if !status.1 => Some("Off".to_string()),
        Row::Hotkey(_) if waiting_here => Some(HOTKEY_WAITING.to_string()),
        Row::Hotkey(hotkey) => Some(hotkeys::display_name(hotkeys::all()[hotkey])),
        // Greyed out, with no arrows: there's nothing to choose.
        Row::Scale if fixed_resolution(game, settings) => Some("640 x 480".to_string()),
        // The game's own software renderer runs on the processor.
        Row::Drawing if fixed_resolution(game, settings) => Some("CPU".to_string()),
        _ => value_text(game, row, settings),
    }
}

/// The two lines under the footer. A warning takes the place of the hints, which are the least
/// needed. `chosen` is the row that's selected, which has a hint of its own for the music bank.
fn footer_lines(game: &Game, settings: &Settings, status: &(String, bool), warning: &Option<[String; 2]>, tab: Tab, chosen: Option<Row>, waiting: bool) -> [(String, (u8, u8, u8)); 2] {
    let theme = theme();
    let (first, second) = match warning {
        Some([first, second]) => ((first.clone(), theme.value), (second.clone(), theme.value)),
        None if tab == Tab::Hotkeys && waiting => ((HOTKEY_WAITING_HINT[0].to_string(), theme.value), (HOTKEY_WAITING_HINT[1].to_string(), theme.dim)),
        None if tab == Tab::Hotkeys => ((HOTKEY_HINT[0].to_string(), theme.dim), (HOTKEY_HINT[1].to_string(), theme.dim)),
        None if tab == Tab::Main => {
            let keys = if !status.1 { message::PROBLEM_HINT } else { "Arrows/d-pad, Enter/A, Esc to quit" };
            (("Drop a disc image or folder here".to_string(), theme.dim), (keys.to_string(), theme.dim))
        }
        None => {
            let hint = if chosen == Some(Row::Bank) {
                BANK_HINT
            } else if chosen == Some(Row::Resolution) {
                if dos_version(&settings.folder) { RESOLUTION_HINT_DOS } else { RESOLUTION_HINT }
            } else if tab == Tab::Graphics && fixed_resolution(game, settings) {
                "Software draws 3D at 640 x 480"
            } else if tab == Tab::Graphics && settings.processor && settings.scale >= 4 {
                "Higher 3D resolutions need a fast CPU"
            } else if tab == Tab::Sound {
                // Z saves the settings when the game starts, not when the launcher is left.
                "Kept when you start the game"
            } else {
                TAB_HINT[0]
            };
            ((hint.to_string(), theme.dim), (TAB_HINT[1].to_string(), theme.dim))
        }
    };
    [first, second]
}

/// A text of what a tab's picture shows, saved beside it as `NAME.txt` and kept in the README's
/// `release/launcher-rows/` folder: one line per row (label, then its right side) and per
/// footer line, and for the main tab the tabs, the status and the theme. It has no version: the
/// picture doesn't either. `./port check` compares it with a fresh one, so a picture that no
/// longer shows the launcher is found (`tools/check-launcher-pictures.py`). The game folder's
/// path is left out, as it differs from run to run.
fn fingerprint(game: &Game, settings: &Settings, status: &(String, bool), warning: &Option<[String; 2]>, tab: Tab, tabs: &[Tab], selected: usize, waiting: bool) -> String {
    let all = rows(game, settings, tab);
    let mut text = format!("tab: {}\n", tab.label());
    if tab == Tab::Main {
        text += &format!("title: {}\ntabs: {}\nstatus: {}\ntheme: {}\n", game.title.to_uppercase(), tabs.iter().map(|tab| tab.label()).collect::<Vec<_>>().join(", "), status.0, game.theme);
    }
    for (index, row) in all.iter().enumerate() {
        let right = right_text(game, settings, status, *row, waiting && index == selected).unwrap_or_default();
        text += &format!("row: {} | {}\n", label_of(game, *row), right);
    }
    for (line, _) in footer_lines(game, settings, status, warning, tab, all.get(selected).copied(), waiting) {
        text += &format!("footer: {line}\n");
    }
    text
}

/// Set while `snapshot` draws, so the drawing stays in the renderer to be read.
static TAKING_PICTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The `launcher:NAME` script step, for the look of the launcher: with a
/// display (`./port recomp z "display launcher:NAME ..."`), the launcher is
/// drawn once and saved as NAME.png beside the run's other pictures, and the
/// scripted run goes on without it.
pub fn snapshot(game: &Game, settings: &Settings) {
    let Ok(script) = std::env::var("RECOMP_SCRIPT") else { return };
    let Some(name) = script.split_whitespace().find_map(|step| step.strip_prefix("launcher:")) else { return };
    // The texts of an earlier run go, so that a tab the launcher no longer has leaves none.
    let out = std::env::var("RECOMP_OUT").unwrap_or_else(|_| ".".to_string());
    for entry in std::fs::read_dir(&out).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().to_string();
        if file.starts_with(name) && file.ends_with(".txt") && file.get(name.len()..name.len() + 1).is_none_or(|next| next == "." || next == "-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = THEME.set(Theme::parse(game.theme));
    let Some(sdl) = Sdl::open(game) else {
        println!("no window for the launcher's picture");
        return;
    };
    let tab_list = tabs(game, settings);
    // With the warning a player would see about these files.
    let warning = folder_warning(game, &settings.folder);
    // `waiting` draws the Hotkeys tab as it is while a key is awaited, which has the longest texts.
    let picture_of = |name: &str, tab: Tab, waiting: bool| {
        let all = rows(game, settings, tab);
        let start = all.iter().position(|row| *row == Row::Start).unwrap_or(0);
        let status = game_status(game, settings);
        TAKING_PICTURE.store(true, std::sync::atomic::Ordering::Relaxed);
        draw(&sdl, game, settings, &status, &warning, start, tab, &tab_list, waiting);
        TAKING_PICTURE.store(false, std::sync::atomic::Ordering::Relaxed);
        save_picture(&sdl, name);
        let text = fingerprint(game, settings, &status, &warning, tab, &tab_list, start, waiting);
        let _ = std::fs::write(format!("{out}/{name}.txt"), text);
    };
    picture_of(name, Tab::Main, false);
    // Each other tab too, as NAME-graphics.png and so on.
    for tab in tab_list.iter().skip(1) {
        picture_of(&format!("{name}-{}", tab.label().to_lowercase()), *tab, *tab == Tab::Hotkeys);
    }
    if let Some(text) = problem_text(game, settings) {
        println!("launcher message: {text}");
        message::draw(&sdl, game, "Game files", &message::lines(&text), 0, message::BACK, None);
        save_picture(&sdl, &format!("{name}-message"));
    }
    sdl.close();
}

/// Saves what's drawn as NAME.png beside the run's other pictures.
fn save_picture(sdl: &Sdl, name: &str) {
    const PIXELFORMAT_RGB24: u32 = 0x1710_1803;
    unsafe {
        let read = (sdl.read_pixels)(sdl.renderer, std::ptr::null());
        let rgb = if read.is_null() { read } else { (sdl.convert_surface)(read, PIXELFORMAT_RGB24) };
        if !rgb.is_null() {
            let base = rgb as *const u8;
            let (width, height, pitch) = (*(base.add(8) as *const i32), *(base.add(12) as *const i32), *(base.add(16) as *const i32));
            let pixels = *(base.add(24) as *const *const u8);
            let mut rows = Vec::with_capacity((width * height * 3) as usize);
            for y in 0..height {
                rows.extend_from_slice(std::slice::from_raw_parts(pixels.add((y * pitch) as usize), (width * 3) as usize));
            }
            let out = std::env::var("RECOMP_OUT").unwrap_or_else(|_| ".".to_string());
            crate::host::script::write_png(&format!("{out}/{name}.png"), width as u32, height as u32, &rows);
            println!("launcher saved as {name}.png");
            (sdl.destroy_surface)(rgb);
        }
        if !read.is_null() {
            (sdl.destroy_surface)(read);
        }
    }
}

/// Whether the chosen renderer draws 3D at 640x480 whatever the resolution row says. Only Glide
/// is drawn by the runtime, at any size. The chosen resolution is kept for when Glide is chosen
/// again.
fn fixed_resolution(game: &Game, settings: &Settings) -> bool {
    game.renderers.get(settings.renderer).is_some_and(|(_, label)| label.eq_ignore_ascii_case("Software"))
}

/// The value a setting row shows on its right, between its arrows.
fn value_text(game: &Game, row: Row, settings: &Settings) -> Option<String> {
    let value = match row {
        Row::Scale if fixed_resolution(game, settings) => return None,
        Row::Scale => format!("{} x {}", 640 * settings.scale, 480 * settings.scale),
        Row::Resolution => {
            let (width, height) = used_resolution(settings.resolution, dos_version(&settings.folder));
            format!("{width} x {height}")
        }
        Row::Drawing if fixed_resolution(game, settings) => return None,
        // "Graphics card (OpenGL)" doesn't fit beside the label.
        Row::Drawing => (if settings.processor { "CPU" } else { "GPU (OpenGL)" }).to_string(),
        Row::Display => (if settings.fullscreen { "Fullscreen" } else { "Window" }).to_string(),
        Row::Vsync => (if settings.vsync { "On" } else { "Off" }).to_string(),
        Row::Renderer => game.renderers.get(settings.renderer)?.1.to_string(),
        Row::Language => game.languages.get(settings.language)?.1.to_string(),
        Row::Switch(switch) => (if settings.switches[switch] { "On" } else { "Off" }).to_string(),
        Row::Mod(index) => (if settings.mods[index] { "On" } else { "Off" }).to_string(),
        Row::Files => (if settings.xdg { "Home (XDG)" } else { "Beside program" }).to_string(),
        Row::SkipLauncher => (if settings.skip_launcher { "On" } else { "Off" }).to_string(),
        _ => return None,
    };
    Some(format!("< {value} >"))
}

/// The step a click at `x` on a row means: down on its `<`, up on its `>`, and
/// otherwise what Enter does.
fn click_step(game: &Game, row: Row, settings: &Settings, x: f32) -> i32 {
    let right = WIDTH - MARGIN - 4.0;
    let Some(text) = value_text(game, row, settings) else { return 0 };
    let character = font::ROW.width;
    let left = right - font::ROW.text_width(&text);
    // A little wider than the arrow itself, which is one character.
    if (left - character..left + 1.5 * character).contains(&x) {
        -1
    } else if (right - 1.5 * character..right + character).contains(&x) {
        1
    } else {
        0
    }
}

/// Changes a setting by one step, or does what a button row does. Returns the
/// outcome when the launcher is done.
fn change(sdl: &Sdl, game: &Game, row: Row, step: i32, settings: &mut Settings, ready: bool) -> Option<bool> {
    note(&format!("pressed {row:?}, step {step}"));
    match row {
        Row::Folder => {
            let start = dialog_start(&settings.folder);
            unsafe { (sdl.pick_folder)(folder_picked, std::ptr::null_mut(), sdl.window, start.as_ptr(), false) };
        }
        // A file: the disc image, or any file of a game that's in a folder.
        Row::File => {
            let start = dialog_start(&settings.folder);
            unsafe { (sdl.pick_file)(folder_picked, std::ptr::null_mut(), sdl.window, std::ptr::null(), 0, start.as_ptr(), false) };
        }
        // The disc image, or any file of a disc mounted or copied to a folder.
        Row::Disc => {
            let start = dialog_start(if settings.disc.is_empty() { &settings.folder } else { &settings.disc });
            unsafe { (sdl.pick_file)(disc_picked, std::ptr::null_mut(), sdl.window, std::ptr::null(), 0, start.as_ptr(), false) };
        }
        Row::Bank if step == 0 => {
            let start = dialog_start(if settings.soundfont.is_empty() { &settings.folder } else { &settings.soundfont });
            unsafe { (sdl.pick_file)(bank_picked, std::ptr::null_mut(), sdl.window, std::ptr::null(), 0, start.as_ptr(), false) };
        }
        Row::Scale if fixed_resolution(game, settings) => {}
        Row::Scale => {
            let next = settings.scale as i32 + if step == 0 { 1 } else { step };
            settings.scale = if next > LAST_SCALE as i32 { FIRST_SCALE } else if next < FIRST_SCALE as i32 { LAST_SCALE } else { next as u32 };
        }
        Row::Resolution => settings.resolution = next_resolution(settings.resolution, step, dos_version(&settings.folder)),
        Row::Drawing if fixed_resolution(game, settings) => {}
        Row::Drawing => settings.processor = !settings.processor,
        Row::Display => settings.fullscreen = !settings.fullscreen,
        Row::Vsync => settings.vsync = !settings.vsync,
        Row::Renderer => {
            let count = game.renderers.len() as i32;
            settings.renderer = (settings.renderer as i32 + if step == 0 { 1 } else { step }).rem_euclid(count) as usize;
        }
        Row::Language => {
            let count = game.languages.len() as i32;
            settings.language = (settings.language as i32 + if step == 0 { 1 } else { step }).rem_euclid(count) as usize;
        }
        Row::Switch(index) => settings.switches[index] = !settings.switches[index],
        Row::Mod(index) => settings.mods[index] = !settings.mods[index],
        Row::Files => settings.xdg = !settings.xdg,
        Row::SkipLauncher if ready => settings.skip_launcher = !settings.skip_launcher,
        Row::HotkeysReset if step == 0 => hotkeys::reset(),
        Row::Start if step == 0 && ready => return Some(true),
        Row::Quit if step == 0 => return Some(false),
        _ => {}
    }
    None
}

/// The Hotkeys tab's texts, each short enough for its line in the small font
/// (`hotkey_texts_fit_the_screen`).
const HOTKEY_WAITING: &str = "Press a key or button";
const HOTKEY_WAITING_HINT: [&str; 2] = ["Press a key or button", "Esc/B: cancel"];
const HOTKEY_HINT: [&str; 2] = ["Enter/A: change   Del/X: none", "LB/RB or Q/E: tab, Esc/B: back"];

/// What a key or button does on the Hotkeys tab while a hotkey waits for its new key: the
/// next key or button becomes the hotkey's, and Escape or B cancels. Returns the new key, if one
/// was set.
fn hotkey_answer(index: usize, kind: u32, key: u32, button: u8) -> Option<u32> {
    match kind {
        EVENT_KEY_DOWN if key != KEY_ESCAPE => {
            hotkeys::set(index, key);
            Some(key)
        }
        EVENT_GAMEPAD_BUTTON_DOWN if button != BUTTON_EAST => {
            hotkeys::set(index, hotkeys::pad(button));
            Some(hotkeys::pad(button))
        }
        _ => None,
    }
}

/// The row to select: Start when the game is ready, else the disc's row when the folder
/// is an installed copy that only lacks its disc, else the folder's.
fn waiting_row(all: &[Row], status: &(String, bool)) -> usize {
    if status.1 {
        return all.iter().position(|row| *row == Row::Start).unwrap_or(0);
    }
    all.iter().position(|row| *row == Row::Disc).unwrap_or(0)
}

pub fn show(game: &Game, mut settings: Settings) -> Outcome {
    let gave_folder = std::env::args().skip(1).any(|argument| !argument.starts_with("--"));
    load(game, &mut settings, gave_folder);
    let _ = THEME.set(Theme::parse(game.theme));
    note_settings(game, &settings);
    note("opening the window");
    let Some(sdl) = Sdl::open(game) else {
        note(&format!("no window: {}", sdl_error()));
        return Outcome::Unavailable(settings);
    };
    note("window open, checking the game");
    let mut tab = Tab::Main;
    let tabs = tabs(game, &settings);
    let mut all = rows(game, &settings, tab);
    let mut status = game_status(game, &settings);
    note(&status.0);
    // Whether the chosen hotkey waits for its key.
    let mut waiting = false;
    let mut warning = folder_warning(game, &settings.folder);
    // Why starting failed, with the row's line for it, until other files are picked.
    let mut failure: Option<(&str, String)> = None;
    // Start is ready to press, unless the folder or the disc needs choosing first.
    let mut selected = waiting_row(&all, &status);
    let mut event = Event([0; 128]);
    let finished = loop {
        let mut result = None;
        let mut show_problem = false;
        while unsafe { (sdl.poll)(&mut event) } {
            unsafe { (sdl.convert)(sdl.renderer, &mut event) };
            let kind = event.u32_at(0);
            // A hotkey waits for its key: every key and button is the answer, the ones that
            // change tabs and rows too, and only Escape and B cancel.
            if waiting {
                if kind == EVENT_QUIT {
                    result = Some(false);
                    break;
                }
                if let Row::Hotkey(hotkey) = all[selected] {
                    let answer = hotkey_answer(hotkey, kind, event.u32_at(28), event.0[20]);
                    if let Some(key) = answer {
                        note(&format!("hotkey {} set to {}", hotkeys::HOTKEYS[hotkey].name, hotkeys::display_name(key)));
                    }
                    if answer.is_some() || matches!(kind, EVENT_KEY_DOWN | EVENT_GAMEPAD_BUTTON_DOWN) {
                        waiting = false;
                    }
                }
                continue;
            }
            // Delete, Backspace or X turns the chosen hotkey off: no key triggers it.
            let clear = match kind {
                EVENT_KEY_DOWN => matches!(event.u32_at(28), KEY_DELETE | KEY_BACKSPACE),
                EVENT_GAMEPAD_BUTTON_DOWN => event.0[20] == BUTTON_WEST,
                _ => false,
            };
            if clear {
                match all[selected] {
                    Row::Hotkey(hotkey) => {
                        hotkeys::set(hotkey, hotkeys::NONE);
                        note(&format!("hotkey {} turned off", hotkeys::HOTKEYS[hotkey].name));
                    }
                    // Delete, Backspace or X on the music bank goes back to the built-in one.
                    Row::Bank => {
                        settings.soundfont.clear();
                        note("music bank: built in");
                    }
                    _ => {}
                }
                continue;
            }
            // LB and RB, Q and E, Page Up and Page Down, Ctrl+Tab, or a click on a tab.
            let tab_step = match kind {
                EVENT_KEY_DOWN => tabs::key_step(event.u32_at(28), event.0[32]),
                EVENT_GAMEPAD_BUTTON_DOWN => tabs::button_step(event.0[20]),
                _ => None,
            };
            let clicked = if kind == EVENT_MOUSE_BUTTON_DOWN { tabs::at(&tabs, BAR_TOP, event.f32_at(28), event.f32_at(32)).map(|index| tabs[index]) } else { None };
            if let Some(next) = clicked.or_else(|| tab_step.map(|step| tabs::stepped(&tabs, tab, step))) {
                if next != tab {
                    tab = next;
                    all = rows(game, &settings, tab);
                    selected = 0;
                    note(&format!("tab {}", tab.label()));
                }
                continue;
            }
            let action = match kind {
                EVENT_QUIT => Some((None, 0, true)),
                EVENT_KEY_DOWN => match event.u32_at(28) {
                    KEY_UP => Some((Some(-1), 0, false)),
                    KEY_DOWN => Some((Some(1), 0, false)),
                    KEY_LEFT => Some((None, -1, false)),
                    KEY_RIGHT => Some((None, 1, false)),
                    KEY_RETURN | KEY_SPACE => Some((None, 0, false)),
                    KEY_ESCAPE => Some((None, 0, true)),
                    _ => None,
                },
                EVENT_GAMEPAD_ADDED => {
                    unsafe { (sdl.open_gamepad)(event.u32_at(16)) };
                    None
                }
                EVENT_GAMEPAD_BUTTON_DOWN => match event.0[20] {
                    BUTTON_UP => Some((Some(-1), 0, false)),
                    BUTTON_DOWN => Some((Some(1), 0, false)),
                    BUTTON_LEFT => Some((None, -1, false)),
                    BUTTON_RIGHT => Some((None, 1, false)),
                    BUTTON_SOUTH => Some((None, 0, false)),
                    BUTTON_START => {
                        // Start game, from any tab.
                        selected = all.iter().position(|row| *row == Row::Start).unwrap_or(0);
                        Some((None, 0, false))
                    }
                    BUTTON_EAST => Some((None, 0, true)),
                    _ => None,
                },
                kind @ (EVENT_MOUSE_MOTION | EVENT_MOUSE_BUTTON_DOWN) => {
                    let (x, y) = (event.f32_at(28), event.f32_at(32));
                    let hit = (0..all.len()).find(|index| {
                        let [left, top, width, height] = row_area(&all, *index, tab);
                        (left..left + width).contains(&x) && (top..top + height).contains(&y)
                    });
                    match hit {
                        Some(index) => {
                            selected = index;
                            (kind == EVENT_MOUSE_BUTTON_DOWN).then(|| (None, click_step(game, all[index], &settings, x), false))
                        }
                        None => None,
                    }
                }
                EVENT_DROP_FILE => {
                    take_drop(&event);
                    None
                }
                _ => None,
            };
            let Some((movement, step, quit)) = action else { continue };
            // Escape and B go back to the main tab before they leave the launcher, and
            // closing the window always quits.
            if quit && kind != EVENT_QUIT && tab != Tab::Main {
                tab = Tab::Main;
                all = rows(game, &settings, tab);
                selected = 0;
                continue;
            }
            if quit {
                result = Some(false);
                break;
            }
            if let Some(movement) = movement {
                selected = (selected as i32 + movement).rem_euclid(all.len() as i32) as usize;
                continue;
            }
            let row = all[selected];
            // Left and right move between the two buttons of the footer.
            if step != 0 && matches!(row, Row::Start | Row::Quit) {
                if (row == Row::Start) == (step > 0) {
                    selected = all.iter().position(|other| *other != row && matches!(other, Row::Start | Row::Quit)).unwrap_or(selected);
                }
                continue;
            }
            // A hotkey's row waits for its new key.
            if step == 0 && matches!(row, Row::Hotkey(_)) {
                waiting = true;
                continue;
            }
            // Start with files that can't be used says why.
            if row == Row::Start && step == 0 && !status.1 {
                show_problem = true;
                break;
            }
            let done = change(&sdl, game, row, step, &mut settings, status.1);
            // Where files are kept holds from the moment it's picked, not only from the
            // start: unpacking and copying write there, and an installed copy's disc is
            // looked for there. Saving takes it up.
            if row == Row::Files {
                save(game, &settings);
                // The folders couldn't be made: the row says what's so.
                settings.xdg = xdg_on();
                status = game_status(game, &settings);
                note(&status.0);
                failure = None;
                all = rows(game, &settings, tab);
                selected = all.iter().position(|row| *row == Row::Files).unwrap_or(0);
            }
            if let Some(done) = done {
                result = Some(done);
                break;
            }
        }
        if let Some(picked) = PICKED.lock().unwrap().take() {
            note(&format!("picked {picked:?}"));
            settings.folder = game_place(game, &picked);
            status = game_status(game, &settings);
            note(&status.0);
            failure = None;
            // A copy that only waits for its CD to be chosen has nothing to explain yet.
            show_problem = !status.1 && !(folder_status(game, &settings.folder).1 && settings.disc.is_empty());
            warning = folder_warning(game, &settings.folder);
            // The folder's rows are on the main tab.
            tab = Tab::Main;
            waiting = false;
            all = rows(game, &settings, tab);
            selected = waiting_row(&all, &status);
        }
        if let Some(picked) = PICKED_DISC.lock().unwrap().take() {
            note(&format!("picked the disc {picked:?}"));
            settings.disc = picked;
            status = game_status(game, &settings);
            note(&status.0);
            failure = None;
            show_problem = !status.1;
            tab = Tab::Main;
            all = rows(game, &settings, tab);
            selected = waiting_row(&all, &status);
        }
        if let Some(picked) = PICKED_BANK.lock().unwrap().take() {
            note(&format!("picked the music bank {picked:?}"));
            match pick_bank(&picked) {
                Ok(bank) => settings.soundfont = bank,
                Err(problem) => {
                    if message::show(&sdl, game, BANK_LABEL, &problem) {
                        result = Some(false);
                    }
                }
            }
        }
        // A disc image, a read-only folder and an installed copy's disc are unpacked or
        // copied before the game starts, with the progress shown. If that fails the
        // launcher stays, with the reason where the folder's state is shown.
        if result == Some(true) {
            note("preparing the start");
            let mut unpacking = progress_screen(&sdl, game, "Unpacking the disc");
            let mut copying = progress_screen(&sdl, game, "Copying the game from the disc");
            if let Err((title, problem)) = prepare_start(game, &settings, &mut unpacking, &mut copying) {
                note(&problem);
                status = (title.to_string(), false);
                failure = Some((title, problem));
                show_problem = true;
                tab = Tab::Main;
                all = rows(game, &settings, tab);
                selected = waiting_row(&all, &status);
                result = None;
            }
        }
        if show_problem && result.is_none() {
            let told = match &failure {
                Some((title, problem)) => Some((*title, problem.clone())),
                None => problem_text(game, &settings).map(|problem| ("Game files", problem)),
            };
            if let Some((title, text)) = told {
                if message::show(&sdl, game, title, &text) {
                    result = Some(false);
                }
            }
        }
        if let Some(done) = result {
            break done;
        }
        draw(&sdl, game, &settings, &status, &warning, selected, tab, &tabs, waiting);
        unsafe { (sdl.delay)(FRAME_MILLISECONDS) };
    };
    note(if finished { "closing to start the game" } else { "closing, the player quit" });
    note_settings(game, &settings);
    sdl.close();
    close(game, settings, finished)
}

/// What the launcher hands on when it closes, to start the game (`finished`)
/// or not. The settings are kept either way: a row changed and then left with
/// Quit (or Escape) stays changed at the next start (as in Extreme Assault,
/// Drakan and the shared launcher; user, 2026-12-12: "clicking quit should
/// save the settings").
fn close(game: &Game, settings: Settings, finished: bool) -> Outcome {
    save(game, &settings);
    if finished {
        Outcome::Start(settings)
    } else {
        Outcome::Quit
    }
}

#[cfg(test)]
mod image_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_texts_fit_the_screen() {
        // A line centred stays inside the frame.
        for line in HOTKEY_WAITING_HINT.into_iter().chain(HOTKEY_HINT).chain(TAB_HINT) {
            assert!(font::SMALL.text_width(line) <= WIDTH - 2.0 * MARGIN, "{line:?}");
        }
        // A hotkey's name shares its row with the wait for its key.
        for hotkey in hotkeys::HOTKEYS.iter() {
            assert!(font::ROW.text_width(hotkey.label) + font::ROW.width + font::ROW.text_width(HOTKEY_WAITING) <= WIDTH - 2.0 * MARGIN - 8.0, "{}", hotkey.label);
        }
    }

    static GAME: Game = Game {
        title: "Test",
        version: "1",
        needs: "",
        command: "",
        switches: &[],
        renderers: &[],
        languages: &[],
        mods: &[],
        modules: &[],
        tables: &[],
        icon: &[],
        music: &[],
        registry: &[],
        cd: "",
        theme: "",
    };

    fn settings() -> Settings {
        Settings {
            folder: String::new(),
            disc: String::new(),
            soundfont: String::new(),
            scale: 1,
            fullscreen: false,
            vsync: true,
            resolution: (0, 0),
            processor: false,
            xdg: false,
            skip_launcher: false,
            switches: Vec::new(),
            renderer: 0,
            language: 0,
            mods: Vec::new(),
        }
    }

    #[test]
    fn the_music_bank_is_saved_and_read_back() {
        let bank = absolute("banks/mine.sf2");
        let mut chosen = settings();
        assert!(!settings_text(&GAME, &chosen).contains("soundfont="));
        chosen.soundfont = bank.clone();
        assert!(settings_text(&GAME, &chosen).contains(&format!("\nsoundfont={bank}\n")));
        let mut read = settings();
        apply_saved(&GAME, &mut read, &format!("soundfont={bank}\n"), &[], false);
        assert_eq!(read.soundfont, bank);
    }

    #[test]
    fn the_resolution_is_saved_and_read_back() {
        let mut chosen = settings();
        // The original's size leaves no line, as a new install has none.
        assert!(!settings_text(&GAME, &chosen).contains("resolution="));
        chosen.resolution = (960, 720);
        let text = settings_text(&GAME, &chosen);
        assert!(text.contains("\nresolution=960x720\n"));
        let mut read = settings();
        apply_saved(&GAME, &mut read, &text, &[], false);
        assert_eq!(read.resolution, (960, 720));
        // The command line wins, and nonsense is the original's size.
        read.resolution = (800, 600);
        apply_saved(&GAME, &mut read, &text, &["--resolution=800x600".to_string()], false);
        assert_eq!(read.resolution, (800, 600));
        apply_saved(&GAME, &mut read, "resolution=big\n", &[], false);
        assert_eq!(read.resolution, (0, 0));
    }

    #[test]
    fn the_resolution_row_goes_through_every_size_both_ways() {
        let mut size = (0, 0);
        for expected in [(800, 600), (960, 720), (1280, 960), (0, 0)] {
            size = next_resolution(size, 1, false);
            assert_eq!(size, expected);
        }
        assert_eq!(next_resolution((0, 0), -1, false), (1280, 960));
        assert_eq!(next_resolution((800, 600), 0, false), (960, 720));
        assert!(rows(&GAME, &settings(), Tab::Graphics).contains(&Row::Resolution));
        let mut chosen = settings();
        assert_eq!(value_text(&GAME, Row::Resolution, &chosen).unwrap(), "< 640 x 480 >");
        chosen.resolution = (1280, 960);
        assert_eq!(value_text(&GAME, Row::Resolution, &chosen).unwrap(), "< 1280 x 960 >");
        for hint in [RESOLUTION_HINT, RESOLUTION_HINT_DOS] {
            assert!(font::SMALL.text_width(hint) <= WIDTH - 2.0 * MARGIN, "{hint:?}");
        }
    }

    #[test]
    fn the_dos_version_offers_its_own_two_sizes() {
        for step in [1, -1, 0] {
            assert_eq!(next_resolution((0, 0), step, true), (640, 480));
            assert_eq!(next_resolution((640, 480), step, true), (0, 0));
        }
        assert_eq!(used_resolution((0, 0), true), (640, 400));
        assert_eq!(used_resolution((640, 480), true), (640, 480));
        // Chosen for the other version, with the same settings file.
        assert_eq!(used_resolution((1280, 960), true), (640, 480));
        assert_eq!(next_resolution((1280, 960), 1, true), (0, 0));
        assert_eq!(used_resolution((640, 480), false), (640, 480));
        assert_eq!(next_resolution((640, 480), 1, false), (800, 600));
    }

    #[test]
    fn a_music_bank_on_the_command_line_wins() {
        for given in ["--soundfont=given.sf2", "--soundfont="] {
            let mut read = settings();
            read.soundfont = given.strip_prefix("--soundfont=").unwrap().to_string();
            let before = read.soundfont.clone();
            apply_saved(&GAME, &mut read, "soundfont=saved.sf2\n", &[given.to_string()], false);
            assert_eq!(read.soundfont, before);
        }
    }

    #[test]
    fn the_music_bank_row_fits_and_marks_a_missing_file() {
        assert_eq!(bank_value(""), ("Built in".to_string(), true));
        let (name, there) = bank_value("/nowhere/a very long name of a bank in the XP style.sf2");
        assert!(!there && name.len() <= BANK_NAME_LONGEST && name.ends_with(".sf2"), "{name}");
        assert!(BANK_HINT.len() <= LONGEST_TEXT);
        assert!(rows(&GAME, &settings(), Tab::Sound).contains(&Row::Bank));
        assert!(tabs(&GAME, &settings()).contains(&Tab::Sound));
        assert!(pick_bank("/nowhere/bank.sf2").is_err());
    }

    #[test]
    fn window_fits_the_screen() {
        // 1024x768 with a taskbar: 640x480.
        assert_eq!(window_scale(Some((1024, 728))), 2);
        // With no taskbar, 960x720 and its title bar just fit.
        assert_eq!(window_scale(Some((1024, 768))), 3);
        assert_eq!(window_scale(Some((1920, 1040))), 4);
        assert_eq!(window_scale(Some((3840, 2100))), 4);
        assert_eq!(window_scale(Some((800, 560))), 2);
        assert_eq!(window_scale(Some((640, 400))), 1);
        assert_eq!(window_scale(None), FALLBACK_WINDOW_SCALE);
        assert_eq!(window_scale(Some((0, 0))), FALLBACK_WINDOW_SCALE);
    }

    #[test]
    fn every_tab_ends_with_start_and_quit_in_the_footer() {
        let shown = tabs(&GAME, &settings());
        // Sound has the music bank, and Hotkeys its rows, in every game.
        assert!(shown.starts_with(&[Tab::Main, Tab::Graphics, Tab::Sound, Tab::Hotkeys]), "{shown:?}");
        for tab in shown {
            let all = rows(&GAME, &settings(), tab);
            assert!(all.len() > FOOTER_ROWS, "{tab:?} has rows");
            assert_eq!(all[all.len() - FOOTER_ROWS..], [Row::Start, Row::Quit], "{tab:?}");
            // Every row fits above the footer, and is tall enough for the small font.
            let mut bottom = if tab == Tab::Main { INFO_TOP + INFO_HEIGHT } else { BAR_TOP + tabs::BAR_HEIGHT };
            for index in 0..all.len() - FOOTER_ROWS {
                let [_, top, _, height] = row_area(&all, index, tab);
                assert!(top >= bottom && height >= font::ROW.height, "{tab:?} row {index}");
                bottom = top + height;
            }
            assert!(bottom <= FOOTER_TOP, "{tab:?}");
        }
    }

    #[test]
    fn skip_launcher_is_on_the_advanced_tab_not_the_main_one() {
        assert!(!rows(&GAME, &settings(), Tab::Main).contains(&Row::SkipLauncher));
        let advanced = rows(&GAME, &settings(), Tab::Advanced);
        assert_eq!(advanced[..1], [Row::SkipLauncher]);
        assert_eq!(advanced.contains(&Row::Files), XDG_OFFERED);
        assert!(tabs(&GAME, &settings()).contains(&Tab::Advanced));
        assert_eq!(label_of(&GAME, Row::SkipLauncher), "Skip launcher next time");
    }

    #[test]
    fn the_hotkeys_tab_has_a_row_for_each_key() {
        let all = rows(&GAME, &settings(), Tab::Hotkeys);
        assert_eq!(all.len(), hotkeys::HOTKEYS.len() + 1 + FOOTER_ROWS);
        assert_eq!(all[hotkeys::HOTKEYS.len()], Row::HotkeysReset);
        assert_eq!(label_of(&GAME, Row::Hotkey(0)), hotkeys::HOTKEYS[0].label);
        // VSync is a row of Graphics, off by default for a new install.
        assert!(rows(&GAME, &settings(), Tab::Graphics).contains(&Row::Vsync));
    }

    #[test]
    fn header_is_never_cut_off() {
        let rest = |version| header_rest(version, false);
        assert_eq!(header_font("INCUBATION", &rest("0.6-beta")).width, font::NORMAL.width);
        // 45 characters: too many for the usual font, so the small one.
        assert_eq!(header_font("DRAKAN: ORDER OF THE FLAME", &rest("0.1-alpha")).width, font::SMALL.width);
        // The longest line the recompiler lets through still fits in the small font.
        let longest = "X".repeat(52 - " - RUST - ".len());
        let font = header_font(&longest, &rest(""));
        assert!(font.text_width(&longest) + font.text_width(&rest("")) <= HEADER_ROOM);
    }

    #[test]
    fn picture_header_has_no_version() {
        assert_eq!(header_rest("0.70-beta", false), " - RUST - 0.70-beta");
        assert_eq!(header_rest("0.70-beta", true), " - RUST");
        // Whatever the version, the picture's header is the same, so a release doesn't change it.
        assert_eq!(header_rest("0.60-beta", true), header_rest("0.70-beta", true));
        // The picture's header is shorter than the real one, so its font is never the smaller one.
        let title = "DRAKAN: ORDER OF THE FLAME";
        assert!(header_font(title, &header_rest("0.1", true)).width >= header_font(title, &header_rest("0.1", false)).width);
    }

    fn fingerprint_of(settings: &Settings, tab: Tab) -> String {
        fingerprint(&GAME, settings, &(String::from("Found: test"), true), &None, tab, &tabs(&GAME, settings), 0, false)
    }

    #[test]
    fn the_fingerprint_lists_every_row_of_every_tab_and_no_version() {
        let chosen = settings();
        for tab in tabs(&GAME, &chosen) {
            let text = fingerprint_of(&chosen, tab);
            let all = rows(&GAME, &chosen, tab);
            let listed: Vec<&str> = text.lines().filter_map(|line| line.strip_prefix("row: ")).collect();
            assert_eq!(listed.len(), all.len(), "{tab:?}");
            for (line, row) in listed.iter().zip(&all) {
                assert!(line.starts_with(label_of(&GAME, *row)), "{tab:?} {line}");
            }
            assert!(text.starts_with(&format!("tab: {}\n", tab.label())), "{tab:?}");
            assert_eq!(text.lines().filter(|line| line.starts_with("footer: ")).count(), 2, "{tab:?}");
            assert!(!text.contains(" - RUST"), "{tab:?} has the header with the version");
        }
        // The main tab also has what decides the look: the tabs, the status and the theme.
        let main = fingerprint_of(&chosen, Tab::Main);
        assert!(main.contains("tabs: Main, ") && main.contains("status: Found: test\n") && main.contains("theme: ") && main.contains("title: TEST\n"));
    }

    #[test]
    fn the_fingerprint_changes_with_a_value_or_the_hint() {
        let mut chosen = settings();
        let before = fingerprint_of(&chosen, Tab::Graphics);
        assert!(before.contains("row: VSync | < On >\n"));
        chosen.vsync = !chosen.vsync;
        let after = fingerprint_of(&chosen, Tab::Graphics);
        assert!(after.contains("row: VSync | < Off >\n"));
        assert_ne!(before, after);
        // The row with a hotkey's key waiting differs from the one that doesn't.
        let status = (String::new(), true);
        let waiting = fingerprint(&GAME, &chosen, &status, &None, Tab::Hotkeys, &tabs(&GAME, &chosen), 0, true);
        let idle = fingerprint(&GAME, &chosen, &status, &None, Tab::Hotkeys, &tabs(&GAME, &chosen), 0, false);
        assert!(waiting.contains(HOTKEY_WAITING) && !idle.contains(HOTKEY_WAITING));
    }

    #[test]
    fn the_iron_bar_is_as_wide_as_the_rows_and_its_title_clears_the_lamps() {
        let row = row_area(&[Row::Folder], 0, Tab::Main);
        assert_eq!((IRON_BAR[0], IRON_BAR[2]), (row[0], row[2]));
        // Z's line, with a longer version than any so far, centred as `header` does.
        let (title, rest) = ("Z", " - RUST - 0.100-beta");
        let font = header_font(title, rest);
        let width = font.text_width(title) + font.text_width(rest);
        let left = (WIDTH - width) / 2.0;
        assert!(left > IRON_LAMPS[0] + IRON_LAMP_RADIUS + 4.0, "{left}");
        assert!(left + width < IRON_LAMPS[1] - IRON_LAMP_RADIUS - 4.0, "{}", left + width);
        for x in IRON_LAMPS {
            assert!(x - IRON_LAMP_RADIUS > IRON_BAR[0] && x + IRON_LAMP_RADIUS < IRON_BAR[0] + IRON_BAR[2]);
        }
    }
}
