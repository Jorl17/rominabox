//! GameCube replacements use Dolphin's native names. Stage only one title,
//! preferring a region-specific directory over a three-character one.
use super::{extension_of, find_file, hex, image_header, metadata, visit_files, TexturePack};
use crate::{discs, launch_contract::resource};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

fn game_id(game: &Path) -> Result<String, String> {
    let missing = "We couldn't identify this GameCube disc. Choose a disc with a readable game ID.";
    let first;
    let path = if extension_of(game) == "m3u" {
        first = discs::m3u_first(game)?;
        first.as_path()
    } else {
        game
    };
    // RVZ stores the disc header uncompressed after the 0x48-byte WIA
    // header and the four 32-bit fields of the second header.
    let mut bytes = [0; 0x58 + 0x20];
    let rvz = extension_of(path) == "rvz";
    let len = if rvz { bytes.len() } else { 0x20 };
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut bytes[..len]))
        .map_err(|_| missing)?;
    if rvz && !bytes.starts_with(b"RVZ\x01") {
        return Err(missing.into());
    }
    let header = &bytes[len - 0x20..len];
    discs::gamecube_header(header).ok_or(missing)?;
    if !header[4..6].iter().all(u8::is_ascii_alphanumeric) {
        return Err(missing.into());
    }
    Ok(String::from_utf8_lossy(&header[..6]).to_ascii_uppercase())
}

fn decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

pub(super) fn texture_name(path: &Path) -> Option<&str> {
    if !matches!(extension_of(path).as_str(), "dds" | "png") {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let fields = stem.strip_prefix("tex1_")?;
    let (dimensions, mut rest) = fields.split_once('_')?;
    let (width, height) = dimensions.split_once('x')?;
    if !decimal(width) || !decimal(height) {
        return None;
    }
    rest = rest.strip_prefix("m_").unwrap_or(rest);
    if let Some((base, mip)) = rest.rsplit_once("_mip") {
        if !decimal(mip) {
            return None;
        }
        rest = base;
    }
    rest = rest.strip_suffix("_arb").unwrap_or(rest);
    let (hashes, format) = rest.rsplit_once('_')?;
    let hash = |s: &str| s.len() == 16 && hex(s, 16);
    let valid = match hashes.split_once('_') {
        Some((a, b)) => (hash(a) && (hash(b) || b == "$")) || (a == "$" && hash(b)),
        None => hash(hashes),
    };
    (valid && decimal(format)).then_some(stem)
}

pub(super) fn recognize(root: &Path) -> Result<bool, String> {
    find_file(root, |file, size| {
        Ok(texture_name(file).is_some()
            && File::open(file).is_ok_and(|f| image_header(f, &extension_of(file), size)))
    })
}

pub(super) fn inspect(game: &Path, root: &Path) -> Result<TexturePack, String> {
    if !metadata(root)?.is_dir() {
        return Err("Choose a folder of unpacked GameCube textures.".into());
    }
    let id = game_id(game)?;
    let region_free = &id[..3];
    let destination = Path::new(resource!(Dolphin).directory).join(&id);
    let mut exact = TexturePack::default();
    let mut general = TexturePack::default();
    let mut loose = TexturePack::default();
    let mut identified = false;
    visit_files(root, |path, size| {
        if texture_name(path).is_none() {
            return Ok(());
        }
        // The game directory contains categories like GUI. Read the
        // outermost ID first so such labels cannot override the game.
        let folder = path
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(root))
            .filter_map(|p| p.file_name()?.to_str())
            .filter(|name| {
                name.eq_ignore_ascii_case(&id)
                    || name.eq_ignore_ascii_case(region_free)
                    || (matches!(name.len(), 3 | 6)
                        && name.starts_with(['G', 'D', 'P'])
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
            })
            .last();
        let pack = if let Some(name) = folder {
            identified = true;
            if name.eq_ignore_ascii_case(&id) {
                &mut exact
            } else if name.eq_ignore_ascii_case(region_free) {
                &mut general
            } else {
                return Ok(());
            }
        } else {
            &mut loose
        };
        pack.include(path, destination.join(path.file_name().unwrap()), size)
    })?;
    let mut pack = if !exact.files.is_empty() {
        exact
    } else if identified {
        general
    } else {
        loose
    };
    if pack.files.is_empty() {
        return Err(format!(
            "Choose a GameCube texture folder for {id} or {region_free}."
        ));
    }
    let mut names = HashSet::new();
    for file in &pack.files {
        let path = &file.source;
        let name = texture_name(path).unwrap();
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!(
                "More than one image replaces {name}. Choose a single version."
            ));
        }
        let size = metadata(path)?.len();
        match File::open(path)
            .ok()
            .and_then(|f| super::image_format(f, &extension_of(path), size))
        {
            Some(super::ImageFormat::Bc7) => pack.bc7.loose(path),
            Some(super::ImageFormat::Other) => (),
            None => {
                return Err(format!(
                    "We couldn't read {name}. Choose a complete texture folder."
                ))
            }
        }
    }
    pack.count = names.len();
    pack.sort();
    Ok(pack)
}
