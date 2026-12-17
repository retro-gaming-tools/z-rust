Z Recompiled: Z (The Bitmap Brothers, 1996) as a native Windows and Linux program, translated statically from the original into Rust, on a runtime built on SDL3. The coding was done by AI (Claude, by Anthropic). The testing was done by a human.

**You need your own copy of Z**: the English or French Windows 95 release, or the English, German or French DOS release. Other translations may work (see the README). The Steam release isn't supported. No game data is included.

## Changes in 0.8-beta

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
- `./regenerate.sh`, which checks the translated code against your own copy of the game, works for this game: the Windows 95 folder or the DOS disc alone is enough.

The full history is in `CHANGELOG.md`.

## Downloads

- `z-rust-0.8-beta-windows-x64.zip`: unzip anywhere and start `z-rust.exe`. Windows may warn that the program is from an unknown publisher, because it isn't code-signed: choose "More info", then "Run anyway".
- `z-rust-0.8-beta-linux-x64.AppImage`: make it executable and start it.
- `z-rust-0.8-beta-SHA256SUMS.txt`: checksums of both.

In the launcher, pick your disc image or any file of the game, or drop it onto the window. You don't install the game: an image is unpacked once beside the program.

## Status

This is an early release. Both original programs, the Windows 95 and the DOS one, are recompiled and play as their own programs. If something doesn't work, please open an issue and attach `z-rust.log` from beside the program. The README lists what's supported and the known limits.

## Checking these files

GitHub built these files from the tagged source with `./build.sh`, in the workflow run linked to this release. Each file has a provenance attestation:

    gh attestation verify <file> --repo retro-gaming-tools/z-rust

You can also build the release yourself with `./build.sh`.

## Legal

This is a fan project. It isn't affiliated with or endorsed by the rights holders of Z. The recompiler, runtime, mods and build are MIT-licensed. The translated game code isn't licensed, because it belongs to the game's rights holders.
