//! Sets up guest memory and starts the game.
//!
//! The game's data sections are read from the player's own files at run time,
//! at the same addresses the recompiler used.

use crate::cpu::{Cpu, GuestFn, Host, IMPORT_BASE};
use crate::{host, pe};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const STACK_TOP: u32 = 0x7000_0000;
const STACK_SIZE: u32 = 0x0040_0000;
const THREAD_BLOCK: u32 = 0x7ffd_0000;
/// Rust frames stand in for the guest's calls, so the host stack has to be deep.
const HOST_STACK: usize = 512 * 1024 * 1024;

/// DLLs Windows would start before the program, dependencies first. The others
/// wait for LoadLibrary.
const STARTED_FIRST: &[&str] = &["msvcrt.dll", "msvcirt.dll", "newtoolsr.dll"];

pub struct Module {
    pub file: &'static str,
    pub base: u32,
    pub sha256: &'static str,
    /// `pe::Image::fingerprint` of that file: its code, and the places in its
    /// data that name places in the code.
    pub code: &'static str,
    pub pointers: &'static str,
    /// A program, which starts a program of its own with the DLLs after it.
    /// A port can carry several, such as a game's DOS and Windows versions,
    /// and starts the one the game folder holds.
    pub program: bool,
    /// The version players know a program by, from `recompVersionNames`, such
    /// as `Windows 95 release`. The launcher names the version it finds with it.
    pub name: &'static str,
}

/// Other releases of a program, besides the one translated, that were tried and
/// play: the file, the translated release's SHA-256 and the other's. Their code
/// is the translated one's byte for byte.
const TRIED: &[(&str, &str, &str)] = &[
    // The French Windows 95 disc (Z with the Expansion Kit): 6 bytes of
    // `.data` differ, none of them part of a code address.
    ("Z/WINZ.EXE", "9d2f373083342e76603ad3ff155c7cd557d0d7ba5fb1b6e4b7923d7739ebb25e", "feab885dd04f5ee76a53d89e14f73847049e7bfa335cbdcb4e9ba26c233bf22e"),
];

/// Larger than any program of the game: nothing bigger is read as one.
const LARGEST_PROGRAM: usize = 16 << 20;

/// How a file stands to a module's translated code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    /// The release translated, or another that was tried.
    Supported,
    /// Another release, such as a translation, whose code and every address of
    /// it in its data are the translated one's: the code fits it, and its data
    /// comes from the player's file. Nobody tried it.
    Untested,
    /// Not a file the code fits, and why, for the log.
    Different(&'static str),
}

/// How the file with these contents and this SHA-256 stands to the module.
fn fit(module: &Module, data: &[u8], found: &str) -> Fit {
    if found == module.sha256 || TRIED.iter().any(|&(file, ours, other)| (file, ours, other) == (module.file, module.sha256, found)) {
        return Fit::Supported;
    }
    let image = (data.len() <= LARGEST_PROGRAM).then(|| pe::Image::parse_any(data)).flatten();
    let Some(mut image) = image else { return Fit::Different("not a program this can read") };
    image.rebase(module.base);
    let (code, pointers) = image.fingerprint();
    if code != module.code {
        Fit::Different("its code differs")
    } else if pointers != module.pointers {
        Fit::Different("its data names other places in the code")
    } else {
        Fit::Untested
    }
}

/// A language Z comes in: the letter its files start with, the DOS program's
/// switch, Windows' number for it, and its name.
pub(crate) struct Language {
    pub letter: char,
    pub switch: &'static str,
    pub windows: u32,
    pub name: &'static str,
}

/// The five the DOS program knows, German first: its videos told the language
/// apart before the others did.
const LANGUAGES: [Language; 5] = [
    Language { letter: 'G', switch: "/ger", windows: 0x407, name: "German" },
    Language { letter: 'E', switch: "/eng", windows: 0x409, name: "English" },
    Language { letter: 'F', switch: "/fre", windows: 0x40c, name: "French" },
    Language { letter: 'S', switch: "/spa", windows: 0x40a, name: "Spanish" },
    Language { letter: 'I', switch: "/ita", windows: 0x410, name: "Italian" },
];

fn english() -> &'static Language {
    &LANGUAGES[1]
}

/// The language of a DOS disc, told by its logo video, such as `F_LOGO.JV`.
pub(crate) fn dos_language(has: impl Fn(&str) -> bool) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| has(&format!("CUTS/{}_LOGO.JV", language.letter)))
}

/// The language of a Windows disc, told as the program tells it (0x411fe0):
/// by which `Z/SHEADF?.EXP` it holds, where English's letter is X.
pub(crate) fn windows_language(has: impl Fn(&str) -> bool) -> Option<&'static Language> {
    let held = |letter: char| has(&format!("Z/SHEADF{letter}.EXP"));
    if held('X') {
        return Some(english());
    }
    LANGUAGES.iter().filter(|language| language.letter != 'E').find(|language| held(language.letter))
}

/// The programs a port carries: each program's module, then its DLLs.
fn programs(game: &Game) -> Vec<&'static [Module]> {
    let modules = game.modules;
    let starts: Vec<usize> = (0..modules.len()).filter(|&index| index == 0 || modules[index].program).collect();
    starts.iter().enumerate().map(|(n, &start)| &modules[start..starts.get(n + 1).copied().unwrap_or(modules.len())]).collect()
}

/// The program whose file is in the folder, or else the first.
pub(crate) fn program_in(game: &Game, folder: &str) -> &'static [Module] {
    let all = programs(game);
    all.iter().copied().find(|program| find_file(folder, program[0].file).is_some()).unwrap_or(all[0])
}

