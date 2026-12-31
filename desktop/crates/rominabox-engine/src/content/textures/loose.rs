//! Prepare loose images under the per-game subdirectory for each core.

use std::{collections::HashSet, fs, path::Path};

use super::{extension_of, hex, metadata, visit_files, FileRole, TexturePack};
use crate::{
    content::collect_for,
    discs::{self, DiscRead},
    dumps,
    launch_contract::resource,
    packaging::ExportTarget,
    publish,
    systems::SheetParser,
};

pub(super) fn flycast(game: &Path, root: &Path) -> Result<TexturePack, String> {
    let product = dreamcast_product(game)?;
    let base = Path::new(resource!(Flycast).directory).join(&product);
    let pack = inspect(
        root,
        &base,
        flycast_filename,
        "No Dreamcast replacement textures found. Choose a folder with the original PNG or JPEG files.",
    )?;
    for file in &pack.files {
        for folder in file
            .source
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(root))
        {
            let Some(name) = folder.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if dreamcast_id_folder(name) && !name.eq_ignore_ascii_case(&product) {
                return Err(format!(
                    "This folder has textures for {name}. Choose the textures for {product}."
                ));
            }
        }
    }
    Ok(pack)
}

// Loose hash names carry no disc ID. Only interpret standard product folder
// names as IDs so ordinary labels such as “HD” and “UI” remain usable.
fn dreamcast_id_folder(name: &str) -> bool {
    let Some((prefix, number)) = name.split_once('-') else {
        return false;
    };
    if !matches!(
        prefix.to_ascii_uppercase().as_str(),
        "MK" | "T" | "HDR" | "GDR"
    ) {
        return false;
    }
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    let suffix = number[digits..].trim_start_matches('_');
    (4..=6).contains(&digits)
        && suffix.len() <= 2
        && suffix.bytes().all(|b| b.is_ascii_alphabetic())
}

pub(super) fn glide_n64(game: &Path, root: &Path) -> Result<TexturePack, String> {
    let name = n64_title(game)?;
    let base = Path::new(resource!(GlideN64).directory).join(&name);
    let pack = inspect(
        root,
        &base,
        |image| rice_filename(&name, image),
        "No matching Nintendo 64 textures found. Choose a folder of PNG or BMP replacements for this game.",
    )?;
    // In a split image, a separate colour file is necessary for the alpha mask.
    let colors: HashSet<_> = pack
        .files
        .iter()
        .filter_map(|file| file.relative.file_stem()?.to_str()?.strip_suffix("_rgb"))
        .collect();
    for file in &pack.files {
        if let Some(alpha) = file
            .relative
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix("_a"))
        {
            if !colors.contains(alpha) {
                return Err("A transparency mask is missing its matching colour image. Choose a complete texture folder.".into());
            }
        }
    }
    Ok(pack)
}

fn inspect(
    root: &Path,
    base: &Path,
    filename: impl Fn(&Path) -> Option<String>,
    missing: &str,
) -> Result<TexturePack, String> {
    if !metadata(root)?.is_dir() {
        return Err("Choose a folder of unpacked HD textures for this game.".into());
    }
    let mut pack = TexturePack::default();
    let mut names = HashSet::new();
    visit_files(root, |path, size| {
        let Some(name) = filename(path) else {
            return Ok(());
        };
        let stem = name.rsplit_once('.').unwrap().0;
        if !names.insert(stem.to_ascii_lowercase()) {
            return Err(format!(
                "This pack contains more than one replacement for {name}. Choose a single version."
            ));
        }
        let (width, height) = image::image_dimensions(path)
            .map_err(|_| format!("We couldn't read {name}. Choose a complete texture pack."))?;
        if width == 0 || height == 0 {
            return Err(format!(
                "{name} has no image. Choose a complete texture pack."
            ));
        }
        pack.include(path, base.join(name), size)
    })?;
    if names.is_empty() {
        return Err(missing.into());
    }
    pack.count = names.len();
    pack.sort();
    Ok(pack)
}

