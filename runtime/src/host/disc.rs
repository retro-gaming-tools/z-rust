//! Disc images, real CD and DVD drives and read-only game folders: the shared
//! `recomp-disc` crate (the tool's `tools/recomp/disc`), which every runtime
//! uses, so a fix there reaches every game. Z adds one step: a DOS disc keeps
//! its program and data in Z.PAC, which its installer unpacked to the hard
//! disk, so an unpacked or copied disc gets them beside its own files (no
//! name is in both).

use std::path::Path;

pub use recomp_disc::*;

/// Unpacks Z.PAC, if the disc has one at its top, into the half-done copy.
fn unpack_pac(folder: &Path) -> Result<(), String> {
    let Some(pac) = std::fs::read_dir(folder).ok().into_iter().flatten().flatten().map(|entry| entry.path()).find(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("Z.PAC"))) else {
        return Ok(());
    };
    let data = std::fs::read(&pac).map_err(|error| format!("{} can't be read: {error}", pac.display()))?;
    super::zpac::unpack_into(&data, folder)
}

/// Whether a disc's list of files shows its videos where the game looks.
fn has_videos(files: &[Entry]) -> bool {
    files.iter().any(|entry| entry.path.to_ascii_uppercase().starts_with("CUTS/"))
}

/// A disc as Z reads it: by its short names, which the DOS program sees too.
/// A Windows disc whose short names don't spell the video folder, as the
/// French one's `CU~00001` for `Cuts`, is read by its long names, as Windows
/// does.
pub fn open_disc(image: &Path) -> Result<Disc, String> {
    let mut disc = Disc::open(image)?;
    if has_videos(&disc.files()) {
        return Ok(disc);
    }
    if disc.use_long_names() && has_videos(&disc.files()) {
        return Ok(disc);
    }
    Disc::open(image)
}

/// `recomp_disc::unpack`, with Z's choice of names and Z.PAC unpacked, and the
/// disc it came from noted in the copy (`SOURCE_FILE`).
pub fn unpack(image: &Path, target: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let mut disc = open_disc(image)?;
    let source = fingerprint(disc.files().into_iter().map(|entry| (entry.path, entry.size)));
    unpack_disc(disc, target, progress, &mut |partial| finish_copy(partial, &source))
}

/// `recomp_disc::copy_folder`, with Z.PAC unpacked, and the folder it came from
/// noted in the copy.
pub fn copy_folder(source: &Path, target: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let from = folder_fingerprint(source);
    copy_folder_with(source, target, progress, &mut |partial| finish_copy(partial, &from))
}

fn finish_copy(partial: &Path, source: &str) -> Result<(), String> {
    unpack_pac(partial)?;
    std::fs::write(partial.join(SOURCE_FILE), format!("{source}\n")).map_err(|error| format!("{} can't be written: {error}", partial.display()))
}

/// The file in an unpacked disc or a copied game folder that says what it was
/// copied from: the `fingerprint` of that disc or folder. Two releases with the
/// same file names (the French and German discs, say) then never share a copy.
pub const SOURCE_FILE: &str = ".recomp-source";

/// What tells one disc or game folder from another: every file's name and size.
/// Releases in other languages differ in the sizes of their text and speech.
pub fn fingerprint(files: impl IntoIterator<Item = (String, u64)>) -> String {
    use sha2::{Digest, Sha256};
    let mut lines: Vec<String> = files.into_iter().map(|(path, size)| format!("{}\t{size}", path.replace('\\', "/").to_ascii_uppercase())).collect();
    lines.sort();
    Sha256::digest(lines.join("\n").as_bytes()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// The `fingerprint` of a disc image, or `None` if it can't be read.
pub fn image_fingerprint(image: &Path) -> Option<String> {
    let mut disc = open_disc(image).ok()?;
    Some(fingerprint(disc.files().into_iter().map(|entry| (entry.path, entry.size))))
}

/// Every file under a folder, with its path from there (with `/`) and its size.
pub fn folder_files(folder: &Path) -> Vec<(String, u64)> {
    fn list(top: &Path, folder: &Path, depth: usize, found: &mut Vec<(String, u64)>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
            if meta.is_dir() {
                if depth < 8 {
                    list(top, &entry.path(), depth + 1, found);
                }
            } else {
                let path = entry.path();
                let relative = path.strip_prefix(top).unwrap_or(&path);
                let name: Vec<String> = relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                found.push((name.join("/"), meta.len()));
            }
        }
    }
    let mut found = Vec::new();
    list(folder, folder, 0, &mut found);
    found
}

/// The `fingerprint` of a game folder.
pub fn folder_fingerprint(folder: &Path) -> String {
    fingerprint(folder_files(folder))
}

/// What a copy says it was made from: `Some(true)` from the source with this
/// `fingerprint`, `Some(false)` from another, `None` if it doesn't say (a copy
/// an earlier build made).
pub fn copied_from(copy: &Path, source: &str) -> Option<bool> {
    let text = std::fs::read_to_string(copy.join(SOURCE_FILE)).ok()?;
    Some(text.trim() == source)
}

/// Notes in an earlier build's copy what it was made from, once it's known.
pub fn note_source(copy: &Path, source: &str) {
    let _ = std::fs::write(copy.join(SOURCE_FILE), format!("{source}\n"));
}