pub struct Game {
    pub title: &'static str,
    /// The release, from the generated repo's `VERSION` file, such as `0.5-beta`.
    pub version: &'static str,
    pub needs: &'static str,
    pub command: &'static str,
    /// Command-line switches, the guest address each sets to 1, and its label.
    pub switches: &'static [(&'static str, u32, &'static str)],
    /// The renderers the launcher offers, from `recompRenderers`: the game's own switch that
    /// picks each, and its label. The first is the default.
    pub renderers: &'static [(&'static str, &'static str)],
    /// The languages the launcher offers, from `recompLanguages`, the same way.
    pub languages: &'static [(&'static str, &'static str)],
    /// Mods the player can turn off in the launcher: the file in `mods/`, its
    /// label, whether it starts on, and whether its row is on the launcher's
    /// advanced page. Mods not listed are always on.
    pub mods: &'static [(&'static str, &'static str, bool, bool)],
    pub modules: &'static [Module],
    /// Each program's translated functions, by address: one table per program crate.
    pub tables: &'static [&'static [(u32, GuestFn)]],
    pub icon: &'static [u8],
    /// CD music files, from `recompMusic`: see `host::State::music`.
    pub music: &'static [(&'static str, u32, u32)],
    /// Registry strings the game expects from its installer, from
    /// `recompRegistry`: the key and name, and the text.
    pub registry: &'static [(&'static str, &'static str)],
    /// The volume label of the game's CD, from `recompCd`. With one, the game
    /// finds a CD drive D: with that label, which is the game folder.
    pub cd: &'static str,
    /// The launcher's look, from `launcherTheme` in port.json, as
    /// `name=value` pairs split by `;`: see `host::launcher::Theme`. Empty is
    /// the plain look.
    pub theme: &'static str,
}

/// A program with no console would otherwise end without a word, so a crash
/// goes into `<program>.log` and tells the player.
fn report_crashes(title: &'static str) {
    std::panic::set_hook(Box::new(move |information| {
        // A player's sound bank that the synthesizer trips over is caught where
        // it happens: one line, and the game goes on.
        if host::midi::shielded() {
            static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                crate::runlog::line(&format!("the MIDI sound bank made the synthesizer fail: {information}"));
            }
            return;
        }
        let text = format!("{title} stopped with an error:\n\n{information}");
        let backtrace = std::backtrace::Backtrace::force_capture();
        crate::runlog::line(&format!("\n{text}\n\nbacktrace:\n{backtrace}"));
        let text = match crate::runlog::path() {
            Some(path) => format!("{text}\n\nPlease send this file with your report:\n{}", path.display()),
            None => text,
        };
        if crate::runlog::automated() {
            eprintln!("{text}");
        } else {
            host::video::show_error(title, &text);
        }
    }));
}

#[cfg(test)]
mod crash_tests;
#[cfg(test)]
mod disc_tests;
#[cfg(test)]
mod fit_tests;

/// The game folder's name that every port knows: where earlier builds unpacked
/// discs, and where a player may put the game's files by hand.
const PLAIN_FOLDER: &str = "game";

/// The folder a port unpacks or copies a disc into, `<program>-game`, so that
/// ports whose programs are in one folder each keep their own.
pub(crate) fn own_folder_name() -> String {
    format!("{}-game", host::launcher::program_name())
}

/// Without a path, the game folder is `<program>-game` or `game` here or beside
/// the program, or else this folder or the program's own, for a build copied in
/// with the game's files.
pub(crate) fn default_folder(game: &Game) -> String {
    let program = std::env::current_exe().ok().and_then(|path| Some(path.parent()?.to_path_buf()));
    // With `--xdg`, an unpacked disc is in the data folder.
    let bases = [Some(std::path::PathBuf::new()), program.clone(), host::launcher::files_folder()];
    let own = own_folder_name();
    let mut places: Vec<std::path::PathBuf> = bases.into_iter().flatten().flat_map(|base| [base.join(&own), base.join(PLAIN_FOLDER)]).collect();
    places.push(std::path::PathBuf::from("."));
    places.extend(program);
    let firsts: Vec<&str> = programs(game).iter().map(|program| program[0].file).collect();
    let found = places.iter().map(|place| place.to_string_lossy().to_string()).find(|place| firsts.iter().any(|file| find_file(place, file).is_some()));
    found.unwrap_or(own)
}

/// Checks a file against a module, and writes its hash and the verdict to
/// `recomp.log`, so a player's log says which version they have even when it
/// isn't a supported one. Once per file and contents, since the launcher
/// checks again whenever the folder changes.
fn checked_file(module: &Module, place: &str, data: &[u8]) -> Fit {
    static LOGGED: std::sync::Mutex<Vec<(String, Fit)>> = std::sync::Mutex::new(Vec::new());
    let found: String = Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect();
    let key = format!("{} {} {place} {found}", module.file, module.sha256);
    let mut logged = LOGGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(&(_, verdict)) = logged.iter().find(|(known, _)| *known == key) {
        return verdict;
    }
    let verdict = fit(module, data, &found);
    let words = match verdict {
        Fit::Supported => "supported".to_string(),
        Fit::Untested => "an untested release with the supported one's code".to_string(),
        Fit::Different(why) => format!("different version: {why}"),
    };
    crate::runlog::line(&format!("checked {} ({place}): {} bytes, sha256 {found}, {words}", module.file, data.len()));
    logged.push((key, verdict));
    verdict
}

/// Checks the files the code was recompiled from, before anything starts.
pub(crate) fn check_files(game: &Game, folder: &str) -> Result<(), String> {
    folder_fit(game, folder).map(|_| ())
}

