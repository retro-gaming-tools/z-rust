//! The launcher from a picked disc image to the folder that runs, and what it
//! saves (as Extreme Assault's: the launcher forgot the image's path, and a
//! copy of one release was started for another). The discs are made here and
//! hold no game data.

use super::*;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const PROGRAM: &str = "windows program";
/// Two releases with the same file names, as Z's German and French discs.
const GERMAN: &[(&str, &str)] = &[("WINZ.EXE", PROGRAM), ("TEXT.DAT", "deutscher Text")];
const FRENCH: &[(&str, &str)] = &[("WINZ.EXE", PROGRAM), ("TEXT.DAT", "le texte en francais")];

/// A small ISO 9660 image holding these files in its top folder.
fn iso(files: &[(&str, &str)]) -> Vec<u8> {
    const SECTOR: usize = 2048;
    fn record(name: &[u8], sector: usize, size: usize, flags: u8) -> Vec<u8> {
        let mut record = vec![0u8; (33 + name.len() + 1) & !1];
        record[0] = record.len() as u8;
        record[2..6].copy_from_slice(&(sector as u32).to_le_bytes());
        record[10..14].copy_from_slice(&(size as u32).to_le_bytes());
        record[25] = flags;
        record[32] = name.len() as u8;
        record[33..33 + name.len()].copy_from_slice(name);
        record
    }
    let mut image = vec![0u8; (19 + files.len()) * SECTOR];
    image[16 * SECTOR + 1..16 * SECTOR + 6].copy_from_slice(b"CD001");
    let top = record(&[0], 18, SECTOR, 2);
    image[16 * SECTOR + 156..16 * SECTOR + 156 + top.len()].copy_from_slice(&top);
    let mut at = 18 * SECTOR;
    for (number, (file, contents)) in files.iter().enumerate() {
        let entry = record(format!("{file};1").as_bytes(), 19 + number, contents.len(), 0);
        image[at..at + entry.len()].copy_from_slice(&entry);
        at += entry.len();
        let data = (19 + number) * SECTOR;
        image[data..data + contents.len()].copy_from_slice(contents.as_bytes());
    }
    image
}

struct Player {
    game: Game,
    root: PathBuf,
    beside: PathBuf,
    /// Saving and loading settings reads and sets the hotkeys, which other tests change.
    _hotkeys: std::sync::MutexGuard<'static, ()>,
}

