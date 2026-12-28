//! The window, through SDL3, which is loaded when the game starts. Without it
//! the game still runs, with no window, for tests.

use crate::cpu::Cpu;
use crate::host::gamepad;
use crate::host::gl::{self, Cover, Gl};
use crate::sys;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::time::{Duration, Instant};

/// SDL hints set before SDL starts. Relative mode (drags, and DOS games all the
/// time) moves by the system's pointer speed and acceleration, not raw counts,
/// which feel slow and sluggish. Text input stays on from the window's start
/// (typed characters reach the game as WM_CHAR), which on a Steam Deck in game
/// mode would show Steam's on-screen keyboard over the game: SDL's text input
/// shows the screen keyboard on some platforms, so it is switched off.
const SDL_HINTS: [(&CStr, &CStr); 2] = [
    (c"SDL_MOUSE_RELATIVE_SYSTEM_SCALE", c"1"),
    (c"SDL_ENABLE_SCREEN_KEYBOARD", c"0"),
];

mod dialog;
mod font;
pub mod controls;
pub mod menu;

const INIT_VIDEO: u32 = 0x20;
const INIT_GAMEPAD: u32 = 0x2000;
const WINDOW_FULLSCREEN: u64 = 0x1;
const WINDOW_OPENGL: u64 = 0x2;
const WINDOW_RESIZABLE: u64 = 0x20;
const GL_CONTEXT_MAJOR_VERSION: c_int = 17;
const GL_CONTEXT_MINOR_VERSION: c_int = 18;
const GL_CONTEXT_PROFILE_MASK: c_int = 20;
const GL_CONTEXT_PROFILE_CORE: c_int = 1;
/// Where an SDL_Surface keeps its pixels.
const SURFACE_PIXELS: usize = 24;
const LOGICAL_LETTERBOX: c_int = 2;
const PIXELFORMAT_RGB565: u32 = 0x1515_1002;
const PIXELFORMAT_RGBA32: u32 = 0x1676_2004;
const PIXELFORMAT_XRGB8888: u32 = 0x1616_1804;
const ICON_SIZE: c_int = 64;
const TEXTUREACCESS_STREAMING: c_int = 1;
const EVENT_QUIT: u32 = 0x100;
const EVENT_KEY_DOWN: u32 = 0x300;
const EVENT_KEY_UP: u32 = 0x301;
const EVENT_TEXT_INPUT: u32 = 0x303;
const KEY_LEFT_SHIFT: u32 = 0x4000_00e1;
const SCANCODE_LEFT_SHIFT: u32 = 225;
const EVENT_MOUSE_MOTION: u32 = 0x400;
const EVENT_MOUSE_BUTTON_DOWN: u32 = 0x401;
const EVENT_MOUSE_BUTTON_UP: u32 = 0x402;
const EVENT_GAMEPAD_AXIS: u32 = 0x650;
const EVENT_GAMEPAD_BUTTON_DOWN: u32 = 0x651;
const EVENT_GAMEPAD_BUTTON_UP: u32 = 0x652;
const EVENT_GAMEPAD_ADDED: u32 = 0x653;
const EVENT_GAMEPAD_REMOVED: u32 = 0x654;
const WINDOW_SCALE: c_int = 2;
/// How many times 640x480 the surface for menus and dialogs has, with OpenGL.
const OVERLAY_SCALE: c_int = 3;
const WIDTH: c_int = crate::host::GAME_WIDTH as c_int;
const HEIGHT: c_int = crate::host::GAME_HEIGHT as c_int;
/// Longer than a frame at 30 a second, so a game that flips is shown only at its flips.
const NOT_FLIPPING: Duration = Duration::from_millis(50);
/// How often a game that draws to the front buffer without flipping is shown.
const REFRESH: Duration = Duration::from_micros(16_667);
/// The refresh assumed when the display doesn't say, or there's no window.
pub const DEFAULT_REFRESH: Duration = REFRESH;
const MK_LBUTTON: u32 = 1;
const MK_RBUTTON: u32 = 2;
const MK_MBUTTON: u32 = 0x10;
const WM_MBUTTONDOWN: u32 = 0x207;
const WM_MBUTTONUP: u32 = 0x208;
const WM_KEYDOWN: u32 = 0x100;
const WM_KEYUP: u32 = 0x101;
const WM_CHAR: u32 = 0x102;
const WM_MOUSEMOVE: u32 = 0x200;
const WM_LBUTTONDOWN: u32 = 0x201;
const WM_LBUTTONUP: u32 = 0x202;
const WM_RBUTTONDOWN: u32 = 0x204;
const WM_RBUTTONUP: u32 = 0x205;
const BLEND_NONE: u32 = 0;
const BLEND_ALPHA: u32 = 1;
const MESSAGEBOX_ERROR: u32 = 0x10;

/// An SDL_Event is a union of at most 128 bytes.
#[repr(C, align(8))]
pub(crate) struct Event(pub(crate) [u8; 128]);