/// `check_files`, telling whether the folder holds a release nobody tried.
fn folder_fit(game: &Game, folder: &str) -> Result<bool, String> {
    let mut missing = Vec::new();
    let mut different = Vec::new();
    let mut untested = false;
    for module in program_in(game, folder) {
        match find_file(folder, module.file) {
            None => missing.push(module.file),
            Some(path) => {
                let file = std::fs::read(&path).unwrap_or_default();
                match checked_file(module, &path.display().to_string(), &file) {
                    Fit::Supported => {}
                    Fit::Untested => untested = true,
                    Fit::Different(_) => different.push(module.file),
                }
            }
        }
    }
    if missing.is_empty() && different.is_empty() {
        return Ok(untested);
    }
    let absolute = std::fs::canonicalize(folder).map_or(folder.to_string(), |path| path.display().to_string());
    let mut text = format!("{} can't start, because of the files in this folder:\n{absolute}\n", game.title);
    if !missing.is_empty() {
        text.push_str(&format!("\nMissing: {}\n", missing.join(", ")));
    }
    if !different.is_empty() {
        text.push_str(&format!("\nFrom a different version: {}\n", different.join(", ")));
    }
    text.push_str(&format!(
        "\n{} needs {}.\n\nPut this program in the game's folder, or put the game's files in a folder named {} beside it, or start it with the folder as its argument.",
        game.title,
        game.needs,
        own_folder_name()
    ));
    Err(text)
}

/// Checks a disc image as `check_files` checks a folder, with a reason short
/// enough for the launcher.
pub(crate) fn check_image(game: &Game, image: &std::path::Path) -> Result<(), String> {
    image_program(game, image).map(|_| ())
}

/// The name of the version in a folder or disc image that passed its check,
/// from `recompVersionNames`, when the port gives one.
pub(crate) fn version_in(game: &Game, place: &str) -> Option<&'static str> {
    let path = std::path::Path::new(place);
    let program = if host::disc::is_image(path) { image_program(game, path).ok()?.0 } else { program_in(game, place) };
    Some(program[0].name).filter(|name| !name.is_empty())
}

/// Whether a folder or disc image passes its check with a release nobody tried.
pub(crate) fn untested_in(game: &Game, place: &str) -> bool {
    let path = std::path::Path::new(place);
    match host::disc::is_image(path) {
        true => image_program(game, path).is_ok_and(|(_, untested)| untested),
        false => folder_fit(game, place) == Ok(true),
    }
}

/// The program on a disc image whose files all fit, and whether it's a release
/// nobody tried, or why there's none.
fn image_program(game: &Game, image: &std::path::Path) -> Result<(&'static [Module], bool), String> {
    let mut disc = host::disc::open_disc(image).map_err(|_| "Not a disc image this can read".to_string())?;
    let files = disc.files();
    // The count tells a disc of something else from an image that couldn't
    // be read: that one has no files at all.
    let mut problem = format!("Not this game's disc ({} files)", files.len());
    // A DOS disc's program is inside Z.PAC.
    let mut pac: Option<Vec<u8>> = None;
    'programs: for program in programs(game) {
        let mut untested = false;
        for module in program {
            let data = match files.iter().find(|entry| entry.path.eq_ignore_ascii_case(module.file)) {
                Some(entry) => disc.read(entry).map_err(|_| "The disc image is damaged".to_string())?,
                None => {
                    if pac.is_none() {
                        if let Some(entry) = files.iter().find(|entry| entry.path.eq_ignore_ascii_case("Z.PAC")) {
                            pac = Some(disc.read(entry).map_err(|_| "The disc image is damaged".to_string())?);
                        }
                    }
                    let inside = pac.as_deref().and_then(|data| {
                        let entry = host::zpac::entries(data)?.into_iter().find(|entry| entry.path.eq_ignore_ascii_case(module.file))?;
                        host::zpac::read(data, &entry).ok()
                    });
                    match inside {
                        Some(data) => data,
                        None => continue 'programs,
                    }
                }
            };
            match checked_file(module, &image.display().to_string(), &data) {
                Fit::Supported => {}
                Fit::Untested => untested = true,
                Fit::Different(_) => {
                    problem = "This disc is a different version".to_string();
                    continue 'programs;
                }
            }
        }
        return Ok((program, untested));
    }
    Err(problem)
}

/// Where a disc image is unpacked: `<program>-game` beside the program, which is
/// also where a start without any path looks first.
/// The first program's version goes there, any other to that name and its
/// program's (`z-rust-game-zed` for Z's DOS discs), so a player can keep both.
/// A folder that holds another disc (Z's German and European DOS discs carry
/// the same program) is left alone, and the disc goes to `-2`, `-3` and so on.
/// A folder an earlier build made for this disc, `game` and the same endings,
/// stays in use, with its saves.
pub(crate) fn unpack_target(game: &Game, image: &std::path::Path) -> std::path::PathBuf {
    let base = host::launcher::files_folder().unwrap_or_default();
    let ending = image_program(game, image).map_or(String::new(), |(program, _)| program_ending(game, program));
    disc_target(&base, &ending, |folder| holds_image_version(game, &folder.display().to_string(), image))
}

/// The ending of the folders a program's copies go to: none for the first
/// program, its name for any other (`-zed`).
fn program_ending(game: &Game, program: &[Module]) -> String {
    match program.first() {
        Some(module) if programs(game).first().and_then(|first| first.first()).is_some_and(|first| first.file != module.file) => {
            let name = module.file.rsplit('/').next().unwrap_or_default();
            format!("-{}", name.split('.').next().unwrap_or_default().to_lowercase())
        }
        _ => String::new(),
    }
}

