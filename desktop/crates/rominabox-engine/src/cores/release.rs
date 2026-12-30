//! A patched core and its notices travel together. The builder pins their
//! uncompressed bytes, so repacking a release cannot change the program.
use super::{pins, Transport};
use crate::target::Target;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Release {
    tag: String,
    targets: BTreeMap<String, Digests>,
}

#[derive(Deserialize)]
struct Digests {
    binary: String,
    notice: String,
}

fn release(component: &str) -> Option<Release> {
    let mut list: BTreeMap<String, Release> =
        serde_json::from_str(include_str!("../../../../patched-cores.json"))
            .expect("patched core pins");
    list.remove(component)
}

/// A developer's own build takes precedence. Keep downloads of different
/// revisions apart so a second builder cannot change an export in progress.
fn selected(root: &Path, component: &str, filename: &str) -> Option<(Release, PathBuf)> {
    if root.join("cores").join(filename).exists() {
        return None;
    }
    let pin = release(component)?;
    let directory = root.join(&pin.tag);
    Some((pin, directory))
}

pub(crate) fn cache(root: &Path, component: &str, filename: &str) -> PathBuf {
    selected(root, component, filename).map_or_else(|| root.to_owned(), |(_, folder)| folder)
}

fn matches(path: &Path, expected: &str) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).is_ok() && format!("{:x}", hash.finalize()) == expected
}

fn read(
    archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    name: &str,
    expected: &str,
    limit: u64,
) -> Option<Vec<u8>> {
    let entry = archive.by_name(name).ok()?;
    let mut data = Vec::new();
    entry.take(limit + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= limit && format!("{:x}", Sha256::digest(&data)) == expected)
        .then_some(data)
}

fn save(root: &Path, path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().unwrap();
    fs::create_dir_all(root)?;
    for directory in [root, parent] {
        if directory != root {
            match fs::create_dir(directory) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        let info = fs::symlink_metadata(directory)?;
        if !info.is_dir() || crate::files::linked(&info) {
            return Err(std::io::Error::other("Invalid core cache directory"));
        }
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".core-{}-{id}", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let written = file.write_all(data);
    drop(file);
    let result = written.and_then(|_| crate::files::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// Return the versioned download folder if needed. Validate local overrides
/// on engine-only updates, which keep the
/// existing core and its own licence even when the cache is empty.
pub(crate) fn prepare(
    component: &str,
    target: Target,
    cache_root: Option<&Path>,
    kit: &Path,
    explicit: Option<&Path>,
    transport: &dyn Transport,
    fetching: impl FnOnce(),
) -> Result<Option<PathBuf>, String> {
    let directory = cache_root.unwrap_or(kit);
    let list = pins();
    let Some(core) = list
        .cores
        .iter()
        .find(|pin| pin.local_build && pin.component == component)
    else {
        return Ok(None);
    };
    let artifact = core
        .artifacts
        .get(target.key())
        .ok_or_else(|| format!("No build of {component} for {target}."))?;
    let binary = directory.join("cores").join(&artifact.filename);
    let notices = directory.join("licenses").join(&core.license_file);
    if let Some((pin, directory)) = cache_root
        .filter(|_| explicit.is_none())
        .and_then(|root| selected(root, component, &artifact.filename))
    {
        let binary = directory.join("cores").join(&artifact.filename);
        let notices = directory.join("licenses").join(&core.license_file);
        let expected = pin
            .targets
            .get(target.key())
            .ok_or_else(|| format!("No release of {component} for {target}."))?;
        if matches(&binary, &expected.binary) && matches(&notices, &expected.notice) {
            return Ok(Some(directory));
        }
        fetching();
        let name = format!("{component}-{}.zip", target.key());
        let url = format!(
            "{}/releases/download/{}/{name}",
            env!("CARGO_PKG_REPOSITORY"),
            pin.tag
        );
        let unavailable = || "The game engine could not be downloaded. Try again later.".to_owned();
        let data = transport.release_asset(&url, &name).map_err(|_| unavailable())?;
        let invalid = || "The downloaded game engine could not be verified.".to_owned();
        let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| invalid())?;
        if archive.len() != 2 {
            return Err(invalid());
        }
        let program = read(
            &mut archive,
            &artifact.filename,
            &expected.binary,
            128 << 20,
        )
        .ok_or_else(invalid)?;
        let text = read(&mut archive, &core.license_file, &expected.notice, 4 << 20)
            .ok_or_else(invalid)?;
        return save(&directory, &notices, &text)
            .and_then(|_| save(&directory, &binary, &program))
            .map(|_| Some(directory))
            .map_err(|e| format!("Could not save the game engine. {e}"));
    }
    let binary = explicit.unwrap_or(&binary);
    let missing = if !binary.metadata().is_ok_and(|m| m.is_file() && m.len() != 0) {
        binary
    } else if !fs::read_to_string(&notices).is_ok_and(|text| !text.trim().is_empty()) {
        &notices
    } else {
        return Ok(None);
    };
    Err(format!("The local build of {component} needs its licence. The file {} is missing, empty or unreadable.", missing.display()))
}
