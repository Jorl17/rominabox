use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{same_file, textures};

/// Files from a single drop, before looking up the game. With just a pack,
/// keep its path until the author chooses the game and we can check the pair.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropSelection {
    pub rom: Option<PathBuf>,
    pub added: Vec<PathBuf>,
    pub firmware: Vec<PathBuf>,
    pub texture_pack: Option<PathBuf>,
}

/// A pack can include a README.md, whose extension we also use for Mega Drive.
pub(super) fn game_candidate(path: &Path) -> bool {
    !path
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("README.md"))
        && !crate::systems::candidates_for_extension(&super::extension_of(path)).is_empty()
}

/// Separate a texture pack from the game and its other files. Keep the
/// first path unless it is a pack, so that a patch dropped first still goes
/// through [`super::dropped_game`].
pub fn split_drop(paths: &[PathBuf]) -> Result<DropSelection, String> {
    if paths.is_empty() {
        return Err("Choose a game or an HD texture pack.".into());
    }
    let mut drop = DropSelection::default();
    for path in paths {
        if crate::systems::is_firmware(path) {
            if !drop.firmware.iter().any(|file| same_file(file, path)) {
                drop.firmware.push(path.clone());
            }
        } else if textures::looks_like_pack(path)? {
            if let Some(pack) = &drop.texture_pack {
                if !same_file(pack, path) {
                    return Err("Choose one HD texture pack at a time.".into());
                }
            } else {
                drop.texture_pack = Some(path.clone());
            }
        } else {
            drop.added.push(path.clone());
        }
    }
    if !drop.added.is_empty() {
        let index = if drop.texture_pack.is_some() || !drop.firmware.is_empty() {
            drop.added
                .iter()
                .position(|path| game_candidate(path) || path.is_dir())
                .unwrap_or(0)
        } else {
            0
        };
        drop.rom = Some(drop.added.remove(index));
    }
    Ok(drop)
}
