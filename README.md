# Z, recompiled

A native Windows and Linux version of Z, made by translating the game's original programs statically into Rust, on a new runtime built on SDL3. The version is in `VERSION`, and releases are at https://github.com/retro-gaming-tools/z-rust/releases.

The coding was done by AI (Claude, by Anthropic). The testing was done by a human.

**No game data is included.** You need Z by the Bitmap Brothers: the English or French Windows 95 release, or the English, German or French DOS release (the Steam release isn't supported). The program reads the game's files from your copy when it starts, and checks every program file by SHA-256 before it runs.

## Enhancements

- **Native on Windows and Linux** (AppImage), for both the Windows 95 and the DOS release: no DOSBox, Wine or compatibility settings.
- **Controller support**: play both releases with a gamepad, whose sticks move the pointer ([controls](#controller)).
- **Higher resolutions for the Windows release**, in the original's 4:3 shape: 800x600, 960x720 or 1280x960 show more of the battlefield, with the panel, the menus, the factory windows and the messages as large as before. The launcher's *Resolution* row picks the size.
- **640x480 for the DOS release**, instead of 640x400: missions show 22% more of the battlefield, and their picture is sharper, as its lines are no longer stretched to 4:3. The same row picks it.
- **Scroll with the arrow keys or the D-pad**, in both releases, beside the original's screen edges, right button and small map. The launcher's *Scroll with arrows / D-pad* row in the Advanced tab turns it off.
- **The game's own keys on the controller**, in both releases: its menu, deselecting a unit, grouping the units on screen, the next unit under attack, the next robot and the way back to the fort each have a button in a mission ([controls](#controller)).
- **Saves name themselves**, in both releases: choose an empty slot and the name field already holds the date and time, such as *28 Dec 14:32*, so you can save with only a controller. Type, and your name takes its place. The list shows the level in front of the name, as always, and a name you typed stays when you save over it.
- **No installation or set-up**: pick a disc image, a real CD or a folder. The DOS release needs no sound, video or mouse driver set-up, and starts with SVGA on.
- **Fullscreen or window**, switched with F11 at any time, with the Windows release's videos and the screens between them (YOU WON, the level's name) shown as large as the screen holds, at one size from start to end (the black bars some scenes have are the videos' own).
- **Music without a MIDI device**: the port plays it on a built-in sound bank, or on a SoundFont (`.sf2`) of yours. The DOS release plays the arrangement written for General MIDI.
- **Your old game comes along**: saves made with the original load, and an installed DOS copy keeps its options, saves and high scores.
- **A launcher** in the look of the game's menus, which finds and checks your game files.
- **VSync on or off**, in the launcher's Graphics tab or with F12 while you play.

## The launcher

![The launcher](release/launcher.png)

The launcher opens before the game. Your choices are saved in `z-rust.settings.ini` when you start the game or quit the launcher, beside the program (beside the `.AppImage` file on Linux; see *Files kept* under the *Advanced* tab), and `--play` on the command line skips the launcher.

The settings are on tabs along the top: **Main**, **Graphics**, **Sound**, **Hotkeys** and **Advanced**. Change tab with LB and RB on a controller, Q and E, Page Up and Page Down, Ctrl+Tab (with Shift to go back), or a click on the tab. Escape or B goes back to *Main*, and leaves the launcher from there. *Start game* and *Quit* stay at the bottom of every tab.

**Main**

- **Game files** (information only): where your copy of the game is, and which version was found, or what's missing.
- **Choose folder...**: pick a folder in a dialog. You can also drop a folder or disc image onto the window.
- **Choose a disc image or game file**: pick a disc image (`.iso`, `.bin`, `.img`, `.mdf`, `.cue`, `.ccd`) or any file of the game.
- **CD** (only for an installed DOS copy, which needs its disc as the game's CD drive): the disc image or folder to use.

**Graphics**

- **Resolution**: how much of the battlefield you see. With the Windows release, *640 x 480* is the original's view; *800 x 600* shows 1.6 times as much, *960 x 720* 2.3 times and *1280 x 960* 4 times. Units and buildings get smaller on the screen, as Z's pictures come in one size, while the panel, the bar, the menus, the factory windows and the messages keep theirs. Seeing more makes the game a little easier. The title, its menus and the videos stay as they are. With the DOS release, the row offers *640 x 400*, the original's view, and *640 x 480*, which shows 22% more; it counts for missions with SVGA on. `--resolution=960x720` on the command line does the same, also with `--play`.
- **Display**: *Window* or *Fullscreen*.
- **VSync**: *Off* by default; *On* shows each picture at the screen's refresh, so none is torn. The same as F12 in the game.

**Sound**

- **Music bank**: the sound bank the MIDI music plays on, in both releases: *Built in* (GeneralUser GS) or a SoundFont 2 file of yours. Enter or a click picks an `.sf2` file; Delete, Backspace or X on a controller goes back to the built-in bank. A file that can't be used is refused with the reason. If the chosen file is gone or no longer loads, the game starts with the built-in bank, and `z-rust.log` says why. `--soundfont=PATH` on the command line picks a bank too, also with `--play`, which doesn't read the saved settings.
  - **Where to get a SoundFont:** any General MIDI `.sf2` file works. Two free ones were tried with the DOS release: **FluidR3 GM**, which played louder than the built-in bank, and **MuseScore_General**, which played about as loud.
    - FluidR3 GM is packaged by Linux distributions. Arch: `sudo pacman -S soundfont-fluid`, file `/usr/share/soundfonts/FluidR3_GM.sf2`. Debian and Ubuntu: `sudo apt install fluid-soundfont-gm`, file `/usr/share/sounds/sf2/FluidR3_GM.sf2`. Fedora has a package `fluid-soundfont-gm` too.
    - MuseScore_General, for Windows or any system: [MuseScore_General.sf2](https://ftp.osuosl.org/pub/musescore/soundfont/MuseScore_General/MuseScore_General.sf2) (about 210 MB, MIT license), linked from the [MuseScore handbook](https://musescore.org/en/handbook/soundfonts-and-sfz-files). Take the `.sf2`, not the `.sf3`.

**Hotkeys**

- Change the port's own keys (frame counter, fullscreen, VSync, listed in the order of their keys): choose a row, press the new key or controller button (B or Escape cancels); Delete, Backspace or X turns a hotkey off, and *Reset to defaults* brings back F10, F11 and F12. While a row waits for its key, every key and button is taken for it, so the tab keys can be chosen as hotkeys too.

**Advanced**

- **Scroll with arrows / D-pad**: *On* by default, for both releases. In a mission the arrow keys and the controller's D-pad scroll the battlefield, two at once diagonally, at the speed of scrolling at the screen's edge. The Up and Down keys then no longer page through the game's messages. *Off* gives the keys back to the original. `--mod-off=arrow_scroll` on the command line turns it off too.
- **Skip launcher next time**: *On* starts the game straight away from then on. `--launcher` on the command line, or Shift held while the port starts, brings the launcher back.
- **Files kept** (Linux only): *Beside program* (the default: `z-rust.settings.ini`, `z-rust.log` and unpacked discs beside the `.AppImage`) or *Home (XDG)* (`~/.config/z-rust` for the settings, `~/.local/share/z-rust` for the log and unpacked discs, for AppImage managers that keep all AppImages in one folder). `--xdg` on the command line does the same. A change counts at once and saves the settings; files already there aren't moved, and the running program's log stays where it was opened.

When something is wrong with the game files, or an installed copy's CD can't be used, or unpacking or copying a disc fails, the whole message is shown on a page of its own (Up and Down or the wheel scroll a long one); *Start game* shows it again. *Copy to clipboard* on that page (or C, or X on a controller) copies the message with the version number, to paste into a report; on Linux, paste it before closing the launcher unless your desktop keeps a clipboard history.

The launcher works with the mouse, the keyboard (arrow keys to choose and change, Enter to confirm, Escape to go back or quit) and a controller (d-pad to choose and change, A to confirm, Start to start the game, B to go back or quit, LB and RB to change tab).

In the game, **F11** switches between fullscreen and a window, and **F10** shows or hides a frame counter. The port starts in fullscreen unless the launcher's Display row says Window. **F12** turns VSync off and on, with a short note saying which: on shows each picture at the screen's refresh, so none is torn; off (the default) shows it at once, for a little less input delay, and it can tear (turn it on if you see tearing). The choice is kept for the next start, and `--vsync=off` or `--vsync=on` on the command line sets it too. **The hotkeys belong to the port**: the game never sees them, so they can't be used for anything in the game (up to 0.8-beta VSync was on F7, one of the four keys, F6 to F9, that keep places on the map in the Windows release). Move or turn them off on the launcher's *Hotkeys* tab if you need those keys.

## Supported versions

Z came as two programs: the Windows 95 release (`WINZ.EXE`) and the DOS release (`ZED.EXE`). The port carries both, and each plays as its own program, the way it did on its own system. It checks the one it starts by SHA-256:

| Release | System | Language | Program | SHA-256 of the program |
|---|---|---|---|---|
| Windows 95 disc | Windows 95 | English (menus also in German, French, Italian, Spanish) | `Z/WINZ.EXE` (1998-03-02, 2,016,256 bytes) | `9d2f373083342e76603ad3ff155c7cd557d0d7ba5fb1b6e4b7923d7739ebb25e` |
| French Windows 95 disc, with the Expansion Kit | Windows 95 | French | `Z/WINZ.EXE` (2,016,256 bytes) | `feab885dd04f5ee76a53d89e14f73847049e7bfa335cbdcb4e9ba26c233bf22e` |
| European DOS disc | DOS | English | `ZED.EXE` (inside `Z.PAC`, 2,316,209 bytes) | `5d61461181ae0c0b4b718c9f7dab61d027f623e4d5ce02b0b79047d80e36979b` |
| German DOS disc, also the 1997 budget disc | DOS | German | `ZED.EXE` (inside `Z.PAC`, 2,316,209 bytes) | `5d61461181ae0c0b4b718c9f7dab61d027f623e4d5ce02b0b79047d80e36979b` |
| French DOS disc | DOS | French | `ZED.EXE` (inside `Z.PAC`, 2,316,209 bytes) | `5d61461181ae0c0b4b718c9f7dab61d027f623e4d5ce02b0b79047d80e36979b` |

Each comes as a disc image (`.iso`, `.bin`, `.img`, `.mdf`, `.cue`, `.ccd`), a real disc, or the disc's files. The DOS discs carry the same program; the port starts it in German, English or French to match the disc, and would start a Spanish or Italian one in its language (not tried). The Windows 95 release chooses its language from the disc's files itself, and its menus and dialogs follow.

**Other translations may work too.** The port also accepts a release whose program differs from a supported one only in its data: its code, and every place in its data that points into that code, must be the same. The launcher then shows a warning for such a release. Please [report how it plays](https://github.com/retro-gaming-tools/z-rust/issues), with `z-rust.log`.

Not supported, as known so far:

| Release | System | Program | SHA-256 of the program |
|---|---|---|---|
| Steam release | Windows | its own program | — |
| DOS copies installed to a hard disk, with `Z.BAT` starting `ZED.EXE /CD:C` (found online) | DOS | `ZED.EXE` (2,320,417 bytes) | `3635cb6960637eecd2298a84e8d6bdc4fe571ce88c716d3235151b7964184676` |

Only the program is checked, not the disc image or the other game files, so any dump of a supported disc works, and patches that replace only data files don't change the check. To see your program's value, open a terminal in the folder that holds it (on the disc, `Z` for the Windows 95 release) and run:

- Linux: `sha256sum WINZ.EXE`
- Windows (PowerShell): `Get-FileHash WINZ.EXE`
- Windows (Command Prompt): `certutil -hashfile WINZ.EXE SHA256`

The DOS release's `ZED.EXE` is packed inside `Z.PAC`, so it can't be checked this way: pick the disc or its folder in the launcher, which says whether it found a supported version. Either way, `z-rust.log`, beside the port's program, lists the value of each program the port checked, `ZED.EXE` inside `Z.PAC` too.

**The Steam release doesn't work with this port**: its program is a different one. Nor does any other release whose program's code differs from those above. The launcher says which version it found, or that it found none, and `z-rust.log` says why a program was refused.

## Starting

You don't install the game: its installers don't run on modern systems. In the launcher, pick your disc image or any file of the game in a folder, or drop it on the window. An image is unpacked once into a `z-rust-game` folder beside the program (`z-rust-game-zed` for the DOS release), and every later start finds it by itself; the launcher keeps the image as your choice. Each release and language gets a folder of its own (`z-rust-game-2` and so on), so a French disc never starts a German copy, and each keeps its saves. A `game` or `game-zed` folder that an earlier version made keeps being used for its own disc, with its saves. A real CD or DVD in a drive works the same way: pick the mounted disc's folder or any file on it. A DOS copy you installed to a hard disk years ago works too, with its options, saves and high scores: pick its folder, and the launcher's CD row asks for its disc (an image, the mounted disc, or a folder of its files), which becomes the game's drive E:. The DOS release gets its CD drive and language switch (such as `/CD:E /ger`, `/CD:E /eng` or `/CD:E /fre`) from the port, and needs no sound, video or mouse driver set-up: the port picks the best settings, with SVGA on.

## What works

- Both releases: the intro and logo videos, the menus, cutscenes, missions, saving and loading, sound effects and MIDI music.
- Windows: the game's menu bar and dialogs, drawn by the port in the Windows 95 style, and videos shown as large as the screen holds.
- DOS: SVGA (640x400 or 640x480) and VGA missions, edge scrolling on every side, and scrolling by dragging with the right button.
- The mouse's left, right and middle buttons, in both releases. The middle button does what the Space key does.
- The game runs at its own speed: the Windows release's missions run at 18 frames a second, as the original did.
- Saves made with the original.
- If the disk is full while you save, the game goes on, shows *Not saved: the disk is full*, and leaves no broken save behind. A save you were overwriting is lost, so free some space and save again before you quit.

### Controller

The controller works as the mouse, and in a mission some of its buttons are keys of the game, in both releases:

| Control | Does |
|---|---|
| Left stick | Moves the pointer; in the Windows release's menu bar and option pages, both sticks choose as the D-pad does |
| Right stick | Moves the pointer slowly, for small targets |
| A or RT | Left click |
| B or LT | Right click (in DOS, hold and move to scroll) |
| Start | The game's menu in a mission (M key); Escape everywhere else |
| X | In a mission: deselects the unit, or selects the last one again (Space key) |
| Y | In a mission: makes all your units on screen one group (A key) |
| LB | In a mission: the next unit under attack (F5 key) |
| Left stick click | In a mission: to your fort (Return key) |
| Right stick click | In a mission: the next robot (F1 key) |
| D-pad | Scrolls the battlefield in a mission; arrow keys in menus, and everywhere with *Scroll with arrows / D-pad* off |
| Back | On the title screen, the menu bar with **Quit** (Windows release) |
| RB | Frame counter on and off |

Saving needs no keyboard: press **Start** and choose *Save Game* with the pointer and **A**. Then choose a slot with the D-pad and press **A** to save, or click the slot and *Ok* with the pointer. The name field already holds the date and time. *Load Game* works the same way.

VSync (**F12** on the keyboard) has no button of its own; give it one on the launcher's *Hotkeys* tab. A button you make a hotkey there does only that, also in a mission.

## Known limits

- The game's other keys, such as F2 to F4 (next vehicle, building and gun), P (pause) and Delete (disband a group), have no controller button; those stay on the keyboard.
- Music is General MIDI, on the built-in GeneralUser GS bank or yours, not a Roland MT-32. The DOS release's other arrangements, which its `SETSOUND` chose for a Roland MT-32, Sound Blaster FM, Gravis UltraSound and other cards, can't be chosen.
- A bank of your own has to be a SoundFont 2 (`.sf2`) of up to 1 GB, and all of it is held in memory. DLS files, such as Windows' `gm.dls`, and compressed SF3 files can't be read: convert them to `.sf2` first. 24-bit samples play at 16 bits. The loudness was set for the built-in bank, so another may be louder or quieter against the sound effects.
- No multiplayer.
- The Windows release's level editor, a program of its own, isn't part of the port.
- The DOS release's missions are 640x400, 640x480 or, with SVGA off, 320x200, scaled to the window. Only the Windows release has larger views of the battlefield.
- At 1280x960 the first level's map is a little narrower than the view, which leaves a black strip beside it.
- In the Windows release, Alt (or the controller's Back button) opens the menu bar on the title screen, with **Quit** for fullscreen, where there's no window to close. During a mission, use the game's own menu (the *Menu* button, M or the controller's Start), which has *Load Game* and *Quit Game*.

If something doesn't work, please open an issue and attach `z-rust.log`, which is beside the program (beside the `.AppImage` file on Linux). After starting again, it's `z-rust-previous.log`.

## Why the source is here

So you don't have to trust a download. Everything that makes the release is in this repository:

- `programs/`: the game's code, translated to Rust by the recompiler, a folder for each program, and `src/`, which starts them. Don't edit them by hand: they're regenerated.
- `mods/`: hand-written Rust that replaces some of the game's functions (see below).
- `runtime/`: the hand-written runtime: the CPU state, the Windows and DOS functions the game calls, video, sound and input on SDL3, and the launcher.
- `recompiler/`: the static recompiler that wrote `programs/` and `src/`.
- `build/`, `build.sh`, `regenerate.sh`: the Docker build for the release, and the check that the code matches your game.
- `.github/workflows/build.yml`: GitHub builds the release from a tagged commit, with build provenance.
- `CHANGELOG.md`: what changed in each version, and `changes.sh`, which shows the full diff between two versions.

## Building

You need Docker, and nothing else.

    ./build.sh

This builds an image with pinned tools (Rust, MinGW, SDL3, appimagetool), then the Windows zip and the Linux AppImage, into `dist/`.

## Checking the code against your game

    ./regenerate.sh /path/to/your/game [/another/folder ...]

This builds the recompiler, runs it on your copy of the game with the settings in `recomp.json`, and compares the result with the rest of this repository. The game has a Windows program and a DOS one, and you may have only one of them. The script finds each program by its SHA-256 in the folders you give it, subfolders included, and inside any `Z.PAC` there (the DOS discs' archive, which holds the DOS program), checks every one it finds against its folder in `programs/`, and lists the other as not checked. No difference means the code of the programs you have is exactly what the recompiler makes from them.

## Checking a release

Release files built by GitHub carry a provenance attestation. With the GitHub CLI:

    gh attestation verify <file> --repo retro-gaming-tools/z-rust

It tells you which workflow run and which commit built the file.

## Comparing versions

Each version has a tag `v<version>`, such as `v0.5-beta`.

    ./changes.sh 0.5-beta 0.6-beta > changes.diff

This lists the changelog entries, the commits and the files that changed, then the diff of everything written by hand: the runtime, the mods, the recompiler and the build. The translated code in `programs/` is only summarised, with a line for each program, because a regeneration rewrites much of it. Add `--code` for its full diff.

## Mods

Each `.rs` file in `mods/` is hand-written Rust, and a `pub fn f_XXXXXXXX(cpu: &mut Cpu)` in one replaces the game's function at that address everywhere. The translated original stays callable as `o_XXXXXXXX`. Start a mod file with `use crate::code::*;` and `use recomp_runtime::Cpu;`. A line `//! launcher: LABEL` gives the mod an On/Off row in the launcher (`launcher-off:` for one that starts off, `launcher-advanced:` for one on the advanced page), and its functions then begin with `if !host::mod_enabled(cpu, "FILE") { return o_XXXXXXXX(cpu); }`.

## Licence

The recompiler, the runtime, the mods and the build scripts are under the MIT licence in `LICENSE`.

MIDI music is played by [rustysynth](https://github.com/sinshu/rustysynth) (MIT) with the GeneralUser GS sound bank v2.0.3 by S. Christian Collins (https://www.schristiancollins.com), which is built into the program. Its licence is in `runtime/assets/GeneralUser-GS-LICENSE.txt`.

The launcher's text is drawn in two bitmap fonts that are built into the program: Unscii-16 by Viznut (https://github.com/viznut/unscii, public domain; see `host/assets/Unscii-LICENSE.txt`) and Spleen by Frederic Cambus (https://github.com/fcambus/spleen, BSD 2-Clause; its licence is in `host/assets/Spleen-LICENSE.txt`).

The code in `programs/` is translated from the program files of the original game, including the C runtimes they come with. That code belongs to its rights holders, so no licence is granted for it here. This project isn't affiliated with or endorsed by them. Please buy the game.

Generated for `z` by the recompiler in `recompiler/`.