impl Player {
    fn new(test: &str) -> Player {
        let _hotkeys = hotkeys::list_lock();
        let root = std::env::temp_dir().join(format!("z-launcher-test-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let beside = root.join("program");
        std::fs::create_dir_all(&beside).unwrap();
        recomp_host::settings::set_program_folder_for_tests(Some(beside.clone()));
        let sha256: String = Sha256::digest(PROGRAM.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect();
        let modules = vec![loader::Module { file: "WINZ.EXE", base: 0, sha256: Box::leak(sha256.into_boxed_str()), code: "", pointers: "", program: true, name: "Test release" }];
        let game = Game {
            title: "Test",
            version: "0",
            needs: "a test disc",
            command: "WINZ.EXE",
            switches: &[],
            renderers: &[],
            languages: &[],
            mods: &[],
            modules: Box::leak(modules.into_boxed_slice()),
            tables: &[],
            icon: &[],
            music: &[],
            registry: &[],
            cd: "",
            theme: "",
        };
        Player { game, root, beside, _hotkeys }
    }

    /// A folder with a `.cue` and the ISO 9660 `.bin` it names; returns the `.cue`.
    fn disc(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let folder = self.root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("{name}.bin")), iso(files)).unwrap();
        let cue = folder.join(format!("{name}.cue"));
        std::fs::write(&cue, format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE1/2048\n    INDEX 01 00:00:00\n")).unwrap();
        cue
    }

    fn settings(&self, folder: &Path) -> Settings {
        Settings {
            folder: folder.display().to_string(),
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

    fn pick(&self, settings: &mut Settings, path: &Path) {
        settings.folder = game_place(&self.game, &path.display().to_string());
    }

    /// Start, as the launcher does it and then the loader; returns the folder that runs.
    fn start(&self, settings: Settings) -> PathBuf {
        prepare_start(&self.game, &settings, &mut |_, _| {}, &mut |_, _| {}).unwrap();
        let Outcome::Start(settings) = close(&self.game, settings, true) else { panic!("Start didn't start") };
        PathBuf::from(loader::playable_folder(&self.game, &settings.folder, &mut |_, _| {}).unwrap())
    }

    fn next_launch(&self) -> Settings {
        let mut settings = self.settings(Path::new(""));
        load(&self.game, &mut settings, false);
        settings
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        recomp_host::settings::set_program_folder_for_tests(None);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn contents(folder: &Path, file: &str) -> String {
    std::fs::read_to_string(loader::find_file(&folder.display().to_string(), file).unwrap()).unwrap()
}

/// The image stays the saved choice, and the next start runs in the same copy.
#[test]
fn the_image_path_is_saved_and_used_next_launch() {
    let player = Player::new("saved");
    let german = player.disc("german", GERMAN);
    let mut settings = player.settings(Path::new(""));
    player.pick(&mut settings, &german);
    let runs = player.start(settings);
    assert!(runs.starts_with(&player.beside), "{runs:?}");
    assert_eq!(contents(&runs, "TEXT.DAT"), GERMAN[1].1);

    let again = player.next_launch();
    assert_eq!(Path::new(&again.folder), std::fs::canonicalize(&german).unwrap());
    assert_eq!(player.start(again), runs);
}

/// Two releases with the same file names each get a copy of their own, which
/// keeps its saves (2026-12-05: one release's copy was started for the other).
#[test]
fn images_of_two_releases_keep_their_own_copies() {
    let player = Player::new("releases");
    let (german, french) = (player.disc("german", GERMAN), player.disc("french", FRENCH));
    let mut settings = player.settings(Path::new(""));
    player.pick(&mut settings, &german);
    let german_copy = player.start(settings);
    std::fs::write(german_copy.join("SAVE0.Z95"), "progress").unwrap();

    let mut settings = player.next_launch();
    player.pick(&mut settings, &french);
    let french_copy = player.start(settings);
    assert_ne!(french_copy, german_copy);
    assert_eq!(contents(&french_copy, "TEXT.DAT"), FRENCH[1].1);

    let mut settings = player.next_launch();
    player.pick(&mut settings, &german);
    assert_eq!(player.start(settings), german_copy);
    assert_eq!(contents(&german_copy, "SAVE0.Z95"), "progress");
    assert_eq!(contents(&german_copy, "TEXT.DAT"), GERMAN[1].1);
}

/// A copy an earlier build made, which doesn't say where it came from, stays in
/// use for its own release, with its saves, and isn't taken for another.
#[test]
fn an_earlier_builds_copy_is_kept_for_its_own_release_only() {
    let player = Player::new("earlier");
    let (german, french) = (player.disc("german", GERMAN), player.disc("french", FRENCH));
    let earlier = player.beside.join(loader::own_folder_name());
    std::fs::create_dir_all(&earlier).unwrap();
    for (file, text) in GERMAN {
        std::fs::write(earlier.join(file), text).unwrap();
    }
    std::fs::write(earlier.join("SAVE0.Z95"), "progress").unwrap();

    let mut settings = player.settings(Path::new(""));
    player.pick(&mut settings, &french);
    let french_copy = player.start(settings);
    assert_ne!(french_copy, earlier);
    assert_eq!(contents(&french_copy, "TEXT.DAT"), FRENCH[1].1);

    let mut settings = player.next_launch();
    player.pick(&mut settings, &german);
    assert_eq!(player.start(settings), earlier);
    assert_eq!(contents(&earlier, "SAVE0.Z95"), "progress");
}

/// A row changed and then left with Quit stays changed next time (user, 2026-12-12,
/// in Extreme Assault; Z's launcher kept them only on Start).
#[test]
fn quitting_the_launcher_keeps_the_settings() {
    let player = Player::new("quit");
    let german = player.disc("german", GERMAN);
    let mut settings = player.settings(&german);
    settings.scale = 2;
    assert!(matches!(close(&player.game, settings, true), Outcome::Start(_)));
    let mut settings = player.next_launch();
    assert_eq!((settings.scale, settings.fullscreen), (2, false));
    settings.scale = 4;
    settings.fullscreen = true;
    assert!(matches!(close(&player.game, settings, false), Outcome::Quit));
    let again = player.next_launch();
    assert_eq!((again.scale, again.fullscreen), (4, true));
    assert_eq!(Path::new(&again.folder), std::fs::canonicalize(&german).unwrap());
}

/// Settings are saved and loaded with the hotkeys, one list for all tests: a player here waits
/// for a test that has changed it, and doesn't save that test's keys and load them later.
#[test]
fn a_player_waits_for_the_list_of_hotkeys() {
    let changed = hotkeys::list_lock();
    let (done, finished) = std::sync::mpsc::channel();
    let other = std::thread::spawn(move || {
        let player = Player::new("hotkeys");
        let settings = player.settings(Path::new(""));
        save(&player.game, &settings);
        player.next_launch();
        done.send(()).unwrap();
    });
    assert!(finished.recv_timeout(std::time::Duration::from_millis(300)).is_err(), "it didn't wait");
    drop(changed);
    other.join().unwrap();
    assert!(finished.recv().is_ok());
}
