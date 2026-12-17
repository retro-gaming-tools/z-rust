#![windows_subsystem = "windows"]

use recomp_runtime::{loader, GuestFn};

static MODULES: &[loader::Module] = &[
    loader::Module { file: "Z/WINZ.EXE", base: 0x400000, sha256: "9d2f373083342e76603ad3ff155c7cd557d0d7ba5fb1b6e4b7923d7739ebb25e", code: "bdffa65b41f1280a605e55bb16ef3164f744da0bc399f53d14f48204d81ac786", pointers: "f37afb1e434da4dffde902d6ad4b16d8a18d041d6438967891077d7e98bd9adb", program: true, name: "Windows 95 release" },
    loader::Module { file: "ZED.EXE", base: 0x1000000, sha256: "5d61461181ae0c0b4b718c9f7dab61d027f623e4d5ce02b0b79047d80e36979b", code: "bd351a31113b730ccc143b6a858e97eaf89dd0e5f5b346ae9a7657516ceff23e", pointers: "7fe0c67c660e8028ca34db05901a4f33899b107a2f23432d98f11db2593b4000", program: true, name: "DOS release" },
];

/// Each program's functions, from its own crate.
static TABLES: &[&[(u32, GuestFn)]] = &[
    z_code_winz::TABLE,
    z_code_zed::TABLE,
];

static GAME: loader::Game = loader::Game {
    title: "Z",
    version: include_str!("../VERSION").trim_ascii(),
    needs: "Z by the Bitmap Brothers: the English or French Windows 95 release, or the English, German or French DOS release (the Steam release isn't supported)",
    command: "Z\\WINZ.EXE",
    switches: &[],
    renderers: &[],
    languages: &[],
    mods: &[("arrow_scroll", "Scroll with arrows / D-pad", true, false)],
    modules: MODULES,
    tables: TABLES,
    icon: include_bytes!("../icon.rgba"),
    music: &[],
    registry: &[("SOFTWARE\\Bitmap Brothers\\Z\\v1.0\\WinZPaths\\War", "C:\\GAME\\Z\\"), ("SOFTWARE\\Bitmap Brothers\\Z\\v1.0\\WinZPaths\\Cuts", "D:\\"), ("SOFTWARE\\Bitmap Brothers\\Z\\v1.0\\WinZPaths\\SeenIntro", "dword:1")],
    cd: "Z95VOLUME",
    theme: "style=iron;background=07070c;panel=34343a;selected=4a2622;border=e0301e;text=e8e4dc;value=ff7a3c;good=9be05a;bad=ff4632;dim=948e86",
};

fn main() {
    loader::run(&GAME);
}
