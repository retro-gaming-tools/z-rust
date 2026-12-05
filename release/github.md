Z Recompiled: Z (The Bitmap Brothers, 1996) as a native Windows and Linux program, translated statically from the original into Rust, on a runtime built on SDL3. The coding was done by AI (Claude, by Anthropic). The testing was done by a human.

**You need your own copy of Z**: the English or French Windows 95 release, or the English, German or French DOS release. Other translations may work (see below). The Steam release isn't supported. No game data is included.

## Changes in 0.71-beta

- **The French releases work,** both the Windows 95 disc (with the Expansion Kit) and the DOS disc, with French menus, texts and speech ([issue #4](https://github.com/retro-gaming-tools/z-rust/issues/4)).
- **Other translations may work too:** a release whose program differs from a supported one only in its data is now accepted as untested. The launcher warns about it; please report how it plays, with `z-rust.log`.
- The DOS release starts in the language of its disc's videos: German, English or French, and a Spanish or Italian disc would start in its language (not tried). The Windows 95 release's menus and dialogs follow the language of its disc.
- When a program is refused, `z-rust.log` now says why.

The full history is in `CHANGELOG.md`.

## Downloads

- `z-rust-0.71-beta-windows-x64.zip`: unzip anywhere and start `z-rust.exe`. Windows may warn that the program is from an unknown publisher, because it isn't code-signed: choose "More info", then "Run anyway".
- `z-rust-0.71-beta-linux-x64.AppImage`: make it executable and start it.
- `z-rust-0.71-beta-SHA256SUMS.txt`: checksums of both.

In the launcher, pick your disc image or any file of the game, or drop it onto the window. You don't install the game: an image is unpacked once beside the program.

## Status

This is an early release. Both original programs, the Windows 95 and the DOS one, are recompiled and play as their own programs. If something doesn't work, please open an issue and attach `z-rust.log` from beside the program. The README lists what's supported and the known limits.

## Checking these files

GitHub built these files from the tagged source with `./build.sh`, in the workflow run linked to this release. Each file has a provenance attestation:

    gh attestation verify <file> --repo retro-gaming-tools/z-rust

You can also build the release yourself with `./build.sh`.

## Legal

This is a fan project. It isn't affiliated with or endorsed by the rights holders of Z. The recompiler, runtime, mods and build are MIT-licensed. The translated game code isn't licensed, because it belongs to the game's rights holders.
