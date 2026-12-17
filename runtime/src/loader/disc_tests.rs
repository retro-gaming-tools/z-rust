//! Telling an installed DOS copy from one that holds its disc, and finding a
//! disc chosen as a folder or by a file in it (no game data: empty files).

use super::{disc_for, disc_target, game_copy, holds_disc, own_folder_name, same_source};
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("recomp-disc-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"").unwrap();
}

/// A game with no programs: what these tests look at is only the disc's files.
static GAME: super::Game = super::Game {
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

fn game() -> &'static super::Game {
    &GAME
}

#[test]
fn a_disc_goes_into_a_folder_named_after_the_program() {
    let beside = folder("own");
    let own = own_folder_name();
    assert_eq!(own, format!("{}-game", crate::host::launcher::program_name()));
    // Another port's `game` doesn't matter.
    std::fs::create_dir_all(beside.join("game")).unwrap();
    assert_eq!(disc_target(&beside, "", |_| false), beside.join(&own));
    assert_eq!(disc_target(&beside, "-zed", |_| false), beside.join(format!("{own}-zed")));
    // The port's folder holds another disc: the next one.
    std::fs::create_dir_all(beside.join(format!("{own}-zed"))).unwrap();
    assert_eq!(disc_target(&beside, "-zed", |_| false), beside.join(format!("{own}-zed-2")));
}

#[test]
fn a_folder_holding_the_disc_stays_in_use() {
    let beside = folder("kept");
    let own = own_folder_name();
    // One an earlier build made, with its saves.
    let earlier = beside.join("game-zed-2");
    std::fs::create_dir_all(&earlier).unwrap();
    assert_eq!(disc_target(&beside, "-zed", |folder| folder == earlier), earlier);
    // The port's own folder comes first when both hold it.
    let mine = beside.join(format!("{own}-zed"));
    std::fs::create_dir_all(&mine).unwrap();
    assert_eq!(disc_target(&beside, "-zed", |_| true), mine);
    // A copy of a read-only folder, the same way; earlier builds' copies had no ending.
    let free = folder("copies");
    assert_eq!(game_copy(&free, "", |_| false), (free.join(&own), false));
    std::fs::create_dir_all(free.join("game")).unwrap();
    assert_eq!(game_copy(&free, "-zed", |folder| folder == free.join("game")), (free.join("game"), true));
    // The port's folder holds another release: the next one.
    std::fs::create_dir_all(free.join(&own)).unwrap();
    assert_eq!(game_copy(&free, "", |_| false), (free.join(format!("{own}-2")), false));
}

/// Two releases with the same file names, as the German and French discs.
fn release(name: &str, text: &str) -> PathBuf {
    let release = folder(name);
    std::fs::write(release.join("WINZ.EXE"), b"program").unwrap();
    std::fs::create_dir_all(release.join("Z")).unwrap();
    std::fs::write(release.join("Z").join("TEXT.DAT"), text).unwrap();
    std::fs::write(release.join("Z").join("SAVE0.Z95"), b"empty").unwrap();
    release
}

fn source(folder: &Path) -> (String, Vec<(String, u64)>) {
    let files = crate::host::disc::folder_files(folder);
    (crate::host::disc::fingerprint(files.iter().cloned()), files)
}

#[test]
fn a_copy_says_what_it_was_copied_from() {
    let (german, french) = (release("source-german", "deutscher Text"), release("source-french", "le texte en francais"));
    let copies = folder("source-copies");
    let copy = copies.join("copy");
    crate::host::disc::copy_folder(&german, &copy, &mut |_, _| {}).unwrap();
    let (german_source, german_files) = source(&german);
    let (french_source, french_files) = source(&french);
    assert_ne!(german_source, french_source);
    assert!(same_source(&copy, &german_source, &german_files));
    assert!(!same_source(&copy, &french_source, &french_files));
    // Saves the game writes later don't change what it was copied from.
    std::fs::write(copy.join("Z").join("SAVE0.Z95"), b"a saved game").unwrap();
    assert!(same_source(&copy, &german_source, &german_files));
}

