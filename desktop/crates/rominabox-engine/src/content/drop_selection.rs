use std::path::PathBuf;

use serde::Serialize;

use super::{same_file, textures};

/// Files from a single drop, before looking up the game. With just a pack,
/// keep its path until the author chooses the game and we can check the pair.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropSelection {
    pub rom: Option<PathBuf>,
    pub added: Vec<PathBuf>,
    pub texture_pack: Option<PathBuf>,
}

/// Separate a texture pack from the game and its other files. Preserve the
/// order of everything else so that a patch dropped first still goes through
/// [`super::dropped_game`].
pub fn split_drop(paths: &[PathBuf]) -> Result<DropSelection, String> {
    if paths.is_empty() {
        return Err("Choose a game or an HD texture pack.".into());
    }
    let mut drop = DropSelection::default();
    for path in paths {
        if textures::looks_like_pack(path) {
            if let Some(pack) = &drop.texture_pack {
                if !same_file(pack, path) {
                    return Err("Choose one HD texture pack at a time.".into());
                }
            } else {
                drop.texture_pack = Some(path.clone());
            }
        } else if drop.rom.is_none() {
            drop.rom = Some(path.clone());
        } else {
            drop.added.push(path.clone());
        }
    }
    Ok(drop)
}