impl Event {
    pub(crate) fn u32_at(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    pub(crate) fn f32_at(&self, at: usize) -> f32 {
        f32::from_bits(self.u32_at(at))
    }
    fn u64_at(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.0[at..at + 8].try_into().unwrap())
    }
    fn set_u32(&mut self, at: usize, value: u32) {
        self.0[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn set_f32(&mut self, at: usize, value: f32) {
        self.0[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

/// The window drawn with OpenGL, which Glide then draws with too. Pictures
/// reach the window as textures, and the frame counter and the dialog are
/// drawn by SDL into a surface that goes over them.
struct GlScreen {
    gl: &'static Gl,
    cover: Cover,
    /// For pictures that come as pixels: DirectDraw's, or the rasterizer's.
    frame: u32,
    /// The surface's pixels on the card.
    overlay: u32,
    /// 640x480, drawn to through `Video::renderer`.
    surface: Pointer,
    /// The texture last shown, which the dialog dims.
    shown: u32,
    /// Whether the surface went over it.
    overlay_shown: bool,
    /// The overlay's pixels (`Video::hud`) on the card.
    hud_texture: u32,
    /// Whether the overlay goes over the picture.
    hud_shown: bool,
    /// The rows of the picture to fill the window with, top and count, while
    /// a Windows video plays between black bars; `None` shows it all.
    crop: Option<(c_int, c_int)>,
    /// The size of the picture last shown: 640x480, or larger when a mod gave
    /// the game a larger display. The window keeps its shape.
    picture_size: (c_int, c_int),
    part: gl::Part,
    /// How a mod's larger screen is put together from the parts of the texture
    /// shown, each enlarged once, straight to the window's size.
    parts: Option<super::layout::Layout>,
    swap: unsafe extern "C" fn(Pointer) -> bool,
    size: unsafe extern "C" fn(Pointer, *mut c_int, *mut c_int) -> bool,
    size_in_pixels: unsafe extern "C" fn(Pointer, *mut c_int, *mut c_int) -> bool,
    flush: unsafe extern "C" fn(Pointer) -> bool,
}

/// What to put in the window.
enum Picture {
    /// A texture, with the game's top row first.
    Texture(u32),
    /// Pixels: their size, OpenGL format and type.
    Pixels(*const c_void, c_int, c_int, u32, u32),
    /// The same with 16-bit pixels, shown in parts.
    Parts(*const c_void, c_int, c_int, super::layout::Layout),
    /// What was shown last.
    Last,
}

impl GlScreen {
    /// Makes the window's OpenGL context and what drawing to it needs. None,
    /// with the reason printed, if this machine's OpenGL won't do. Software
    /// OpenGL is turned down unless `forced`, since the rasterizer is faster.
    unsafe fn open(library: Pointer, window: Pointer, forced: bool) -> Option<(GlScreen, Pointer, bool)> {
        let create_context: unsafe extern "C" fn(Pointer) -> Pointer = symbol(library, "SDL_GL_CreateContext");
        let destroy_context: unsafe extern "C" fn(Pointer) -> bool = symbol(library, "SDL_GL_DestroyContext");
        let address: unsafe extern "C" fn(*const c_char) -> Pointer = symbol(library, "SDL_GL_GetProcAddress");
        let set_interval: unsafe extern "C" fn(c_int) -> bool = symbol(library, "SDL_GL_SetSwapInterval");
        let create_surface: unsafe extern "C" fn(c_int, c_int, u32) -> Pointer = symbol(library, "SDL_CreateSurface");
        let software_renderer: unsafe extern "C" fn(Pointer) -> Pointer = symbol(library, "SDL_CreateSoftwareRenderer");
        let context = create_context(window);
        // Mesa's llvmpipe can put in its own fault handlers, which only print
        // "Segmentation fault": the runtime's crash report takes them back.
        crate::sys::catch_faults();
        if context.is_null() {
            println!("no OpenGL 3.3 here, so the processor draws");
            return None;
        }
        let made = (|| {
            let gl = Gl::load(address)?;
            let (renderer, version) = (gl.string(gl::RENDERER), gl.string(gl::VERSION));
            let lower = renderer.to_lowercase();
            if !forced && ["llvmpipe", "softpipe", "swrast", "software"].iter().any(|name| lower.contains(name)) {
                println!("OpenGL here is software ({renderer}), so the processor draws");
                return None;
            }
            println!("OpenGL {version} on {renderer}");
            let (cover, part) = match Cover::new(&gl).and_then(|cover| Ok((cover, gl::Part::new(&gl)?))) {
                Ok(programs) => programs,
                Err(problem) => {
                    println!("OpenGL can't be used, so the processor draws: {problem}");
                    return None;
                }
            };
            // The runtime's menus and dialogs are laid out at 640x480 and
            // drawn at OVERLAY_SCALE times that, so their text stays sharp
            // on a large window (see `font`).
            let surface = create_surface(WIDTH * OVERLAY_SCALE, HEIGHT * OVERLAY_SCALE, PIXELFORMAT_RGBA32);
            let renderer = if surface.is_null() { surface } else { software_renderer(surface) };
            if renderer.is_null() {
                return None;
            }
            let set_scale: unsafe extern "C" fn(Pointer, f32, f32) -> bool = symbol(library, "SDL_SetRenderScale");
            set_scale(renderer, OVERLAY_SCALE as f32, OVERLAY_SCALE as f32);
            let (frame, overlay, hud_texture) = (gl.texture(gl::LINEAR), gl.texture(gl::LINEAR), gl.texture(gl::NEAREST));
            let screen = GlScreen {
                gl: Box::leak(Box::new(gl)),
                cover,
                frame,
                overlay,
                surface,
                shown: 0,
                overlay_shown: false,
                hud_texture,
                hud_shown: false,
                crop: None,
                picture_size: (WIDTH, HEIGHT),
                part,
                parts: None,
                swap: symbol(library, "SDL_GL_SwapWindow"),
                size: symbol(library, "SDL_GetWindowSize"),
                size_in_pixels: symbol(library, "SDL_GetWindowSizeInPixels"),
                flush: symbol(library, "SDL_FlushRenderer"),
            };
            Some((screen, renderer))
        })();
        let Some((screen, renderer)) = made else {
            destroy_context(context);
            return None;
        };
        let vsync = if std::env::var_os("RECOMP_NO_VSYNC").is_none() {
            set_interval(1)
        } else {
            set_interval(0);
            false
        };
        Some((screen, renderer, vsync))
    }

    /// Where the picture is in a window of this size: x, y, width and height.
    fn area(&self, window: Pointer, in_pixels: bool) -> (c_int, c_int, c_int, c_int) {
        self.area_for(window, in_pixels, self.picture_size)
    }

    /// Where the runtime's menus and dialogs are, which are laid out at
    /// 640x480 and keep that shape over a wider picture.
    fn overlay_area(&self, window: Pointer, in_pixels: bool) -> (c_int, c_int, c_int, c_int) {
        self.area_for(window, in_pixels, (WIDTH, HEIGHT))
    }

    fn area_for(&self, window: Pointer, in_pixels: bool, shape: (c_int, c_int)) -> (c_int, c_int, c_int, c_int) {
        let (mut width, mut height) = (0, 0);
        unsafe { (if in_pixels { self.size_in_pixels } else { self.size })(window, &mut width, &mut height) };
        gl::letterbox((width, height), shape)
    }
}

type Pointer = *mut c_void;

pub(crate) unsafe fn symbol<T: Copy>(library: Pointer, name: &str) -> T {
    let found = sys::symbol(library, name);
    assert!(!found.is_null(), "this SDL3 has no {name}");
    std::mem::transmute_copy(&found)
}

/// How long a note from `host::show_note` stays on screen.
const NOTE_TIME: std::time::Duration = std::time::Duration::from_secs(3);

pub struct Video {
    window: Pointer,
    /// Draws to the window, or with OpenGL to the surface that goes over the picture.
    renderer: Pointer,
    texture: Pointer,
    /// The size of `texture`, which follows the picture's without OpenGL.
    texture_size: (c_int, c_int),
    destroy_texture: unsafe extern "C" fn(Pointer),
    set_logical: unsafe extern "C" fn(Pointer, c_int, c_int, c_int) -> bool,
    gl: Option<GlScreen>,
    last_present: Instant,
    /// The last frame shown: whether it was Glide's, and its swap or flip count.
    shown_frame: Option<(bool, u64)>,
    stats: bool,
    /// A short line over the game and when it began (`host::show_note`).
    note: Option<(String, Instant)>,
    frame_times: VecDeque<f32>,
    /// The frame counter and notes, drawn by the `recomp-hud` crate.
    hud: Option<recomp_hud::Hud>,
    fullscreen: bool,
    /// A character key just ran a port hotkey, so its text isn't typed too.
    hotkey_typed: bool,
    /// Whether presenting waits for the display's refresh.
    vsync: bool,
    set_swap_interval: unsafe extern "C" fn(c_int) -> bool,
    set_render_vsync: unsafe extern "C" fn(Pointer, c_int) -> bool,
    display_for_window: unsafe extern "C" fn(Pointer) -> u32,
    display_mode: unsafe extern "C" fn(u32) -> *const DisplayMode,
    /// True while the game holds the cursor in place during a drag, so the
    /// pointer follows the mouse's movement rather than its position.
    relative: bool,
    /// Movement below a game pixel, kept for the next event.
    remainder: (f32, f32),
    set_relative: unsafe extern "C" fn(Pointer, bool) -> bool,
    to_window: unsafe extern "C" fn(Pointer, f32, f32, *mut f32, *mut f32) -> bool,
    warp_mouse: unsafe extern "C" fn(Pointer, f32, f32),
    create_texture: unsafe extern "C" fn(Pointer, u32, c_int, c_int, c_int) -> Pointer,
    update_texture: unsafe extern "C" fn(Pointer, *const c_void, *const c_void, c_int) -> bool,
    render_clear: unsafe extern "C" fn(Pointer) -> bool,
    render_texture: unsafe extern "C" fn(Pointer, Pointer, *const c_void, *const c_void) -> bool,
    render_present: unsafe extern "C" fn(Pointer) -> bool,
    poll_event: unsafe extern "C" fn(*mut Event) -> bool,
    convert_coordinates: unsafe extern "C" fn(Pointer, *mut Event) -> bool,
    set_fullscreen: unsafe extern "C" fn(Pointer, bool) -> bool,
    open_gamepad: unsafe extern "C" fn(u32) -> Pointer,
    set_blend: unsafe extern "C" fn(Pointer, u32) -> bool,
    set_color: unsafe extern "C" fn(Pointer, u8, u8, u8, u8) -> bool,
    fill_rect: unsafe extern "C" fn(Pointer, *const f32) -> bool,
    draw_line: unsafe extern "C" fn(Pointer, f32, f32, f32, f32) -> bool,
    debug_text: unsafe extern "C" fn(Pointer, f32, f32, *const c_char) -> bool,
    set_scale: unsafe extern "C" fn(Pointer, f32, f32) -> bool,
    /// The text of menus and dialogs: see `font`. Made when first drawn.
    font_texture: std::cell::Cell<Pointer>,
    texture_color: unsafe extern "C" fn(Pointer, u8, u8, u8) -> bool,
    get_color: unsafe extern "C" fn(Pointer, *mut u8, *mut u8, *mut u8, *mut u8) -> bool,
    texture_blend: unsafe extern "C" fn(Pointer, u32) -> bool,
    texture_scale_mode: unsafe extern "C" fn(Pointer, c_int) -> bool,
    show_cursor: unsafe extern "C" fn() -> bool,
    hide_cursor: unsafe extern "C" fn() -> bool,
}

impl Video {
    /// Opens the window, or returns None if SDL3 isn't there or has no display.
    pub fn open(title: &str, icon: &'static [u8]) -> Option<Video> {
        if std::env::var_os("RECOMP_HEADLESS").is_some() {
            return None;
        }
        unsafe {
            let library = sys::open_sdl();
            if library.is_null() {
                return None;
            }
            let init: unsafe extern "C" fn(u32) -> bool = symbol(library, "SDL_Init");
            let create_window: unsafe extern "C" fn(*const c_char, c_int, c_int, u64) -> Pointer = symbol(library, "SDL_CreateWindow");
            let create_renderer: unsafe extern "C" fn(Pointer, *const c_char) -> Pointer = symbol(library, "SDL_CreateRenderer");
            let set_logical: unsafe extern "C" fn(Pointer, c_int, c_int, c_int) -> bool = symbol(library, "SDL_SetRenderLogicalPresentation");
            let create_texture: unsafe extern "C" fn(Pointer, u32, c_int, c_int, c_int) -> Pointer = symbol(library, "SDL_CreateTexture");
            let hide_cursor: unsafe extern "C" fn() -> bool = symbol(library, "SDL_HideCursor");
            let set_hint: unsafe extern "C" fn(*const c_char, *const c_char) -> bool = symbol(library, "SDL_SetHint");
            for (name, value) in SDL_HINTS {
                set_hint(name.as_ptr(), value.as_ptr());
            }
            if !init(INIT_VIDEO) {
                return None;
            }
            init(INIT_GAMEPAD); // The game runs without one.
            let name = CString::new(title).unwrap();
            // The window is drawn with OpenGL, so that Glide can draw on the
            // graphics card, unless the player chose the processor with
            // `RECOMP_GLIDE=cpu` or OpenGL 3.3 isn't to be had. `gpu` takes
            // software OpenGL too, for tests.
            let choice = std::env::var("RECOMP_GLIDE").unwrap_or_default();
            let mut window = std::ptr::null_mut();
            let mut screen = None;
            // The launcher, or --fullscreen, can ask for fullscreen. The window is made that
            // way: switched afterwards, it shows as a window, off to one side, until the
            // game first reads its events (Incubation; user, 2026-12-04).
            let fullscreen = std::env::var_os("RECOMP_FULLSCREEN").is_some_and(|value| value == "1");
            let flags = WINDOW_RESIZABLE | if fullscreen { WINDOW_FULLSCREEN } else { 0 };
            if choice != "cpu" {
                let set_attribute: unsafe extern "C" fn(c_int, c_int) -> bool = symbol(library, "SDL_GL_SetAttribute");
                let destroy_window: unsafe extern "C" fn(Pointer) = symbol(library, "SDL_DestroyWindow");
                set_attribute(GL_CONTEXT_MAJOR_VERSION, 3);
                set_attribute(GL_CONTEXT_MINOR_VERSION, 3);
                set_attribute(GL_CONTEXT_PROFILE_MASK, GL_CONTEXT_PROFILE_CORE);
                window = create_window(name.as_ptr(), WIDTH * WINDOW_SCALE, HEIGHT * WINDOW_SCALE, flags | WINDOW_OPENGL);
                if !window.is_null() {
                    screen = GlScreen::open(library, window, choice == "gpu");
                    if screen.is_none() {
                        destroy_window(window);
                        window = std::ptr::null_mut();
                    }
                }
            }
            if window.is_null() {
                window = create_window(name.as_ptr(), WIDTH * WINDOW_SCALE, HEIGHT * WINDOW_SCALE, flags);
            }
            if window.is_null() {
                return None;
            }
            if icon.len() == ICON_SIZE as usize * ICON_SIZE as usize * 4 {
                let create_surface: unsafe extern "C" fn(c_int, c_int, u32, *const u8, c_int) -> Pointer = symbol(library, "SDL_CreateSurfaceFrom");
                let set_icon: unsafe extern "C" fn(Pointer, Pointer) -> bool = symbol(library, "SDL_SetWindowIcon");
                let surface = create_surface(ICON_SIZE, ICON_SIZE, PIXELFORMAT_RGBA32, icon.as_ptr(), ICON_SIZE * 4);
                if !surface.is_null() {
                    set_icon(window, surface);
                }
            }
            // Frames are shown at a refresh, so none is torn, and each stays
            // on screen for whole refreshes. `ddraw::wait_for_refresh` paces them.
            let (gl, renderer, texture, vsync) = match screen {
                Some((screen, renderer, vsync)) => (Some(screen), renderer, std::ptr::null_mut(), vsync),
                None => {
                    let renderer = create_renderer(window, std::ptr::null());
                    if renderer.is_null() {
                        return None;
                    }
                    let set_vsync: unsafe extern "C" fn(Pointer, c_int) -> bool = symbol(library, "SDL_SetRenderVSync");
                    let vsync = std::env::var_os("RECOMP_NO_VSYNC").is_none() && set_vsync(renderer, 1);
                    set_logical(renderer, WIDTH, HEIGHT, LOGICAL_LETTERBOX);
                    let texture = create_texture(renderer, PIXELFORMAT_RGB565, TEXTUREACCESS_STREAMING, WIDTH, HEIGHT);
                    (None, renderer, texture, vsync)
                }
            };
            hide_cursor();
            // Windows gives a game the characters the player's keyboard layout types
            // (WM_CHAR), with Shift and dead keys, and text fields such as a save's
            // name take them; SDL gives them only while text input is on.
            let start_text_input: unsafe extern "C" fn(Pointer) -> bool = symbol(library, "SDL_StartTextInput");
            if !start_text_input(window) {
                println!("video: text input couldn't be turned on: typed names get no characters");
            }
            let set_fullscreen: unsafe extern "C" fn(Pointer, bool) -> bool = symbol(library, "SDL_SetWindowFullscreen");
            if fullscreen {
                // Wait until the system has made it so.
                let sync: unsafe extern "C" fn(Pointer) -> bool = symbol(library, "SDL_SyncWindow");
                sync(window);
            }
            let mut video = Video {
                window,
                renderer,
                texture,
                texture_size: (WIDTH, HEIGHT),
                destroy_texture: symbol(library, "SDL_DestroyTexture"),
                set_logical,
                gl,
                last_present: Instant::now(),
                shown_frame: None,
                stats: false,
                note: None,
                frame_times: VecDeque::with_capacity(recomp_hud::FRAMES),
                hud: recomp_hud::Hud::load(library, sys::symbol),
                fullscreen,
                hotkey_typed: false,
                vsync,
                set_swap_interval: symbol(library, "SDL_GL_SetSwapInterval"),
                set_render_vsync: symbol(library, "SDL_SetRenderVSync"),
                display_for_window: symbol(library, "SDL_GetDisplayForWindow"),
                display_mode: symbol(library, "SDL_GetCurrentDisplayMode"),
                relative: false,
                remainder: (0.0, 0.0),
                set_relative: symbol(library, "SDL_SetWindowRelativeMouseMode"),
                to_window: symbol(library, "SDL_RenderCoordinatesToWindow"),
                warp_mouse: symbol(library, "SDL_WarpMouseInWindow"),
                create_texture,
                update_texture: symbol(library, "SDL_UpdateTexture"),
                render_clear: symbol(library, "SDL_RenderClear"),
                render_texture: symbol(library, "SDL_RenderTexture"),
                render_present: symbol(library, "SDL_RenderPresent"),
                poll_event: symbol(library, "SDL_PollEvent"),
                convert_coordinates: symbol(library, "SDL_ConvertEventToRenderCoordinates"),
                set_fullscreen,
                open_gamepad: symbol(library, "SDL_OpenGamepad"),
                set_blend: symbol(library, "SDL_SetRenderDrawBlendMode"),
                set_color: symbol(library, "SDL_SetRenderDrawColor"),
                fill_rect: symbol(library, "SDL_RenderFillRect"),
                draw_line: symbol(library, "SDL_RenderLine"),
                debug_text: symbol(library, "SDL_RenderDebugText"),
                set_scale: symbol(library, "SDL_SetRenderScale"),
                font_texture: std::cell::Cell::new(std::ptr::null_mut()),
                texture_color: symbol(library, "SDL_SetTextureColorMod"),
                get_color: symbol(library, "SDL_GetRenderDrawColor"),
                texture_blend: symbol(library, "SDL_SetTextureBlendMode"),
                texture_scale_mode: symbol(library, "SDL_SetTextureScaleMode"),
                show_cursor: symbol(library, "SDL_ShowCursor"),
                hide_cursor: symbol(library, "SDL_HideCursor"),
            };
            if fullscreen {
                // With OpenGL on Wayland the buffer being drawn to can still have the size the
                // window was made with while the window already reports the screen's: the next
                // swap brings the new one. A first picture shown with that buffer is placed for
                // the screen in the old size and stretched (Incubation's opening logo; user,
                // 2026-12-04). So two black pictures go first.
                for _ in 0..2 {
                    video.present_gl(Picture::Last, false);
                }
            }
            Some(video)
        }
    }
}

/// Frame rate and a graph of recent frames, over the picture: each column is a
/// frame, as tall as it took. The lines mark 60 and 30 frames a second.
/// The start of SDL_DisplayMode, up to the refresh rate.
#[repr(C)]
pub struct DisplayMode {
    display: u32,
    format: u32,
    width: c_int,
    height: c_int,
    pixel_density: f32,
    refresh_rate: f32,
}

impl Video {
    /// How long the display's refresh takes, where the window is now.
    pub fn refresh(&self) -> Duration {
        const SLOWEST: f32 = 24.0;
        let mode = unsafe { (self.display_mode)((self.display_for_window)(self.window)) };
        match unsafe { mode.as_ref() } {
            Some(mode) if mode.refresh_rate >= SLOWEST => Duration::from_secs_f32(1.0 / mode.refresh_rate),
            _ => DEFAULT_REFRESH,
        }
    }

    pub fn vsync(&self) -> bool {
        self.vsync
    }

    /// Turns waiting for the display's refresh on or off while the game runs.
    /// Returns whether it's on now: a driver can refuse either.
    fn set_vsync(&mut self, wanted: bool) -> bool {
        let done = unsafe {
            match self.gl {
                Some(_) => (self.set_swap_interval)(wanted as c_int),
                None => (self.set_render_vsync)(self.renderer, wanted as c_int),
            }
        };
        if done {
            self.vsync = wanted;
        }
        self.vsync
    }

    /// OpenGL, when the window is drawn with it.
    pub fn gl(&self) -> Option<&'static Gl> {
        self.gl.as_ref().map(|screen| screen.gl)
    }

    /// Turns a mouse event's window position into the game's.
    fn convert(&self, event: &mut Event) {
        self.convert_in(event, false);
    }

    /// The same for the runtime's menus and dialogs, laid out at 640x480.
    fn convert_overlay(&self, event: &mut Event) {
        self.convert_in(event, true);
    }

    fn convert_in(&self, event: &mut Event, overlay: bool) {
        let Some(screen) = self.gl.as_ref() else {
            unsafe { (self.convert_coordinates)(self.renderer, event) };
            return;
        };
        let kind = event.u32_at(0);
        if !matches!(kind, EVENT_MOUSE_MOTION | EVENT_MOUSE_BUTTON_DOWN | EVENT_MOUSE_BUTTON_UP) {
            return;
        }
        let (shape, (x, y, width, height)) = if overlay {
            ((WIDTH, HEIGHT), screen.overlay_area(self.window, false))
        } else {
            (screen.picture_size, screen.area(self.window, false))
        };
        let (across, down) = (shape.0 as f32 / width as f32, shape.1 as f32 / height as f32);
        event.set_f32(28, (event.f32_at(28) - x as f32) * across);
        event.set_f32(32, (event.f32_at(32) - y as f32) * down);
        if kind == EVENT_MOUSE_MOTION {
            event.set_f32(36, event.f32_at(36) * across);
            event.set_f32(40, event.f32_at(40) * down);
        }
    }

    /// Where a game position is in the window.
    fn game_to_window(&self, x: f32, y: f32) -> (f32, f32) {
        let Some(screen) = self.gl.as_ref() else {
            let (mut window_x, mut window_y) = (0.0, 0.0);
            unsafe { (self.to_window)(self.renderer, x, y, &mut window_x, &mut window_y) };
            return (window_x, window_y);
        };
        let (left, top, width, height) = screen.area(self.window, false);
        let (shape_width, shape_height) = screen.picture_size;
        (left as f32 + x * width as f32 / shape_width as f32, top as f32 + y * height as f32 / shape_height as f32)
    }

    /// Empties the surface that goes over the picture, for new drawing.
    fn clear_overlay(&self) {
        unsafe {
            (self.set_color)(self.renderer, 0, 0, 0, 0);
            (self.render_clear)(self.renderer);
        }
    }

    /// Puts a picture in the window with OpenGL, as large as fits, and over
    /// it what was drawn to the surface since `clear_overlay`.
    fn present_gl(&mut self, picture: Picture, overlay: bool) {
        self.draw_gl(picture, overlay);
        if let Some(screen) = self.gl.as_ref() {
            unsafe { (screen.swap)(self.window) };
        }
    }

    /// What the window shows, as RGB with the top row first, for a script's
    /// `window` step. Only with OpenGL: it's drawn again and read back.
    pub fn window_picture(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let overlay = self.gl.as_ref()?.overlay_shown;
        self.draw_gl(Picture::Last, overlay);
        let screen = self.gl.as_ref()?;
        let (mut width, mut height) = (0, 0);
        let mut pixels;
        unsafe {
            (screen.size_in_pixels)(self.window, &mut width, &mut height);
            pixels = vec![0u8; (width * height * 3) as usize];
            (screen.gl.pixel_store)(gl::PACK_ALIGNMENT, 1);
            (screen.gl.read_pixels)(0, 0, width, height, gl::RGB, gl::UNSIGNED_BYTE, pixels.as_mut_ptr() as *mut c_void);
        }
        // The window's rows come bottom first.
        let rows: Vec<u8> = pixels.chunks((width * 3) as usize).rev().flatten().copied().collect();
        Some((width as u32, height as u32, rows))
    }

    fn draw_gl(&mut self, picture: Picture, overlay: bool) {
        let Some(screen) = self.gl.as_mut() else { return };
        let gl = screen.gl;
        screen.overlay_shown = overlay;
        unsafe {
            match picture {
                Picture::Texture(texture) => {
                    screen.shown = texture;
                    screen.picture_size = (WIDTH, HEIGHT);
                    screen.parts = None;
                }
                Picture::Pixels(pixels, width, height, format, kind) => {
                    (gl.bind_texture)(gl::TEXTURE_2D, screen.frame);
                    (gl.tex_image)(gl::TEXTURE_2D, 0, gl::RGB8 as i32, width, height, 0, format, kind, pixels);
                    screen.shown = screen.frame;
                    screen.picture_size = (width, height);
                    screen.parts = None;
                }
                Picture::Parts(pixels, width, height, layout) => {
                    (gl.bind_texture)(gl::TEXTURE_2D, screen.frame);
                    (gl.tex_image)(gl::TEXTURE_2D, 0, gl::RGB8 as i32, width, height, 0, gl::RGB, gl::UNSIGNED_SHORT_5_6_5, pixels);
                    screen.shown = screen.frame;
                    screen.picture_size = (layout.size.0 as c_int, layout.size.1 as c_int);
                    screen.parts = Some(layout);
                }
                Picture::Last => {}
            }
            let (mut width, mut height) = (0, 0);
            (screen.size_in_pixels)(self.window, &mut width, &mut height);
            let window_height = height;
            (gl.bind_framebuffer)(gl::FRAMEBUFFER, 0);
            (gl.viewport)(0, 0, width, height);
            (gl.disable)(gl::SCISSOR_TEST);
            (gl.disable)(gl::BLEND);
            (gl.color_mask)(1, 1, 1, 1);
            (gl.clear_color)(0.0, 0.0, 0.0, 1.0);
            (gl.clear)(gl::COLOR_BUFFER_BIT);
            let (x, y, width, height) = screen.area(self.window, true);
            // No bars, or all black so far: the whole picture.
            let crop = screen.crop.filter(|&(top, rows)| top > 0 && rows > 0);
            if let (Some((top, rows)), true) = (crop, screen.shown != 0) {
                // Only these rows, as large as fits with their own shape: the
                // whole picture is drawn larger, and cut to them.
                let (fit_x, fit_y, fit_width, fit_height) = gl::letterbox((width + 2 * x, height + 2 * y), (WIDTH, rows));
                let full_height = fit_height * HEIGHT / rows;
                let below = (HEIGHT - top - rows) * fit_height / rows;
                (gl.viewport)(fit_x, fit_y - below, fit_width, full_height);
                (gl.enable)(gl::SCISSOR_TEST);
                (gl.scissor)(fit_x, fit_y, fit_width, fit_height);
                screen.cover.draw(gl, screen.shown, true, false);
                (gl.disable)(gl::SCISSOR_TEST);
            }
            (gl.viewport)(x, y, width, height);
            if let Some(layout) = screen.parts.as_ref().filter(|_| screen.shown != 0) {
                // The first part lies on top, so it's drawn last.
                for piece in layout.pieces.iter().rev() {
                    let (left, top, part_width, part_height) = layout.in_window(&piece.to, (x, y, width, height));
                    let from = [piece.from.x as f32, piece.from.y as f32, piece.from.width as f32, piece.from.height as f32];
                    // OpenGL counts the window's rows from the bottom.
                    screen.part.draw(gl, screen.cover.array, screen.shown, from, (left, window_height - top - part_height, part_width, part_height));
                }
            } else if screen.shown != 0 && crop.is_none() {
                screen.cover.draw(gl, screen.shown, true, false);
            }
            if overlay {
                // Menus and dialogs keep the 640x480 shape over a wider picture.
                let (x, y, width, height) = screen.overlay_area(self.window, true);
                (gl.viewport)(x, y, width, height);
                (screen.flush)(self.renderer);
                let pixels = *((screen.surface as *const u8).add(SURFACE_PIXELS) as *const *const c_void);
                (gl.bind_texture)(gl::TEXTURE_2D, screen.overlay);
                (gl.tex_image)(gl::TEXTURE_2D, 0, gl::RGBA8 as i32, WIDTH * OVERLAY_SCALE, HEIGHT * OVERLAY_SCALE, 0, gl::RGBA, gl::UNSIGNED_BYTE, pixels);
                // SDL blended onto nothing, so the colours are already
                // multiplied by their alpha.
                (gl.enable)(gl::BLEND);
                (gl.blend_func)(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
                screen.cover.draw(gl, screen.overlay, true, false);
                (gl.disable)(gl::BLEND);
            }
            if let Some(pixels) = self.hud.as_ref().filter(|_| screen.hud_shown).and_then(|hud| hud.pixels()) {
                // Its own corner of the window, at the window's resolution.
                (gl.viewport)(0, window_height - pixels.height, pixels.width, pixels.height);
                (gl.bind_texture)(gl::TEXTURE_2D, screen.hud_texture);
                (gl.tex_image)(gl::TEXTURE_2D, 0, gl::RGBA8 as i32, pixels.width, pixels.height, 0, gl::RGBA, gl::UNSIGNED_BYTE, pixels.data);
                (gl.enable)(gl::BLEND);
                (gl.blend_func)(gl::ONE, gl::ONE_MINUS_SRC_ALPHA);
                screen.cover.draw(gl, screen.hud_texture, true, false);
                (gl.disable)(gl::BLEND);
            }
        }
    }

    /// When the last frame was put on screen.
    pub fn last_present(&self) -> Instant {
        self.last_present
    }

    pub fn record_frame(&mut self, milliseconds: f32) {
        recomp_hud::record_frame(&mut self.frame_times, milliseconds);
    }

    /// Shows a line for `NOTE_TIME`, as `host::show_note` asks.
    pub fn show_note(&mut self, text: &str) {
        self.note = Some((text.to_string(), Instant::now()));
    }

    /// Whether a note is still to be shown.
    fn note_showing(&self) -> bool {
        self.note.as_ref().is_some_and(|(_, since)| since.elapsed() < NOTE_TIME)
    }

    /// Draws the frame counter, when it's on, and the note, on `renderer`
    /// with `scale` pixels to a unit.
    fn draw_hud(&self, renderer: Pointer, scale: f32) {
        let Some(hud) = self.hud.as_ref() else { return };
        let note = self.note.as_ref().filter(|_| self.note_showing()).map(|(text, _)| text.as_str());
        hud.draw(renderer, scale, self.stats.then_some(&self.frame_times), note);
    }

    /// Makes the overlay's surface for this window's height and empties it,
    /// and gives its renderer and the pixels a unit. None without OpenGL (the
    /// window's own renderer draws the overlay then, a unit a pixel of the
    /// game's 640x480 picture) or if SDL won't make it.
    fn hud_for_gl(&mut self) -> Option<(Pointer, f32)> {
        let screen = self.gl.as_ref()?;
        let (mut width, mut height) = (0, 0);
        unsafe { (screen.size_in_pixels)(self.window, &mut width, &mut height) };
        let fit = self.hud.as_mut()?.fit(height)?;
        if fit.made {
            println!("overlay drawn at the window's resolution: {} pixels a unit, window {width}x{height}", fit.scale);
        }
        self.hud.as_ref()?.clear(fit.renderer);
        Some((fit.renderer, fit.scale))
    }
}

/// The game's `SetCursorPos`. Games that scroll or turn on a drag put the cursor
/// back each frame and read how far it went. Only the game's pointer moves, so
/// the next mouse event would report the real cursor, still far away, and the
/// view would jump. While a button is held, the pointer follows the mouse's
/// movement instead.
pub fn set_cursor(cpu: &mut Cpu, x: u32, y: u32) {
    let old = cpu.host.pointer;
    let (width, height) = crate::host::ddraw::picture_size(cpu);
    let new = (x.min(width - 1), y.min(height - 1));
    cpu.host.pointer = new;
    // DirectInput reports the mouse's own movement, never a jump made by
    // `SetCursorPos`: Z centres the cursor on a right press, and counting
    // that jump as movement scrolled the view on every right click, which
    // then never counted as a click (deselect).
    if let Some(seen) = cpu.host.input.seen.as_mut() {
        seen.0 = seen.0.wrapping_add(new.0).wrapping_sub(old.0);
        seen.1 = seen.1.wrapping_add(new.1).wrapping_sub(old.1);
    }
    let held = cpu.host.real_mouse.buttons;
    if let Some(video) = cpu.host.video.as_mut() {
        if held != 0 && !video.relative {
            video.relative = true;
            video.remainder = (0.0, 0.0);
            unsafe { (video.set_relative)(video.window, true) };
        }
    }
}

/// Shows or hides the frame counter.
pub fn toggle_stats(cpu: &mut Cpu) {
    if let Some(video) = cpu.host.video.as_mut() {
        video.stats = !video.stats;
    }
}

impl Video {
    /// Replaces the 640x480 texture with one for Glide's larger picture.
    pub fn use_glide_size(&mut self, width: usize, height: usize) {
        unsafe {
            let texture = (self.create_texture)(self.renderer, PIXELFORMAT_XRGB8888, TEXTUREACCESS_STREAMING, width as c_int, height as c_int);
            if !texture.is_null() {
                self.texture = texture;
            }
        }
    }
}

/// Shows an error to the player, in a box if SDL3 can, and always on the console.
pub fn show_error(title: &str, text: &str) {
    eprintln!("{text}");
    unsafe {
        let library = sys::open_sdl();
        if library.is_null() {
            return;
        }
        let show: unsafe extern "C" fn(u32, *const c_char, *const c_char, Pointer) -> bool = symbol(library, "SDL_ShowSimpleMessageBox");
        let (title, text) = (CString::new(title).unwrap(), CString::new(text).unwrap());
        show(MESSAGEBOX_ERROR, title.as_ptr(), text.as_ptr(), std::ptr::null_mut());
    }
}

/// Asks the player a yes or no question over the game's window, for mods,
/// with the mouse, keys or a controller. See `dialog`. With no window, as in
/// scripted runs, the answer is the script's, yes unless an `answer:no` step
/// said otherwise.
pub fn ask(cpu: &mut Cpu, title: &str, text: &str, yes: &str, no: &str) -> bool {
    if cpu.host.video.is_none() || cpu.host.script.scripted {
        println!("question: {title} {}", if cpu.host.script.answer { yes } else { no });
        // A scripted run with a display shows the question once, so that a
        // `window` step can photograph it, and doesn't wait for an answer.
        if cpu.host.video.is_some() {
            dialog::show_once(cpu, title, text, yes, no);
        }
        return cpu.host.script.answer;
    }
    dialog::run(cpu, title, text, yes, no)
}

/// Shows a game's menu over its window and returns the command the player
/// picked, or `None` when they closed it. See `menu`. With no window there is
/// nothing to show. A scripted run with a display shows it once, for a picture,
/// and picks nothing: its `command` steps do that.
pub fn show_menu(cpu: &mut Cpu, title: &str, items: &[menu::Item]) -> Option<u32> {
    if cpu.host.video.is_none() {
        return None;
    }
    if cpu.host.script.scripted {
        menu::show_once(cpu, title, items);
        return None;
    }
    menu::run(cpu, title, items)
}

/// Windows virtual-key codes for the SDL keys the game cares about.
fn virtual_key(key: u32) -> Option<u32> {
    const SCANCODE_MASK: u32 = 0x4000_0000;
    Some(match key {
        97..=122 => key - 32,
        48..=57 | 13 | 27 | 8 | 9 | 32 => key,
        0x4000_004f => 0x27, // Right.
        0x4000_0050 => 0x25, // Left.
        0x4000_0051 => 0x28, // Down.
        0x4000_0052 => 0x26, // Up.
        0x4000_004a => 0x24, // Home.
        0x4000_004d => 0x23, // End.
        0x4000_004b => 0x21, // Page up.
        0x4000_004e => 0x22, // Page down.
        0x4000_0049 => 0x2d, // Insert.
        127 => 0x2e,         // Delete.
        0x4000_00e0 | 0x4000_00e4 => 0x11, // Ctrl.
        0x4000_00e1 | 0x4000_00e5 => 0x10, // Shift.
        0x4000_00e2 | 0x4000_00e6 => 0x12, // Alt.
        _ if key & SCANCODE_MASK != 0 && (0x3a..=0x45).contains(&(key & 0xff)) => 0x70 + (key & 0xff) - 0x3a,
        _ => return None,
    })
}

/// How far, in window pixels of relative movement, the mouse must move with a
/// button down before it counts as a drag.
const CLICK_SLOP: f32 = 4.0;

/// What the real mouse is doing.
#[derive(Default)]
pub struct RealMouse {
    /// Buttons held, as SDL numbers them, one bit each.
    buttons: u32,
    /// Movement since a button went down, held back until it passes `CLICK_SLOP`.
    press_travel: Option<(f32, f32)>,
}

/// Windows' MK_ flags for the SDL buttons held (bit N for button N).
fn mouse_keys(buttons: u32) -> u32 {
    let mut keys = 0;
    for (button, flag) in [(1, MK_LBUTTON), (2, MK_MBUTTON), (3, MK_RBUTTON)] {
        if buttons & (1 << button) != 0 {
            keys |= flag;
        }
    }
    keys
}

/// The mouse buttons every mouse message reports as held, as Windows does: the
/// mouse's own and the ones the controller is clicking with.
pub fn held_keys(cpu: &Cpu) -> u32 {
    mouse_keys(cpu.host.real_mouse.buttons) | cpu.host.pad.held_buttons()
}

/// For the script steps: a mouse event as SDL would deliver it, through the
/// same code as a real one. `button` 1-3 presses or releases that button; 0
/// moves the pointer by (dx, dy) window pixels.
pub(crate) fn script_mouse(cpu: &mut Cpu, button: u8, down: bool, dx: f32, dy: f32) {
    let mut event = Event([0; 128]);
    let kind = if button == 0 {
        EVENT_MOUSE_MOTION
    } else if down {
        EVENT_MOUSE_BUTTON_DOWN
    } else {
        EVENT_MOUSE_BUTTON_UP
    };
    event.0[0..4].copy_from_slice(&kind.to_le_bytes());
    event.0[24] = button;
    event.set_f32(36, dx);
    event.set_f32(40, dy);
    handle_event(cpu, &event);
}

/// For the script's `keyboard:TEXT` step: each character typed on a US keyboard as
/// SDL delivers it (Shift down if needed, the key down, its text, the key up),
/// through the same code as a player's. `~` stands for a space, which ends a step.
/// Needs no window: the events go straight to `handle_event`.
pub(crate) fn script_typing(cpu: &mut Cpu, text: &str) {
    for character in text.chars().map(|c| if c == '~' { ' ' } else { c }) {
        let Some((scancode, key, shift)) = us_key(character) else {
            println!("keyboard step: no US key types {character:?}, skipped");
            continue;
        };
        let key_event = |cpu: &mut Cpu, kind: u32, scancode: u32, key: u32| {
            let mut event = Event([0; 128]);
            event.set_u32(0, kind);
            event.set_u32(24, scancode);
            event.set_u32(28, key);
            event.0[36] = (kind == EVENT_KEY_DOWN) as u8;
            handle_event(cpu, &event);
        };
        if shift {
            key_event(cpu, EVENT_KEY_DOWN, SCANCODE_LEFT_SHIFT, KEY_LEFT_SHIFT);
        }
        key_event(cpu, EVENT_KEY_DOWN, scancode, key);
        let typed = CString::new(character.to_string()).unwrap();
        let mut event = Event([0; 128]);
        event.set_u32(0, EVENT_TEXT_INPUT);
        event.0[24..32].copy_from_slice(&(typed.as_ptr() as usize as u64).to_le_bytes());
        handle_event(cpu, &event);
        key_event(cpu, EVENT_KEY_UP, scancode, key);
        if shift {
            key_event(cpu, EVENT_KEY_UP, SCANCODE_LEFT_SHIFT, KEY_LEFT_SHIFT);
        }
    }
}

/// The SDL scancode and keycode of the key that types `character` on a US
/// keyboard, and whether Shift goes with it.
fn us_key(character: char) -> Option<(u32, u32, bool)> {
    Some(match character {
        'a'..='z' => (4 + character as u32 - 'a' as u32, character as u32, false),
        'A'..='Z' => (4 + character as u32 - 'A' as u32, character.to_ascii_lowercase() as u32, true),
        '1'..='9' => (30 + character as u32 - '1' as u32, character as u32, false),
        '0' => (39, '0' as u32, false),
        ' ' => (44, ' ' as u32, false),
        '-' => (45, '-' as u32, false),
        '_' => (45, '-' as u32, true),
        '=' => (46, '=' as u32, false),
        ',' => (54, ',' as u32, false),
        '.' => (55, '.' as u32, false),
        '!' => (30, '1' as u32, true),
        _ => return None,
    })
}

/// The character code Windows would give the game for `character` in WM_CHAR: the
/// game's code page is Windows-1252 (English, German, French), the same as Unicode up
/// to 0xff except for 0x80-0x9f. None for anything else. What the game then takes is
/// its own business.
fn windows_character(character: char) -> Option<u32> {
    const HIGH: [(char, u32); 27] = [
        ('€', 0x80), ('‚', 0x82), ('ƒ', 0x83), ('„', 0x84), ('…', 0x85), ('†', 0x86), ('‡', 0x87),
        ('ˆ', 0x88), ('‰', 0x89), ('Š', 0x8a), ('‹', 0x8b), ('Œ', 0x8c), ('Ž', 0x8e), ('‘', 0x91),
        ('’', 0x92), ('“', 0x93), ('”', 0x94), ('•', 0x95), ('–', 0x96), ('—', 0x97), ('˜', 0x98),
        ('™', 0x99), ('š', 0x9a), ('›', 0x9b), ('œ', 0x9c), ('ž', 0x9e), ('Ÿ', 0x9f),
    ];
    let code = character as u32;
    match code {
        0x20..=0x7e | 0xa0..=0xff => Some(code),
        _ => HIGH.iter().find(|(c, _)| *c == character).map(|(_, code)| *code),
    }
}

pub(crate) fn handle_event(cpu: &mut Cpu, event: &Event) {
    match event.u32_at(0) {
        EVENT_QUIT => std::process::exit(0),
        EVENT_MOUSE_MOTION => {
            // The pointer follows the mouse's movement. A script's `mousemove`
            // runs without a window too.
            let (mut dx, mut dy) = (event.f32_at(36), event.f32_at(40));
            if let Some(video) = cpu.host.video.as_mut() {
                if !video.relative {
                    // The game has the mouse to itself, as in DOSBox with
                    // `autolock` (and as the fullscreen Windows original did):
                    // the window holds on to it, so the pointer can't leave the
                    // picture into the letterbox bars, where the game's pointer
                    // would stay at the edge until the cursor came back. Menus
                    // and dialogs drawn by the runtime release it while they
                    // are open.
                    video.relative = true;
                    video.remainder = (0.0, 0.0);
                    unsafe { (video.set_relative)(video.window, true) };
                }
            }
            // A click is not a drag: Z deselects on a right click but scrolls
            // on a right drag, and in its missions one pixel of travel is
            // already a drag. A hand on a mouse twitches a pixel or two while
            // clicking, which a DOS mouse never counted, so movement with a
            // button down waits until it is a real move.
            if let Some(travel) = cpu.host.real_mouse.press_travel.as_mut() {
                travel.0 += dx;
                travel.1 += dy;
                if travel.0.abs().max(travel.1.abs()) < CLICK_SLOP {
                    return;
                }
                (dx, dy) = *travel;
                cpu.host.real_mouse.press_travel = None;
            }
            if let Some(video) = cpu.host.video.as_mut() {
                // What's short of a game pixel is kept for the next event.
                (dx, dy) = (dx + video.remainder.0, dy + video.remainder.1);
                video.remainder = (dx.fract(), dy.fract());
            }
            let (x, y) = cpu.host.pointer;
            let (width, height) = crate::host::ddraw::picture_size(cpu);
            let (x, y) = ((x as f32 + dx.trunc()).clamp(0.0, (width - 1) as f32) as u32, (y as f32 + dy.trunc()).clamp(0.0, (height - 1) as f32) as u32);
            cpu.host.pointer = (x, y);
            let held = held_keys(cpu);
            cpu.host.post((WM_MOUSEMOVE, held, x | (y << 16)));
        }
        kind @ (EVENT_MOUSE_BUTTON_DOWN | EVENT_MOUSE_BUTTON_UP) => {
            let down = kind == EVENT_MOUSE_BUTTON_DOWN;
            cpu.host.alt_alone &= !down;
            let (x, y) = cpu.host.pointer;
            let bit = 1u32 << (event.0[24] & 31);
            let mouse = &mut cpu.host.real_mouse;
            mouse.buttons = if down { mouse.buttons | bit } else { mouse.buttons & !bit };
            mouse.press_travel = down.then_some((0.0, 0.0));
            let (position, held) = (x | (y << 16), held_keys(cpu));
            // Z reads three buttons, and nothing of a wheel or side buttons.
            match event.0[24] {
                1 => cpu.host.post((if down { WM_LBUTTONDOWN } else { WM_LBUTTONUP }, held, position)),
                2 => cpu.host.post((if down { WM_MBUTTONDOWN } else { WM_MBUTTONUP }, held, position)),
                3 => cpu.host.post((if down { WM_RBUTTONDOWN } else { WM_RBUTTONUP }, held, position)),
                _ => {}
            }
        }
        EVENT_GAMEPAD_ADDED => {
            if let Some(video) = cpu.host.video.as_ref() {
                unsafe { (video.open_gamepad)(event.u32_at(16)) };
            }
        }
        EVENT_GAMEPAD_REMOVED => cpu.host.pad.sticks = [[0.0; 2]; 2],
        EVENT_GAMEPAD_AXIS => {
            let value = i16::from_le_bytes([event.0[24], event.0[25]]);
            gamepad::set_axis(cpu, event.0[20], value as f32 / i16::MAX as f32);
        }
        kind @ (EVENT_GAMEPAD_BUTTON_DOWN | EVENT_GAMEPAD_BUTTON_UP) => {
            let down = kind == EVENT_GAMEPAD_BUTTON_DOWN;
            let hotkey = crate::host::hotkeys::action(crate::host::hotkeys::pad(event.0[20]));
            pad_button(cpu, hotkey, event.0[20], down);
        }
        kind @ (EVENT_KEY_DOWN | EVENT_KEY_UP) => {
            let key = event.u32_at(28);
            let down = kind == EVENT_KEY_DOWN;
            // A tap of Alt on its own opens the game's menu, as on Windows.
            // Alt with anything else, such as Alt+Tab, doesn't.
            const KEY_LEFT_ALT: u32 = 0x4000_00e2;
            const KEY_RIGHT_ALT: u32 = 0x4000_00e6;
            if key == KEY_LEFT_ALT || key == KEY_RIGHT_ALT {
                if down && event.0[37] == 0 {
                    cpu.host.alt_alone = true;
                } else if !down && std::mem::take(&mut cpu.host.alt_alone) {
                    cpu.host.menu_wanted = true;
                }
            } else if down {
                cpu.host.alt_alone = false;
            }
            // The port's own keys, as the launcher's "Hotkeys..." page set them.
            if run_hotkey(cpu, crate::host::hotkeys::action(key), down) {
                if down && (32..127).contains(&key) {
                    if let Some(video) = cpu.host.video.as_mut() {
                        video.hotkey_typed = true;
                    }
                }
                return;
            }
            cpu.host.input.key(event.u32_at(24), down);
            // A DOS program reads the keyboard itself, from its interrupt, Shift included.
            if cpu.host.timers.dos && event.0[37] == 0 {
                if let Some(code) = super::dinput::code_of_scancode(event.u32_at(24)) {
                    super::pc::key(cpu, code, down);
                }
            }
            if let Some(code) = virtual_key(key) {
                cpu.host.post((if down { WM_KEYDOWN } else { WM_KEYUP }, code, 0));
            }
            // Windows sends a character for Enter, Backspace, Tab and Escape too, and
            // text fields such as a save's name wait for it. Other characters come as
            // text (EVENT_TEXT_INPUT), in the player's keyboard layout: SDL's keycode
            // knows no Shift, and keys like "-" have no virtual key here (the shared
            // runtime's fix of 2026-12-15, Drakan's of 2026-12-12).
            if down && matches!(key, 8 | 9 | 13 | 27) {
                cpu.host.post((WM_CHAR, key, 0));
            }
        }
        EVENT_TEXT_INPUT => {
            if let Some(video) = cpu.host.video.as_mut() {
                if std::mem::take(&mut video.hotkey_typed) {
                    return;
                }
            }
            let text = event.u64_at(24) as usize as *const c_char;
            if text.is_null() {
                return;
            }
            let text = unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy();
            for character in text.chars() {
                match windows_character(character) {
                    Some(code) => cpu.host.post((WM_CHAR, code, 0)),
                    None => println!("keyboard: {character:?} has no character in the game's code page, not typed"),
                }
            }
        }
        _ => {}
    }
}

/// Turns waiting for the display's refresh on or off, says which, and keeps the
/// choice for the next start. Scripted runs don't keep it, so one test run can't
/// change the next.
fn toggle_vsync(cpu: &mut Cpu) {
    use crate::host::hotkeys;
    let Some(video) = cpu.host.video.as_mut() else { return };
    let wanted = !video.vsync;
    let on = video.set_vsync(wanted);
    if on != wanted {
        crate::host::show_note(cpu, "VSync can't be changed here");
        return;
    }
    if !cpu.host.script.scripted {
        crate::host::launcher::save_setting(cpu.host.title, "vsync", if on { "1" } else { "0" });
    }
    let key = hotkeys::display_name(hotkeys::key(hotkeys::VSYNC));
    crate::host::show_note(cpu, &format!("VSync {} ({key})", if on { "on" } else { "off" }));
}

/// A script's `hotkey:NAME` step: does what pressing that hotkey's key does.
pub fn script_hotkey(cpu: &mut Cpu, name: &str) {
    use crate::host::hotkeys;
    let Some(index) = hotkeys::HOTKEYS.iter().position(|hotkey| hotkey.name == name) else {
        println!("no hotkey {name}");
        return;
    };
    println!("hotkey {name}");
    run_hotkey(cpu, hotkeys::action(hotkeys::key(index)), true);
}

/// A controller button: one the player made a hotkey does that and doesn't reach the game.
fn pad_button(cpu: &mut Cpu, hotkey: Option<usize>, button: u8, down: bool) {
    if !run_hotkey(cpu, hotkey, down) {
        gamepad::set_button(cpu, button, down);
    }
}

/// Does what a hotkey (a key or controller button the launcher's "Hotkeys..." page set)
/// stands for, on its press. True when it was one, so the game doesn't get it.
fn run_hotkey(cpu: &mut Cpu, hotkey: Option<usize>, down: bool) -> bool {
    use crate::host::hotkeys;
    let Some(hotkey) = hotkey else { return false };
    if !down {
        return true;
    }
    match hotkey {
        hotkeys::STATS => toggle_stats(cpu),
        hotkeys::VSYNC => toggle_vsync(cpu),
        hotkeys::FULLSCREEN => {
            if let Some(video) = cpu.host.video.as_mut() {
                video.fullscreen = !video.fullscreen;
                unsafe { (video.set_fullscreen)(video.window, video.fullscreen) };
            }
        }
        _ => {}
    }
    true
}

/// Keeps which keys and buttons are held, for scrolling. Every loop that takes the
/// window's events calls it, the menu's and the dialogs' too, so that a key let go
/// while one is open doesn't go on scrolling. One made a hotkey doesn't scroll.
pub(crate) fn note_held(cpu: &mut Cpu, event: &Event) {
    use crate::host::hotkeys;
    match event.u32_at(0) {
        kind @ (EVENT_KEY_DOWN | EVENT_KEY_UP) => {
            let down = kind == EVENT_KEY_DOWN && hotkeys::action(event.u32_at(28)).is_none();
            cpu.host.scroll.key(event.u32_at(24), down);
        }
        kind @ (EVENT_GAMEPAD_BUTTON_DOWN | EVENT_GAMEPAD_BUTTON_UP) => {
            let button = event.0[20];
            let down = kind == EVENT_GAMEPAD_BUTTON_DOWN && hotkeys::action(hotkeys::pad(button)).is_none();
            cpu.host.scroll.button(button, down);
        }
        EVENT_GAMEPAD_REMOVED => cpu.host.scroll.controller_removed(),
        _ => {}
    }
}

/// Reads input and shows the current frame, at most once per display refresh.
pub fn pump(cpu: &mut Cpu) {
    let Some(mut video) = cpu.host.video.take() else { return };
    let mut event = Event([0; 128]);
    while unsafe { (video.poll_event)(&mut event) } {
        video.convert(&mut event);
        note_held(cpu, &event);
        cpu.host.video = Some(video);
        handle_event(cpu, &event);
        video = cpu.host.video.take().unwrap();
    }
    // Show every new frame: a Glide swap or a DirectDraw Flip. Waiting a full
    // refresh since the last present instead skipped every other Flip, since
    // presents run a little after the flips, so 60 game frames showed as 30.
    // Glide only changes at a swap, so showing it again would only cost time.
    // A screen drawn straight to the front buffer never flips, so DirectDraw is
    // still shown once a refresh when the game hasn't flipped for a while, as
    // Incubation's menus do with the software renderer. Those refreshes are its
    // frames for the counter, since no Flip times them.
    let glide = cpu.host.glide.as_ref().map(|glide| glide.updates);
    let frame = (glide.is_some(), glide.unwrap_or(cpu.host.draw.frames));
    let new_frame = Some(frame) != video.shown_frame;
    let since_present = video.last_present.elapsed();
    let not_flipping = glide.is_none() && cpu.host.draw.last_flip.elapsed() >= NOT_FLIPPING && since_present >= REFRESH;
    if not_flipping && !new_frame {
        video.record_frame(since_present.as_secs_f32() * 1000.0);
    }
    if new_frame || not_flipping {
        video.shown_frame = Some(frame);
        if video.gl.is_some() {
            // With OpenGL the picture is a texture already when the card
            // drew it, and otherwise its pixels become one.
            let from_card = crate::host::glide::front_texture(cpu).map(Picture::Texture);
            let from_processor = crate::host::glide::front(cpu)
                .map(|(width, height, pixels)| Picture::Pixels(pixels.as_ptr() as *const c_void, width as c_int, height as c_int, gl::BGRA, gl::UNSIGNED_BYTE));
            let picture = from_card.or(from_processor).or_else(|| {
                if let Some((pixels, width, height, layout)) = crate::host::ddraw::parts_for_window(cpu) {
                    return Some(Picture::Parts(pixels as *const c_void, width as c_int, height as c_int, layout));
                }
                let (pixels, width, height) = crate::host::ddraw::frame_for_window(cpu)?;
                Some(Picture::Pixels(pixels as *const c_void, width as c_int, height as c_int, gl::RGB, gl::UNSIGNED_SHORT_5_6_5))
            });
            if let Some(screen) = video.gl.as_mut() {
                screen.crop = crate::host::ddraw::video_bar(cpu).map(|bar| {
                    let bar = (bar as c_int).min(HEIGHT / 2);
                    (bar, HEIGHT - 2 * bar)
                });
            }
            if let Some(picture) = picture {
                let started = Instant::now();
                let hud = (video.stats || video.note_showing()).then(|| video.hud_for_gl()).flatten();
                if let Some((renderer, scale)) = hud {
                    video.draw_hud(renderer, scale);
                }
                if let Some(screen) = video.gl.as_mut() {
                    screen.hud_shown = hud.is_some();
                }
                video.present_gl(picture, false);
                cpu.host.presented += started.elapsed().as_secs_f64();
                video.last_present = Instant::now();
            }
            cpu.host.video = Some(video);
            return;
        }
        let frame = match crate::host::glide::front(cpu) {
            Some((width, _, pixels)) => Some((pixels.as_ptr() as *const c_void, width as c_int * 4, (WIDTH, HEIGHT))),
            None => crate::host::ddraw::frame_for_window(cpu).map(|(pixels, width, height)| (pixels as *const c_void, width as c_int * 2, (width as c_int, height as c_int))),
        };
        if let Some((pixels, pitch, size)) = frame {
            let started = Instant::now();
            unsafe {
                // A larger picture than the last needs a texture its size.
                if size != video.texture_size {
                    (video.destroy_texture)(video.texture);
                    video.texture = (video.create_texture)(video.renderer, PIXELFORMAT_RGB565, TEXTUREACCESS_STREAMING, size.0, size.1);
                    (video.set_logical)(video.renderer, size.0, size.1, LOGICAL_LETTERBOX);
                    video.texture_size = size;
                }
                (video.update_texture)(video.texture, std::ptr::null(), pixels, pitch);
                // The bars beside the picture take the draw colour, which the
                // frame counter leaves white.
                (video.set_color)(video.renderer, 0, 0, 0, 255);
                (video.render_clear)(video.renderer);
                (video.render_texture)(video.renderer, video.texture, std::ptr::null(), std::ptr::null());
                video.draw_hud(video.renderer, 1.0);
                (video.render_present)(video.renderer);
            }
            cpu.host.presented += started.elapsed().as_secs_f64();
            video.last_present = Instant::now();
        }
    }
    cpu.host.video = Some(video);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The characters the game got in WM_CHAR, in order.
    fn typed(cpu: &Cpu) -> String {
        cpu.host.messages.iter().filter(|m| m.0 == WM_CHAR).map(|m| char::from_u32(m.1).unwrap_or('?')).collect()
    }

    #[test]
    fn text_input_never_shows_the_screen_keyboard() {
        // Text input is on for the whole game; on a Steam Deck in game mode SDL
        // would show Steam's keyboard over the game when the window opens.
        let hint = SDL_HINTS.iter().find(|(name, _)| name.to_bytes() == b"SDL_ENABLE_SCREEN_KEYBOARD");
        assert_eq!(hint.map(|(_, value)| value.to_bytes()), Some(&b"0"[..]));
    }

    #[test]
    fn a_typed_save_name_reaches_the_game_with_capitals_and_punctuation() {
        // Through the player's path: SDL's key events and its text, as typed with
        // Shift on a US keyboard. Each character arrives once.
        let mut cpu = crate::cpu::test_cpu();
        script_typing(&mut cpu, "Te~st-1_.");
        assert_eq!(typed(&cpu), "Te st-1_.");
    }

    #[test]
    fn typed_text_is_given_in_the_games_code_page() {
        for character in [' ', 'A', 'z', '-', '_', '~'] {
            assert_eq!(windows_character(character), Some(character as u32));
        }
        assert_eq!(windows_character('ä'), Some(0xe4));
        assert_eq!(windows_character('ß'), Some(0xdf));
        assert_eq!(windows_character('é'), Some(0xe9));
        assert_eq!(windows_character('€'), Some(0x80));
        assert_eq!(windows_character('Ж'), None);
        assert_eq!(windows_character('\u{7f}'), None);
    }

    /// What SDL sends for a real controller, not the script's shortcut past it.
    #[test]
    fn a_controllers_stick_events_move_the_pointer() {
        let mut cpu = crate::cpu::test_cpu();
        cpu.host.pointer = (320, 240);
        for (axis, value) in [(0u8, i16::MAX), (1, i16::MIN)] {
            let mut event = Event([0; 128]);
            event.set_u32(0, EVENT_GAMEPAD_AXIS);
            event.0[20] = axis;
            event.0[24..26].copy_from_slice(&value.to_le_bytes());
            handle_event(&mut cpu, &event);
        }
        std::thread::sleep(Duration::from_millis(60));
        gamepad::advance(&mut cpu);
        let (x, y) = cpu.host.pointer;
        assert!(x > 320 && y < 240, "the pointer is at {x},{y}");
        // A Windows program hears of it as a mouse movement.
        assert_eq!(cpu.host.messages.back(), Some(&(WM_MOUSEMOVE, 0, x | (y << 16))));
    }

    /// What SDL sends for a real controller, in a mission.
    #[test]
    fn a_controllers_buttons_are_the_games_keys_in_a_mission() {
        let mut cpu = crate::cpu::test_cpu();
        cpu.host.pad_keys.ask(false, Instant::now());
        for kind in [EVENT_GAMEPAD_BUTTON_DOWN, EVENT_GAMEPAD_BUTTON_UP] {
            let mut event = Event([0; 128]);
            event.set_u32(0, kind);
            event.0[20] = gamepad::BUTTON_NORTH;
            handle_event(&mut cpu, &event);
        }
        assert_eq!(cpu.host.pad_keys.ask(false, Instant::now()).map(|key| key as u8), Some(b'a'));
    }

    #[test]
    fn a_hotkey_wins_over_the_games_key_on_the_same_button() {
        let mut cpu = crate::cpu::test_cpu();
        cpu.host.pad_keys.ask(false, Instant::now());
        pad_button(&mut cpu, Some(crate::host::hotkeys::STATS), gamepad::BUTTON_WEST, true);
        pad_button(&mut cpu, Some(crate::host::hotkeys::STATS), gamepad::BUTTON_WEST, false);
        assert_eq!(cpu.host.pad_keys.ask(false, Instant::now()), None);
        pad_button(&mut cpu, None, gamepad::BUTTON_WEST, true);
        assert!(cpu.host.pad_keys.ask(false, Instant::now()).is_some());
    }

    #[test]
    fn held_arrows_and_the_d_pad_are_kept_for_scrolling() {
        let mut cpu = crate::cpu::test_cpu();
        let mut key = Event([0; 128]);
        key.set_u32(0, EVENT_KEY_DOWN);
        key.set_u32(24, 79);
        key.set_u32(28, 0x4000_004f);
        note_held(&mut cpu, &key);
        let mut button = Event([0; 128]);
        button.set_u32(0, EVENT_GAMEPAD_BUTTON_DOWN);
        button.0[20] = gamepad::BUTTON_DPAD_UP;
        note_held(&mut cpu, &button);
        assert_eq!(cpu.host.scroll.direction(), (1, -1));
        key.set_u32(0, EVENT_KEY_UP);
        note_held(&mut cpu, &key);
        button.set_u32(0, EVENT_GAMEPAD_REMOVED);
        note_held(&mut cpu, &button);
        assert_eq!(cpu.host.scroll.direction(), (0, 0));
    }

    #[test]
    fn enter_backspace_tab_and_escape_are_characters_too() {
        let mut cpu = crate::cpu::test_cpu();
        for key in [13, 8, 9, 27] {
            let mut event = Event([0; 128]);
            event.set_u32(0, EVENT_KEY_DOWN);
            event.set_u32(28, key);
            handle_event(&mut cpu, &event);
        }
        let codes: Vec<u32> = cpu.host.messages.iter().filter(|m| m.0 == WM_CHAR).map(|m| m.1).collect();
        assert_eq!(codes, [13, 8, 9, 27]);
    }
}