#[test]
fn an_earlier_builds_copy_counts_by_its_files_and_sizes() {
    let german = release("earlier-german", "deutscher Text");
    let french = release("earlier-french", "le texte en francais");
    let (german_source, german_files) = source(&german);
    let (french_source, french_files) = source(&french);
    // A copy with no note of its source, as earlier builds made, with a save the game wrote.
    let earlier = release("earlier-copy", "deutscher Text");
    std::fs::write(earlier.join("Z").join("SAVE0.Z95"), b"a saved game").unwrap();
    assert!(!same_source(&earlier, &french_source, &french_files));
    assert!(same_source(&earlier, &german_source, &german_files));
    // It's noted now: the French files are no longer even looked at.
    assert_eq!(crate::host::disc::copied_from(&earlier, &german_source), Some(true));
    assert_eq!(crate::host::disc::copied_from(&earlier, &french_source), Some(false));
}

#[test]
fn installed_files_alone_are_no_disc() {
    let installed = folder("installed");
    touch(&installed.join("ZED.EXE"));
    touch(&installed.join("GSPRITES.RSC"));
    assert!(!holds_disc(&installed));
}

#[test]
fn disc_files_are_found_in_any_case_and_beside_the_program() {
    let disc = folder("disc");
    touch(&disc.join("z").join("main.pac"));
    assert!(holds_disc(&disc));
    // A copy of the disc with the installed files one folder down.
    let below = disc.join("INSTALL");
    std::fs::create_dir_all(&below).unwrap();
    assert!(holds_disc(&below));
}

#[test]
fn a_disc_chosen_by_a_file_in_it_is_its_folder() {
    let disc = folder("chosen");
    touch(&disc.join("Z").join("MAIN.PAC"));
    touch(&disc.join("SPRITES.RSC"));
    let picked = disc.join("SPRITES.RSC").display().to_string();
    assert_eq!(disc_for(game(), &picked), Ok(disc.display().to_string()));
}

#[test]
fn a_dos_discs_language_is_its_logo_videos() {
    let switch = |held: &'static str| super::dos_language(|file| file == held).map(|language| language.switch);
    assert_eq!(switch("CUTS/G_LOGO.JV"), Some("/ger"));
    assert_eq!(switch("CUTS/E_LOGO.JV"), Some("/eng"));
    assert_eq!(switch("CUTS/F_LOGO.JV"), Some("/fre"));
    assert_eq!(switch("CUTS/S_LOGO.JV"), Some("/spa"));
    assert_eq!(switch("CUTS/I_LOGO.JV"), Some("/ita"));
    assert_eq!(switch("CUTS/F_INTRO.JV"), None);
    // The program is started in the disc's language, or else in English.
    let disc = folder("french");
    touch(&disc.join("cuts").join("f_logo.jv"));
    assert_eq!(super::dos_arguments(&disc.display().to_string()), "/CD:E /fre");
    assert_eq!(super::dos_arguments(&folder("silent").display().to_string()), "/CD:E /eng");
}

#[test]
fn a_windows_discs_language_is_its_speech_file() {
    let named = |held: &'static [&str]| super::windows_language(|file| held.contains(&file)).map(|language| language.windows);
    assert_eq!(named(&["Z/SHEADFF.EXP"]), Some(0x40c));
    assert_eq!(named(&["Z/SHEADFG.EXP"]), Some(0x407));
    // English is looked for first, as the program does.
    assert_eq!(named(&["Z/SHEADFF.EXP", "Z/SHEADFX.EXP"]), Some(0x409));
    assert_eq!(named(&["Z/MAIN.EXP"]), None);
}

#[test]
fn a_folder_without_the_disc_is_refused() {
    let other = folder("other");
    touch(&other.join("README.TXT"));
    assert!(disc_for(game(), &other.display().to_string()).is_err());
}