/// `unpack_target`'s choice under `base`, for a disc whose folders end in
/// `ending`: the one that `holds` it, else the first of the port's own names
/// that's free.
fn disc_target(base: &std::path::Path, ending: &str, holds: impl Fn(&std::path::Path) -> bool) -> std::path::PathBuf {
    fn numbered<'a>(base: &'a std::path::Path, stem: String) -> impl Iterator<Item = std::path::PathBuf> + 'a {
        (1..100).map(move |number| if number == 1 { base.join(&stem) } else { base.join(format!("{stem}-{number}")) })
    }
    let own = format!("{}{ending}", own_folder_name());
    numbered(base, own.clone())
        .chain(numbered(base, format!("{PLAIN_FOLDER}{ending}")))
        .find(|folder| folder.exists() && holds(folder))
        .or_else(|| numbered(base, own.clone()).find(|folder| !folder.exists()))
        .unwrap_or_else(|| base.join(own))
}

/// Where a copy of a read-only game folder goes under `base`, and whether it's
/// there already: a folder that `holds` this game, else a free one as for a
/// disc (`disc_target`), so a copy of another release stays with its saves.
/// Earlier builds put every copy in the port's own folder or `game`, with no
/// ending.
fn game_copy(base: &std::path::Path, ending: &str, holds: impl Fn(&std::path::Path) -> bool) -> (std::path::PathBuf, bool) {
    let earlier = [base.join(own_folder_name()), base.join(PLAIN_FOLDER)];
    if let Some(copy) = earlier.into_iter().find(|folder| folder.exists() && holds(folder)) {
        return (copy, true);
    }
    let target = disc_target(base, ending, &holds);
    let done = target.exists() && holds(&target);
    (target, done)
}

/// Whether `copy` was made from the disc or folder whose `fingerprint` is
/// `source` and whose files are `files`. A copy an earlier build made doesn't
/// say: it counts when it holds every file by name and size, but for the files
/// the game writes, and is then marked as this source's.
fn same_source(copy: &std::path::Path, source: &str, files: &[(String, u64)]) -> bool {
    if let Some(answer) = host::disc::copied_from(copy, source) {
        return answer;
    }
    let folder = copy.display().to_string();
    let same = files.iter().all(|(path, size)| match find_file(&folder, path) {
        None => false,
        Some(found) => written_by_game(path) || std::fs::metadata(found).is_ok_and(|meta| meta.len() == *size),
    });
    if same {
        host::disc::note_source(copy, source);
    }
    same
}

/// Files the game rewrites beside its own, so their sizes don't tell releases
/// apart: saves (`SAVE0.Z`, `Z/SAVE0.Z95`), high scores (`HISCORE/HISC.DAT`)
/// and settings (`OPTIONS.CFG`, `MDI.INI`).
fn written_by_game(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_uppercase();
    name.starts_with("SAVE") || name.starts_with("HISC") || name.ends_with(".CFG") || name.ends_with(".INI")
}

/// The drive behind a read-only folder that is a mounted CD or DVD, read like a disc image.
pub(crate) fn disc_drive(folder: &std::path::Path) -> Option<std::path::PathBuf> {
    (folder.is_dir() && !host::disc::is_writable(folder)).then(|| host::disc::drive_of(folder)).flatten()
}