// Keep punctuation from the disc, which we omit from metadata lookup keys.
// For Flycast replace spaces only after dropping the padding.
fn dreamcast_product(game: &Path) -> Result<String, String> {
    let missing = "We couldn't identify this Dreamcast disc. Choose a disc with a readable game ID to add HD textures.";
    let paths = match extension_of(game).as_str() {
        "m3u" | "gdi" | "cue" => {
            let set = collect_for(game, Some("dreamcast"))?;
            let first = set
                .files
                .iter()
                .find(|f| {
                    matches!(f.role, FileRole::Game | FileRole::Named)
                        && extension_of(&f.source) != "m3u"
                })
                .ok_or(missing)?;
            let parser = match extension_of(&first.source).as_str() {
                "gdi" => Some(SheetParser::Gdi),
                "cue" => Some(SheetParser::Cue),
                _ => None,
            };
            if let Some(parser) = parser {
                let text = fs::read_to_string(&first.source).map_err(|_| missing)?;
                let tracks = discs::data_tracks(parser, &text);
                let mut paths: Vec<_> = tracks
                    .into_iter()
                    .filter_map(|track| {
                        let relative = first.relative.with_file_name(track);
                        set.files
                            .iter()
                            .find(|f| f.relative == relative)
                            .map(|f| f.source.clone())
                    })
                    .collect();
                // GD-ROM track 3 (the second data track) starts the high-density area.
                if parser == SheetParser::Gdi && paths.len() > 1 {
                    paths.swap(0, 1);
                }
                paths
            } else {
                vec![first.source.clone()]
            }
        }
        _ => vec![game.to_owned()],
    };
    paths
        .iter()
        .find_map(|path| {
            let DiscRead::Found {
                prefix,
                system_id: Some("dreamcast"),
                ..
            } = discs::read_disc(path, &extension_of(path))
            else {
                return None;
            };
            let start = prefix.windows(15).position(|w| w == b"SEGA SEGAKATANA")?;
            let product = prefix
                .get(start + 0x40..start + 0x4a)?
                .split(|&b| b == 0)
                .next()?;
            let id = std::str::from_utf8(product)
                .ok()?
                .trim_end()
                .replace(' ', "_");
            portable_id(id)
        })
        .ok_or_else(|| missing.to_owned())
}

// The hash is a 32-bit number. A leading zero makes no difference to the
// lookup, so give each value just one destination.
// A single short hexadecimal name also occurs in photo collections.
// Look for multiple hashes or a pack with the core's directory layout.
pub(super) fn looks_like_flycast(root: &Path) -> Result<bool, String> {
    let mut matched = false;
    super::find_file(root, |file, _| {
        if flycast_filename(file).is_none() || image::image_dimensions(file).is_err() {
            return Ok(false);
        }
        let named = file
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(root))
            .any(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("textures"))
            });
        let result = named || matched;
        matched = true;
        Ok(result)
    })
}

pub(super) fn flycast_filename(path: &Path) -> Option<String> {
    let extension = extension_of(path);
    if !matches!(extension.as_str(), "jpg" | "jpeg" | "png") {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let hash = stem
        .strip_prefix("0x")
        .or_else(|| stem.strip_prefix("0X"))
        .unwrap_or(stem);
    if !hex(hash, 8) {
        return None;
    }
    Some(format!(
        "{:x}.{extension}",
        u32::from_str_radix(hash, 16).ok()?
    ))
}

fn n64_title(game: &Path) -> Result<String, String> {
    let missing = "We couldn't identify this Nintendo 64 game. Choose a game with a readable title to add HD textures.";
    let header = dumps::identification_header(game).map_err(|_| missing)?;
    if !header.starts_with(&[0x80, 0x37, 0x12, 0x40]) {
        return Err(missing.into());
    }
    let bytes = header
        .get(32..52)
        .ok_or(missing)?
        .split(|&b| b == 0)
        .next()
        .ok_or(missing)?;
    // For GLideN64 keep internal spaces in the title from the cartridge
    // header and replace colons and slashes with hyphens.
    let title = std::str::from_utf8(bytes)
        .map_err(|_| missing)?
        .trim_end_matches(' ')
        .replace([':', '/'], "-");
    portable_id(title).ok_or_else(|| missing.to_owned())
}

fn portable_id(id: String) -> Option<String> {
    (id.bytes().any(|b| b.is_ascii_alphanumeric())
        && id.is_ascii()
        && publish::app_name(&ExportTarget::Windows, &id) == id)
        .then_some(id)
}

pub(super) fn looks_like_rice(root: &Path) -> Result<bool, String> {
    super::find_file(root, |file, _| {
        let title = file
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.split_once('#'));
        Ok(
            title.is_some_and(|(name, _)| !name.is_empty() && rice_filename(name, file).is_some())
                && image::image_dimensions(file).is_ok(),
        )
    })
}

// Build the exact Rice filename expected by GLideN64 on case-sensitive
// systems, including optional palette IDs and wildcard texture IDs.
pub(super) fn rice_filename(title: &str, path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let (game, data) = name.split_once('#')?;
    if !title.eq_ignore_ascii_case(game) {
        return None;
    }
    let (numbers, suffix) = data.split_once('_')?;
    let supported = [
        "all.png",
        "allciByRGBA.png",
        "ciByRGBA.png",
        "rgb.png",
        "rgb.bmp",
        "a.png",
        "a.bmp",
    ];
    let suffix = supported.iter().find(|s| s.eq_ignore_ascii_case(suffix))?;
    let fields = numbers.split('#').collect::<Vec<_>>();
    let hash = |s: &str| s.len() == 8 && hex(s, 8);
    let digit = |s: &str| hex(s, 1);
    let valid = match fields.as_slice() {
        [tex, fmt, size] => hash(tex) && *tex != "00000000" && digit(fmt) && digit(size),
        [tex, fmt, size, pal] => {
            digit(fmt)
                && digit(size)
                && ((hash(tex) && (*pal == "$" || (*tex != "00000000" && hash(pal))))
                    || (*tex == "$" && hash(pal)))
        }
        _ => false,
    };
    valid.then(|| format!("{title}#{}_{suffix}", numbers.to_ascii_uppercase()))
}
