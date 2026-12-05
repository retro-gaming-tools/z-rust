# Changelog

Newest first. Each version has a tag `v<version>`, and `./changes.sh <old> <new>` shows the full diff between two of them.

## 0.71-beta (2026-12-05)

- **The French releases work,** both the Windows 95 disc (with the Expansion Kit) and the DOS disc, with French menus, texts and speech ([issue #4](https://github.com/retro-gaming-tools/z-rust/issues/4)).
- **Other translations may work too:** a release whose program differs from a supported one only in its data is now accepted as untested. The launcher warns about it; please report how it plays, with `z-rust.log`.
- The DOS release starts in the language of its disc's videos: German, English or French, and a Spanish or Italian disc would start in its language (not tried). The Windows 95 release's menus and dialogs follow the language of its disc.
- When a program is refused, `z-rust.log` now says why.

## 0.7-beta (2026-12-05)

- **Scratching and crackling in the sound is fixed,** above all in the DOS release: the port made about 1% less sound than the sound card played, which left tiny gaps all the time. It's been so since the first release.
- **DOS release: the music is now the arrangement written for General MIDI.** The disc holds one per kind of sound card, and the port played the one the game uses for Tandy, PC speaker and ESFM sound. Instruments, and how loud the pieces are against the sound effects, differ from before.
- **DOS release: less echo on the music.** Before each piece the game turns the sound card's reverb almost off; the port lost that setting, so the menu, win, lose and battle pieces and some mission music played with more reverb than the game sets.
- **Your own SoundFont for the music**, in both releases: the launcher's *Advanced settings... > Music bank* picks a `.sf2` file, and `--soundfont=PATH` on the command line does too. The built-in bank stays the default ([issue #3](https://github.com/retro-gaming-tools/z-rust/issues/3)).
- Launcher texts that ran off the window or lost their beginning are shown whole, such as on the *Hotkeys...* page.
- **F7** turns VSync off and on while you play, with a short note saying which, and the choice is kept for the next start. It's on by default, as before. The key can be moved on the launcher's *Hotkeys...* page, and `--vsync=off` or `--vsync=on` on the command line works too.
- Starting in fullscreen no longer shows the game for a moment as a window first, and the first pictures are placed for the full screen from the start.
- The launcher shows error messages in full, on a page of their own, where it used to cut them to one line, with a button that copies the message to the clipboard. *Start game* shows the message again.
- A change of the *Files kept* row counts at once: a disc unpacked or copied right after it no longer goes to the old place.
- **The middle mouse button works,** in both releases. It does what the Space key does.
- **Controller buttons can be hotkeys:** the launcher's *Hotkeys...* page takes a controller button as well as a key (B cancels). In the game, a button used as a hotkey no longer reaches the game.
- Several ports can share one folder: disc images and read-only game folders now go into `z-rust-game` (`z-rust-game-zed` for DOS discs) beside the program. A `game` or `game-zed` folder from an earlier version keeps being used, with its saves. A crash is now written to `z-rust.log` only, not to a `recomp-crash.log` as well.

## 0.62-beta (2026-11-27)

- An installed DOS copy works with its disc: the launcher shows a CD row for it, where you choose the disc (an image, a drive or a folder). The game sees the installed folder as C: and the disc as E:.
- The settings and the log are named after the program (`z-rust.settings.ini`, `z-rust.log`), so two ports in one folder keep their own. Settings saved by earlier versions in `settings.ini` are still read.

## 0.61-beta (2026-11-26)

- The README lists each supported release (system, language) with the full SHA-256 of its program, and how to check your own copy. Any dump of a supported disc works: only the program file is checked, not the disc image. `recomp.log` records the program's SHA-256.
- Fixed the detection of some disc images.
- `recomp.log` records the command line the port was started with.
- The launcher can be skipped next time, and the port's hotkeys can be remapped or turned off in its new Hotkeys row.
- The launcher's title bar has orange lamps instead of stripes.

## 0.6-beta (2026-11-24)

- Linux: the settings, `recomp.log` and unpacked discs can be kept in the XDG folders (`~/.config/z-rust`, `~/.local/share/z-rust`) instead of beside the program, with the launcher's Advanced row "Files kept" or `--xdg` ([issue #1](https://github.com/retro-gaming-tools/z-rust/issues/1)). Beside the program stays the default.
- A real CD or DVD in a drive can be chosen as the game: a mounted disc is read like a disc image. A read-only game folder is copied beside the program first.
- Disc images, drives and read-only folders are read by one shared part of the runtime.

## 0.51-beta (2026-11-22)

- A folder that holds only a disc image can be chosen as the game.
- `recomp.log` beside the program records the launcher's steps and any crash, to attach to an issue. The run before's is kept as `recomp-previous.log`.
- Fixed a memory bug that could cut data short when the game resized a block of memory.
- The README lists the supported versions and known limits in the same form as the other ports.
- The licence and README now name `programs/` as the translated game code, which the licence excludes. They named `src/code/`, which this port doesn't use.

## 0.5-beta (2026-11-20)

The first public release.