/// A game folder that can't be written to, such as a mounted disc whose drive can't be read,
/// is copied into `<program>-game` beside the program, since the game writes its saves
/// beside its files. Gives the folder to use: the copy, or `folder` itself when it's
/// writable.
pub(crate) fn copy_read_only(game: &Game, folder: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<String, String> {
    let path = std::path::Path::new(folder);
    if !path.is_dir() || host::disc::is_writable(path) {
        return Ok(folder.to_string());
    }
    let base = host::launcher::files_folder().unwrap_or_default();
    // Only a copy of this folder's own release and language is used again.
    let files = host::disc::folder_files(path);
    let source = host::disc::fingerprint(files.iter().cloned());
    let ending = program_ending(game, program_in(game, folder));
    let (target, done) = game_copy(&base, &ending, |copy| check_files(game, &copy.display().to_string()).is_ok() && same_source(copy, &source, &files));
    let copy = target.display().to_string();
    if done {
        return Ok(copy);
    }
    if target.exists() {
        return Err(format!("{folder} can't be written to, and {copy} is in the way of a copy: it holds other files. Move or delete it."));
    }
    host::disc::copy_folder(path, &target, progress)?;
    Ok(copy)
}

/// Whether a folder already holds the files of the disc image: its version,
/// and every file of the disc by name, so another disc with the same program
/// (another language, Gold Games) isn't taken for it. Sizes aren't compared:
/// the game rewrites some disc files, such as Windows saves in `Z/`.
pub(crate) fn holds_image_version(game: &Game, folder: &str, image: &std::path::Path) -> bool {
    check_files(game, folder).is_ok()
        && image_program(game, image).is_ok_and(|(program, _)| program[0].file == program_in(game, folder)[0].file)
        && holds_disc_files(folder, image)
}

/// A file only Z's DOS disc has, which the game reads from its CD drive.
const DISC_DATA: &str = "Z/MAIN.PAC";
/// Z's DOS program, which `Z.PAC` installs to the hard disk.
const DOS_PROGRAM: &str = "ZED.EXE";

/// Whether a folder, or the one above it, holds the DOS disc's own files.
pub(crate) fn holds_disc(folder: &std::path::Path) -> bool {
    let has = |folder: &std::path::Path| find_file(&folder.to_string_lossy(), DISC_DATA).is_some();
    folder.is_dir() && (has(folder) || folder.parent().is_some_and(has))
}

/// Whether a folder that passes its check is a DOS copy installed to a hard disk:
/// the program, its drivers and `OPTIONS.CFG` from `Z.PAC`, without the disc's files,
/// which the game reads from its CD drive. It runs with a disc beside it.
pub(crate) fn installed_without_disc(game: &Game, folder: &str) -> bool {
    let path = std::path::Path::new(folder);
    path.is_dir() && !host::disc::is_image(path) && check_files(game, folder).is_ok() && program_in(game, folder)[0].file.eq_ignore_ascii_case(DOS_PROGRAM) && !holds_disc(path)
}

/// The disc for an installed copy: the one the player chose (a disc image, a mounted
/// disc, or a folder holding the disc's files), or else a disc unpacked before into a
/// `<program>-game` or `game` folder beside the program. A folder the player chose by a
/// file in it counts as that folder. Gives the place as a folder or a disc image, or why
/// there's none.
pub(crate) fn disc_for(game: &Game, chosen: &str) -> Result<String, String> {
    if !chosen.is_empty() {
        let path = std::path::Path::new(chosen);
        if host::disc::is_image(path) {
            return check_image(game, path).map(|_| chosen.to_string()).map_err(|problem| format!("{problem}: {chosen}"));
        }
        let folder = if path.is_dir() { path.to_path_buf() } else { path.parent().map(|p| p.to_path_buf()).unwrap_or_default() };
        if let Some(drive) = disc_drive(&folder) {
            return Ok(drive.display().to_string());
        }
        if holds_disc(&folder) {
            return Ok(folder.display().to_string());
        }
        if let Some(image) = host::disc::image_in(&folder).filter(|image| check_image(game, image).is_ok()) {
            return Ok(image.display().to_string());
        }
        return Err(format!("Not Z's DOS disc: {chosen}"));
    }
    let base = host::launcher::files_folder().unwrap_or_default();
    let mut unpacked: Vec<std::path::PathBuf> = std::fs::read_dir(&base)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    let own = own_folder_name();
    let starts = |folder: &std::path::Path, start: &str| folder.file_name().is_some_and(|name| name.to_string_lossy().starts_with(start));
    unpacked.retain(|folder| (starts(folder, &own) || starts(folder, PLAIN_FOLDER)) && holds_disc(folder));
    // The port's own folders first, then those of earlier builds.
    unpacked.sort_by_key(|folder| (!starts(folder, &own), folder.clone()));
    unpacked.first().map(|folder| folder.display().to_string()).ok_or_else(|| "No disc chosen for this installed copy".to_string())
}

/// The disc's folder for the game's CD drive: a disc image or mounted disc is unpacked
/// first, as a disc chosen for the game folder is, unless that was done before.
pub(crate) fn disc_folder(game: &Game, place: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<std::path::PathBuf, String> {
    let path = std::path::Path::new(place);
    if !host::disc::is_image(path) {
        return Ok(path.to_path_buf());
    }
    let target = unpack_target(game, path);
    if !holds_image_version(game, &target.display().to_string(), path) {
        if target.exists() {
            return Err(format!("{} is in the way: it holds other files. Move or delete it.", target.display()));
        }
        host::disc::unpack(path, &target, progress)?;
    }
    Ok(target)
}

/// Whether a folder is a copy of this disc image (see `same_source`).
fn holds_disc_files(folder: &str, image: &std::path::Path) -> bool {
    let Ok(mut disc) = host::disc::open_disc(image) else { return false };
    let files: Vec<(String, u64)> = disc.files().into_iter().map(|entry| (entry.path, entry.size)).collect();
    let source = host::disc::fingerprint(files.iter().cloned());
    same_source(std::path::Path::new(folder), &source, &files)
}

/// The folder the game runs in for what the player chose: that folder, or the
/// copy of a disc image or a read-only folder, made here unless an earlier
/// start made it. A mounted CD or DVD stands for its drive, and a folder that
/// holds only a disc image for that image. The choice itself stays what the
/// launcher saves (user, 2026-11-22, in Extreme Assault: the launcher forgot
/// the image).
pub(crate) fn playable_folder(game: &Game, chosen: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<String, String> {
    let mut folder = chosen.to_string();
    if let Some(drive) = disc_drive(std::path::Path::new(&folder)) {
        folder = drive.display().to_string();
    }
    if std::path::Path::new(&folder).is_dir() && check_files(game, &folder).is_err() {
        if let Some(image) = host::disc::image_in(std::path::Path::new(&folder)) {
            folder = image.display().to_string();
        }
    }
    if host::disc::is_image(std::path::Path::new(&folder)) {
        let image = std::path::Path::new(&folder);
        check_image(game, image).map_err(|problem| format!("{} can't use this disc image:\n{folder}\n\n{problem}.\n\n{} needs {}.", game.title, game.title, game.needs))?;
        return disc_folder(game, &folder, progress).map(|unpacked| unpacked.display().to_string());
    }
    // A game on a disc, or anywhere else read-only.
    if check_files(game, &folder).is_ok() {
        return copy_read_only(game, &folder, progress);
    }
    Ok(folder)
}

/// The disc folder for an installed DOS copy, from the disc the player chose
/// (or one unpacked before): a disc image or a mounted disc is unpacked first,
/// unless an earlier start did it. The choice stays what's saved.
pub(crate) fn playable_disc(game: &Game, chosen: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<std::path::PathBuf, String> {
    disc_for(game, chosen).and_then(|place| disc_folder(game, &place, progress))
}

pub(crate) fn find_file(folder: &str, name: &str) -> Option<std::path::PathBuf> {
    // A name may hold folders, such as `Z/WINZ.EXE` on a copy of a disc. Each
    // part is matched without regard to case.
    let mut path = std::path::PathBuf::from(folder);
    for part in name.split('/') {
        path = std::fs::read_dir(&path).ok()?.flatten().find(|entry| entry.file_name().to_string_lossy().eq_ignore_ascii_case(part)).map(|entry| entry.path())?;
    }
    Some(path)
}

fn load_images(modules: &[Module], folder: &str) -> Vec<(String, pe::Image)> {
    modules
        .iter()
        .map(|module| {
            let path = find_file(folder, module.file).unwrap_or_else(|| panic!("{} is missing from {folder}", module.file));
            let file = std::fs::read(path).expect("a game file can't be read");
            let mut image = pe::Image::parse_any(&file).expect("a game file isn't a 32-bit Windows or DOS/4GW program");
            image.rebase(module.base);
            // Other modules import it by its name alone, whatever folder it's in.
            (module.file.rsplit('/').next().unwrap_or(module.file).to_lowercase(), image)
        })
        .collect()
}

fn resolve(image: &pe::Image, others: &[(String, pe::Image)], cpu: &mut Cpu, known: &mut HashMap<String, u32>) {
    for import in &image.imports {
        let label = match &import.name {
            Some(name) => format!("{}!{name}", import.dll),
            None => format!("{}!#{}", import.dll, import.ordinal),
        };
        let export = others.iter().find(|(file, _)| *file == import.dll).and_then(|(_, other)| {
            other.exports.iter().find(|e| match &import.name {
                Some(name) => e.name.as_deref() == Some(name),
                None => e.ordinal == import.ordinal,
            })
        });
        let address = match export {
            Some(export) => export.address,
            None => *known.entry(label.clone()).or_insert_with(|| {
                let key = import.name.clone().unwrap_or_else(|| format!("#{}", import.ordinal));
                let function = host::find(&import.dll, &key);
                cpu.imports.push(Host { name: label.clone(), function });
                IMPORT_BASE + cpu.imports.len() as u32 - 1
            }),
        };
        cpu.w32(import.slot, address);
    }
}

fn start(game: &'static Game, folder: String, disc: Option<std::path::PathBuf>, switches: Vec<bool>, mods: Vec<bool>, command: &'static str) {
    let table: Vec<(u32, GuestFn)> = game.tables.iter().flat_map(|table| table.iter().copied()).collect();
    let images = load_images(program_in(game, &folder), &folder);
    let mut cpu = Cpu {
        eax: 0, ecx: 0, edx: 0, ebx: 0, esp: STACK_TOP - 0x100, ebp: 0, esi: 0, edi: 0, returned_to: 0,
        segments: [host::dos::FLAT; 6], bases: [0; 6],
        cf: false, zf: false, sf: false, of: false, df: false, parity: 1, eflags_high: 0, interrupts_off: false,
        fs_base: THREAD_BLOCK,
        st: [0.0; 8], top: 0, c0: false, c1: false, c2: false, c3: false, fpu_control: 0x27f,
        memory: crate::sys::reserve_memory(),
        functions: table.iter().copied().collect(),
        imports: Vec::new(),
        host: Box::new(host::State::new(&folder)),
        trace: std::env::var_os("RECOMP_TRACE").is_some(),
        trace_filter: std::env::var("RECOMP_TRACE").ok().filter(|value| value != "1"),
        watched: HashMap::new(),
        watch_counts: HashMap::new(),
        profiling: false,
        hits: HashMap::new(),
        error_function: None,
    };
    // The DOS program keeps its low memory: the BIOS data and the PSP lie in it.
    if !images[0].1.is_dos() {
        crate::sys::protect_null_page(cpu.memory);
    }
    println!(
        "memory: guest {:p} to {:p}, the game thread's host heap at {:p}",
        cpu.memory,
        cpu.memory.wrapping_add(1 << 32),
        &*cpu.host as *const host::State
    );
    let errors = cpu.host.script.steps.front().and_then(|step| step.strip_prefix("errors:").map(str::to_string));
    if let Some(address) = errors {
        cpu.host.script.steps.pop_front();
        cpu.error_function = u32::from_str_radix(&address, 16).ok();
        cpu.profiling = true;
    }
    // A script can name a DLL with a `watch:` first step, to log its exports.
    let watched = cpu.host.script.steps.front().and_then(|step| step.strip_prefix("watch:").map(str::to_string));
    if let Some(watched) = watched {
        cpu.host.script.steps.pop_front();
        for (name, image) in &images {
            if *name == watched.to_lowercase() {
                for export in &image.exports {
                    cpu.watched.insert(export.address, export.name.clone().unwrap_or_default());
                }
            }
        }
    }
    for (_, image) in &images {
        unsafe { std::ptr::copy_nonoverlapping(image.memory.as_ptr(), cpu.memory.add(image.base as usize), image.memory.len()) };
    }
    let mut known = HashMap::new();
    for (_, image) in &images {
        resolve(image, &images, &mut cpu, &mut known);
    }
    for ((_, address, _), on) in game.switches.iter().zip(switches) {
        if on {
            cpu.w32(*address, 1);
        }
    }
    cpu.w32(THREAD_BLOCK, 0xffff_ffff); // No exception handlers yet.
    cpu.w32(THREAD_BLOCK + 4, STACK_TOP);
    cpu.w32(THREAD_BLOCK + 8, STACK_TOP - STACK_SIZE);
    cpu.w32(THREAD_BLOCK + 0x18, THREAD_BLOCK);

    println!("{} modules loaded, {} functions, {} imports for the runtime", images.len(), table.len(), cpu.imports.len());
    if let Ok(path) = std::env::var("RECOMP_IMPORTS") {
        let missing: Vec<&str> = cpu.imports.iter().filter(|host| host.function.is_none()).map(|host| host.name.as_str()).collect();
        let _ = std::fs::write(path, missing.join("\n"));
    }
    cpu.host.title = game.title;
    cpu.host.command = command;
    cpu.host.icon = game.icon;
    cpu.host.music = game.music;
    cpu.host.cd = game.cd;
    cpu.host.registry = host::registry::Registry::load(&cpu.host.folder, game.registry);
    cpu.host.mods_off = game.mods.iter().zip(mods).filter(|(_, on)| !on).map(|((file, ..), _)| *file).collect();
    let entry = images[0].1.entry;
    if !images[0].1.is_dos() {
        let folder = cpu.host.folder.to_string_lossy().into_owned();
        // Windows shows a program's menus and dialogs in its own language, which
        // the player of a translated disc had set: the disc's.
        let language = windows_language(|file| find_file(&folder, file).is_some()).unwrap_or_else(english);
        cpu.host.language = language.windows;
        crate::runlog::line(&format!("language: {}", language.name));
        crate::runlog::line(&format!("command: {command}"));
    }
    if images[0].1.is_dos() {
        // DOS's start: the PSP, the environment and the selectors, with the
        // program as `Z.BAT` and friends named it.
        let program = format!("C:\\{}", images[0].0.to_uppercase());
        let disc_place = disc.as_ref().unwrap_or(&cpu.host.folder).to_string_lossy().into_owned();
        // Test runs can set the arguments; the tool sets the variable empty
        // when a port gives none.
        let arguments = std::env::var("RECOMP_DOS_ARGUMENTS").ok().filter(|set| !set.is_empty()).unwrap_or_else(|| dos_arguments(&disc_place));
        cpu.host.dos.disc_folder = disc;
        crate::runlog::line(&format!("command: {program} {arguments}"));
        host::dos::start(&mut cpu, &images[0].1, &program, &arguments);
    }
    for (name, image) in images {
        cpu.host.modules.push(host::LoadedModule {
            name,
            base: image.base,
            entry: image.entry,
            exports: image.exports,
            started: !image.is_dll, // The program's entry point runs last, below.
        });
    }
    for name in STARTED_FIRST {
        if let Some(index) = cpu.host.modules.iter().position(|module| module.name == *name) {
            cpu.start_module(index);
        }
    }
    cpu.push(0); // Returning from here ends the game.
    cpu.call(entry);
    // A program that ends normally exits through DOS or Windows. Returning
    // means a `ret` went somewhere unexpected and the frames unwound.
    println!("the game's entry point returned, to {:#x}, with esp {:#x} and eax {:#x}", cpu.returned_to, cpu.esp, cpu.eax);
}

/// The command line Z's `Z.BAT` would give the DOS program: the CD drive E:,
/// and the language of the disc, told by its videos (the German disc's start
/// with G_, the European disc's with E_, the French one's with F_). The
/// program asks for videos and other files by the language's letter.
fn dos_arguments(folder: &str) -> String {
    let language = dos_language(|file| find_file(folder, file).is_some()).unwrap_or_else(english);
    format!("/CD:E {}", language.switch)
}

/// What the player chose, on the command line or in the launcher.
pub struct Settings {
    pub folder: String,
    /// The disc for an installed DOS copy (a disc image, a mounted disc or a folder),
    /// or empty: see `disc_for`.
    pub disc: String,
    /// The player's SoundFont 2 bank for the MIDI music, or empty for the built-in one.
    pub soundfont: String,
    /// How many times 640x480 3D is drawn at, from 1 to 6.
    pub scale: u32,
    pub fullscreen: bool,
    /// Whether each picture waits for the display's refresh, so none is torn.
    pub vsync: bool,
    /// The screen size a mod gives the game for a larger view, or (0, 0) for
    /// the original's. Handed to mods as `RECOMP_RESOLUTION=WIDTHxHEIGHT`.
    pub resolution: (u32, u32),
    /// Whether Glide is drawn by the processor instead of the graphics card.
    pub processor: bool,
    /// Whether settings, `recomp.log` and unpacked discs go to the XDG folders (Linux).
    pub xdg: bool,
    /// Whether later starts go straight into the game, past the launcher.
    pub skip_launcher: bool,
    /// One for each of the game's switches.
    pub switches: Vec<bool>,
    /// An index into the game's renderers.
    pub renderer: usize,
    /// An index into the game's languages.
    pub language: usize,
    /// One for each of the game's optional mods: whether it's on.
    pub mods: Vec<bool>,
}

/// Reads `WIDTHxHEIGHT`.
pub(crate) fn size_from(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.trim().split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// The renderer or language named by a label or a switch, ignoring case.
pub fn find_choice(choices: &[(&str, &str)], name: &str) -> Option<usize> {
    choices.iter().position(|(switch, label)| label.eq_ignore_ascii_case(name) || switch.eq_ignore_ascii_case(name))
}

/// The game's command line, with the chosen renderer's and language's switches in place of
/// any others from those lists.
fn command_with_choices(game: &Game, settings: &Settings) -> String {
    let lists = [(game.renderers, settings.renderer), (game.languages, settings.language)];
    let listed = |word: &str| lists.iter().any(|(list, _)| list.iter().any(|(switch, _)| switch.eq_ignore_ascii_case(word)));
    let mut words: Vec<&str> = game.command.split_whitespace().filter(|word| !listed(word)).collect();
    for (list, index) in lists {
        if let Some((chosen, _)) = list.get(index) {
            words.push(chosen);
        }
    }
    words.join(" ")
}

pub const DEFAULT_SCALE: u32 = 3;

/// Reads `[folder] [--scale=N] [--fullscreen] [--resolution=WIDTHxHEIGHT] [--vsync=on|off] [--drawing=processor|card] [--renderer=NAME] [--language=NAME]
/// [--mod-off=NAME] [--mod-on=NAME] [--disc=PATH] [--soundfont=PATH] [--play] [game switches]`.
fn settings_from_arguments(game: &Game, arguments: &[String]) -> Settings {
    let has = |wanted: &str| arguments.iter().any(|argument| argument.eq_ignore_ascii_case(wanted));
    let scale = arguments.iter().find_map(|argument| argument.strip_prefix("--scale=")?.parse().ok());
    let scale = scale.or_else(|| std::env::var("RECOMP_SCALE").ok()?.parse().ok());
    Settings {
        folder: arguments.iter().find(|argument| !argument.starts_with("--")).cloned().unwrap_or_else(|| default_folder(game)),
        disc: arguments.iter().find_map(|argument| argument.strip_prefix("--disc=")).unwrap_or_default().to_string(),
        soundfont: arguments.iter().find_map(|argument| argument.strip_prefix("--soundfont=")).unwrap_or_default().to_string(),
        scale: scale.unwrap_or(DEFAULT_SCALE).clamp(1, 6),
        fullscreen: has("--fullscreen"),
        // Off unless asked or saved (user, 2026-12-11, with the launcher's VSync row). Every
        // earlier save wrote `vsync=1`, so those players keep On.
        vsync: has("--vsync=on"),
        resolution: arguments
            .iter()
            .find_map(|argument| size_from(argument.strip_prefix("--resolution=")?))
            .unwrap_or((0, 0)),
        processor: has("--drawing=processor"),
        xdg: host::launcher::xdg_on(),
        skip_launcher: false,
        switches: game.switches.iter().map(|(name, _, _)| has(name)).collect(),
        renderer: arguments.iter().find_map(|argument| find_choice(game.renderers, argument.strip_prefix("--renderer=")?)).unwrap_or(0),
        language: arguments.iter().find_map(|argument| find_choice(game.languages, argument.strip_prefix("--language=")?)).unwrap_or(0),
        mods: game.mods.iter().map(|(file, _, on, _)| {
            let named = |prefix: &str| arguments.iter().any(|argument| argument.strip_prefix(prefix).is_some_and(|name| name.eq_ignore_ascii_case(file)));
            if named("--mod-off=") { false } else if named("--mod-on=") { true } else { *on }
        }).collect(),
    }
}

/// Runs the game on a thread with a host stack deep enough for its calls.
pub fn run(game: &'static Game) {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    host::launcher::choose_folders(game, &arguments);
    crate::runlog::start(game.title, game.version, || host::launcher::settings_folder(game));
    report_crashes(game.title);
    let mut settings = settings_from_arguments(game, &arguments);
    host::launcher::snapshot(game, &settings);
    // The port's keys as the player set them, with or without the launcher.
    host::launcher::load_hotkeys(game);
    if host::launcher::wanted(&arguments) {
        // The launcher guesses no folder: it shows the one saved last time, or none to choose.
        if !arguments.iter().any(|argument| !argument.starts_with("--")) {
            settings.folder = String::new();
        }
        // A player starts in fullscreen unless they chose a window before
        // (the saved setting wins) or asked for one with `--window`.
        settings.fullscreen = !arguments.iter().any(|argument| argument == "--window");
        if !host::launcher::skipped(game, &arguments, &mut settings) {
            match host::launcher::show(game, settings) {
                host::launcher::Outcome::Start(chosen) => settings = chosen,
                host::launcher::Outcome::Quit => std::process::exit(0),
                host::launcher::Outcome::Unavailable(unchanged) => settings = unchanged,
            }
        }
    }
    // The graphics code reads these when the game opens its window.
    std::env::set_var("RECOMP_SCALE", settings.scale.to_string());
    if settings.fullscreen {
        std::env::set_var("RECOMP_FULLSCREEN", "1");
    }
    // Only ever set: the player's own RECOMP_NO_VSYNC wins, as it does for tests.
    if !settings.vsync {
        std::env::set_var("RECOMP_NO_VSYNC", "1");
    }
    if settings.resolution != (0, 0) {
        std::env::set_var("RECOMP_RESOLUTION", format!("{}x{}", settings.resolution.0, settings.resolution.1));
    }
    // The player's own RECOMP_GLIDE wins, as it does for tests.
    if settings.processor && std::env::var_os("RECOMP_GLIDE").is_none() {
        std::env::set_var("RECOMP_GLIDE", "cpu");
    }
    let command: &'static str = Box::leak(command_with_choices(game, &settings).into_boxed_str());
    let Settings { folder, disc, soundfont, switches, mods, .. } = settings;
    host::midi::choose_bank(&soundfont);
    // The launcher unpacked or copied what was chosen already, and this finds that copy;
    // with no launcher, it's done here.
    let folder = playable_folder(game, &folder, &mut |_, _| {}).unwrap_or_else(|problem| {
        crate::runlog::line(&problem);
        host::video::show_error(game.title, &problem);
        std::process::exit(1);
    });
    crate::runlog::line(&format!("game folder: {folder}"));
    if let Err(text) = check_files(game, &folder) {
        crate::runlog::line(&text);
        host::video::show_error(game.title, &text);
        std::process::exit(1);
    }
    // An installed DOS copy runs with its disc as the CD drive.
    let disc = if installed_without_disc(game, &folder) {
        match playable_disc(game, &disc, &mut |_, _| {}) {
            Ok(disc) => {
                crate::runlog::line(&format!("disc folder: {}", disc.display()));
                Some(disc)
            }
            Err(problem) => {
                let text = format!("{folder} is a copy of {} installed to a hard disk, and the game reads the rest from its disc.\n\n{problem}.\n\nChoose the disc in the launcher's CD row: a disc image, the mounted disc, or a folder of its files.", game.title);
                crate::runlog::line(&text);
                host::video::show_error(game.title, &text);
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let thread = std::thread::Builder::new().name("game".into()).stack_size(HOST_STACK).spawn(move || start(game, folder, disc, switches, mods, command));
    if thread.expect("couldn't start the game's thread").join().is_err() {
        std::process::exit(1);
    }
}
