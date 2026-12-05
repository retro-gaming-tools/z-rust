Z Recompiled: Z (The Bitmap Brothers, 1996) as a native Windows and Linux program, translated statically from the original into Rust, on a runtime built on SDL3. The coding was done by AI (Claude, by Anthropic). The testing was done by a human.

**You need your own copy of Z**: the Windows 95 release (`WINZ.EXE` dated 1998-03-02) or the German or English DOS release. The Steam release isn't supported. No game data is included.

## Changes in 0.7-beta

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

The full history is in `CHANGELOG.md`.

## Downloads

- `z-rust-0.7-beta-windows-x64.zip`: unzip anywhere and start `z-rust.exe`. Windows may warn that the program is from an unknown publisher, because it isn't code-signed: choose "More info", then "Run anyway".
- `z-rust-0.7-beta-linux-x64.AppImage`: make it executable and start it.
- `z-rust-0.7-beta-SHA256SUMS.txt`: checksums of both.

In the launcher, pick your disc image or any file of the game, or drop it onto the window. You don't install the game: an image is unpacked once beside the program.

## Status

This is an early release. Both original programs, the Windows 95 and the DOS one, are recompiled and play as their own programs. If something doesn't work, please open an issue and attach `z-rust.log` from beside the program. The README lists what's supported and the known limits.

## Checking these files

GitHub built these files from the tagged source with `./build.sh`, in the workflow run linked to this release. Each file has a provenance attestation:

    gh attestation verify <file> --repo retro-gaming-tools/z-rust

You can also build the release yourself with `./build.sh`.

## Legal

This is a fan project. It isn't affiliated with or endorsed by the rights holders of Z. The recompiler, runtime, mods and build are MIT-licensed. The translated game code isn't licensed, because it belongs to the game's rights holders.
