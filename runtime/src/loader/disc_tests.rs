//! Telling an installed DOS copy from one that holds its disc, and finding a
//! disc chosen as a folder or by a file in it (no game data: empty files).

use super::{disc_for, disc_target, game_copy, holds_disc, own_folder_name};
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
    // A copy of a read-only folder, the same way.
    assert_eq!(game_copy(&beside, |_| false), (beside.join(&own), false));
    assert_eq!(game_copy(&beside, |folder| folder == beside.join("game")), (beside.join("game"), true));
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
