# Changelog

Newest first. Each version has a tag `v<version>`, and `./changes.sh <old> <new>` shows the full diff between two of them.

## 0.9-beta (2026-12-28)

- **Higher resolutions for the Windows release**, in the original's 4:3 shape: 800x600, 960x720 or 1280x960 show more of the battlefield, with the panel, the menus, the factory windows and the messages as large as before. The launcher's new *Resolution* row on the Graphics tab picks the size; the original's 640x480 stays the default.
- **640x480 for the DOS release**, instead of 640x400: missions show 22% more of the battlefield, and their picture is sharper. The same row picks it; 640x400 stays the default.
- **Saves name themselves**, in both releases: choose an empty slot and the name field already holds the date and time, such as *28 Dec 14:32*, so you can save with only a controller. Type, and your name takes its place. A name you typed stays when you save over it.
- **Save and load with the D-pad and A**, in both releases: choose a slot with the D-pad and press **A** for *Ok*. Before, **A** clicked where the pointer stood, which mostly closed the page without saving.
- **The arrow keys on the save and load pages show the name of each slot**, in both releases. Before, the field kept the last slot's name, and a save got that one; in the DOS release they also typed digits into it.
- **VSync is on F12 now, not F7**, in both releases: the Windows release keeps places on the map on F6 to F9, and the port took F7 away from it. Settings saved by an earlier version change too. If Steam takes its screenshots with F12, move one of the two; the port's keys are on the launcher's *Hotkeys* tab.
- **Windows release: the Music, Effects, Detail and Gamma sliders of the title screen work.** Before, they moved, but the game didn't take over what you set.
- **Windows release: a sound that starts right after loading keeps its beginning.** Up to a quarter of a second of it could be missing.
- **A full disk no longer leaves a broken save behind**, in both releases: the game goes on and shows *Not saved: the disk is full*. A save you were overwriting is lost, so free some space and save again before you quit.
- **Steam Deck: the on-screen keyboard no longer opens by itself** when the game starts.
- Windows release: the menu bar (Alt, or Back on a controller) opens only on the title screen now. During a mission the game ignored whatever was picked there; its own menu has *Load Game* and *Quit Game*.
- **Windows release: the menu bar comes back after you set *Movie Detail*.** Before, it stayed away until you pressed Alt or Back, and the title screen seemed to hang.
- *Scroll with arrows / D-pad* moved from the launcher's Main tab to the Advanced tab. Your choice is kept.
- Disc images made with Alcohol 120% that hold subchannel data can be read.
- If the game stops with an error or a message of its own, `z-rust.log` says more about why.

## 0.8-beta (2026-12-17)

- **Scroll the battlefield with the arrow keys or the controller's D-pad**, in both releases and also diagonally, at the speed of scrolling at the screen's edge. The launcher's new *Scroll with arrows / D-pad* row in the Main tab turns it off. While it's on, the Up and Down keys no longer page through the game's messages.
- **The game's own keys on the controller**, in both releases, in a mission: Start opens the game's menu, X deselects a unit or selects the last one again, Y groups the units on screen, LB goes to the next unit under attack, a click of the left stick to your fort and a click of the right stick to the next robot. Outside a mission Start stays Escape.
- **DOS release: the controller's sticks, Start button and D-pad work.** The sticks move the pointer, Start is Escape and the D-pad the arrow keys, as in the Windows release; until now the DOS game never got them.
- **Windows release: the controller's sticks work in the menu bar and the option pages**, as the D-pad does.
- **DOS release: the game no longer hangs now and then when the intro is skipped with Escape.** If a DOS game ever stops responding, `z-rust.log` now says where.
- **Windows release: the videos keep one size from start to end**, and so do the screens between them (YOU WON, the level's name). Before, a video with a dark first scene started larger and then shrank.
- **The launcher has tabs:** Main, Graphics, Sound, Hotkeys and Advanced, changed with LB and RB, Q and E, Page Up and Page Down, Ctrl+Tab or a click. *Skip launcher next time* and *Files kept* are on the Advanced tab, *Music bank* on the Sound tab.
- **VSync is off by default now**, for a little less input delay, and has a row on the launcher's Graphics tab as well as F7. If you see tearing, turn it on. Settings saved by an earlier version keep what they had.
- The launcher saves your choices when you quit it too, not only when you start the game, and a disc image you picked stays the chosen one.
- Each release and language you start from a disc gets a folder of its own, so a French disc no longer starts a German copy, for example. Folders from earlier versions keep being used, with their saves.
- The frame counter (F10) is new: the frame rate in large numbers, the average frame time and a graph of the last 60 frames, sharp at any window size.
- Windows release: the chosen button in a dialog has its words lit in blue, where a line used to run through them.
- `./regenerate.sh` works for this game. It takes one or more folders, finds each of the game's programs in them by SHA-256 (also inside a `Z.PAC` there, where the DOS discs keep the DOS program), checks every program it finds against its folder in `programs/`, and lists the other as not checked, so the Windows 95 folder or the DOS disc alone is enough. `./changes.sh` gives a line for each program instead of the translated code.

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
