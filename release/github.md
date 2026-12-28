Z Recompiled: Z (The Bitmap Brothers, 1996) as a native Windows and Linux program, translated statically from the original into Rust, on a runtime built on SDL3. The coding was done by AI (Claude, by Anthropic). The testing was done by a human.

**You need your own copy of Z**: the English or French Windows 95 release, or the English, German or French DOS release. Other translations may work (see the README). The Steam release isn't supported. No game data is included.

## Changes in 0.9-beta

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

The full history is in `CHANGELOG.md`.

## Downloads

- `z-rust-0.9-beta-windows-x64.zip`: unzip anywhere and start `z-rust.exe`. Windows may warn that the program is from an unknown publisher, because it isn't code-signed: choose "More info", then "Run anyway".
- `z-rust-0.9-beta-linux-x64.AppImage`: make it executable and start it.
- `z-rust-0.9-beta-SHA256SUMS.txt`: checksums of both.

In the launcher, pick your disc image or any file of the game, or drop it onto the window. You don't install the game: an image is unpacked once beside the program.

## Status

This is an early release. Both original programs, the Windows 95 and the DOS one, are recompiled and play as their own programs. If something doesn't work, please open an issue and attach `z-rust.log` from beside the program. The README lists what's supported and the known limits.

## Checking these files

GitHub built these files from the tagged source with `./build.sh`, in the workflow run linked to this release. Each file has a provenance attestation:

    gh attestation verify <file> --repo retro-gaming-tools/z-rust

You can also build the release yourself with `./build.sh`.

## Legal

This is a fan project. It isn't affiliated with or endorsed by the rights holders of Z. The recompiler, runtime, mods and build are MIT-licensed. The translated game code isn't licensed, because it belongs to the game's rights holders.
