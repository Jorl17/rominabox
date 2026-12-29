//! Plan the read-only texture files beside a game. We keep archives intact
//! when the core can read them directly.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufReader, Read},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use super::{extension_of, ContentFile, FileRole, Staging};
use crate::discs::{self, DiscRead};

/// Select the naming, image formats and placement supported by a core.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TextureAdapter {
    Pcee2,
}

/// A pack ready for the usual content staging step.
#[derive(Debug, Eq, PartialEq)]
pub struct TexturePack {
    /// Destinations relative to the parent folder of the game's entry point.
    pub files: Vec<ContentFile>,
    /// Bytes to ship, including archive headers and any compression.
    pub bytes: u64,
    /// Number of replacement images, including those in archives.
    pub count: usize,
}

impl TextureAdapter {
    /// Check an author's selection without unpacking it or changing any files.
    /// We read archive directories and image headers, without decoding pixels.
    pub fn inspect(self, game: &Path, pack: &Path) -> Result<TexturePack, String> {
        match self {
            Self::Pcee2 => Pcee2Pack::for_game(game)?.inspect(pack),
        }
    }
}

struct Pcee2Pack {
    serial: String,
    names: HashSet<String>,
    files: Vec<ContentFile>,
    bytes: u64,
}

impl Pcee2Pack {
    fn for_game(game: &Path) -> Result<Self, String> {
        let missing = "We couldn't identify this PlayStation 2 disc. Choose a disc with a readable game ID to add HD textures.";
        // Follow sheets through the content collector, which checks that each
        // reference stays in the game's folder. Start with the first disc.
        let disc = match extension_of(game).as_str() {
            "m3u" | "cue" => {
                super::collect_for(game, Some("ps2"))?
                    .files
                    .into_iter()
                    .find(|f| {
                        f.role == FileRole::Named
                            && !matches!(extension_of(&f.source).as_str(), "m3u" | "cue")
                    })
                    .ok_or(missing)?
                    .source
            }
            _ => game.to_owned(),
        };
        let DiscRead::Found {
            keys,
            system_id: Some("ps2"),
            ..
        } = discs::read_disc(&disc, &extension_of(&disc))
        else {
            return Err(missing.into());
        };
        let key = keys.first().filter(|s| is_serial(s)).ok_or(missing)?;
        Ok(Self {
            serial: format!("{}-{}", &key[..4], &key[4..]),
            names: HashSet::new(),
            files: Vec::new(),
            bytes: 0,
        })
    }

    fn inspect(mut self, root: &Path) -> Result<TexturePack, String> {
        let info = metadata(root)?;
        if info.is_dir() {
            if is_replacements(root) {
                if let Some(parent) = root.parent() {
                    self.check_serial(parent)?;
                }
            }
            self.check_serial(root)?;
            self.folder(root)?;
        } else if info.is_file() && extension_of(root) == "zip" {
            self.add_zip(root, info.len())?;
        } else {
            return Err("Choose a ZIP file or a folder of HD textures.".into());
        }

        if self.names.is_empty() {
            return Err("No PlayStation 2 replacements found. Choose a pack with the original PNG or DDS texture names.".into());
        }
        // PCSX2 can read a single ZIP beside the serial folder and any
        // number of ZIPs inside replacements. Number the latter in path
        // order so equally named archives in different folders stay distinct.
        let mut archives: Vec<_> = self
            .files
            .iter_mut()
            .filter(|f| extension_of(&f.relative) == "zip")
            .collect();
        if archives.len() > 1 {
            archives.sort_by(|a, b| a.source.cmp(&b.source));
            for (index, file) in archives.into_iter().enumerate() {
                file.relative = Path::new("textures")
                    .join(&self.serial)
                    .join("replacements")
                    .join(format!("pack-{index}.zip"));
            }
        }
        self.files.sort_by(|a, b| a.relative.cmp(&b.relative));
        Ok(TexturePack {
            files: self.files,
            bytes: self.bytes,
            count: self.names.len(),
        })
    }

    fn check_serial(&self, path: &Path) -> Result<(), String> {
        let name = if extension_of(path) == "zip" {
            path.file_stem()
        } else {
            path.file_name()
        };
        let name = name.and_then(|n| n.to_str()).unwrap_or_default();
        let key = discs::normalize_serial(name);
        if is_serial(&key) && key != discs::normalize_serial(&self.serial) {
            return Err(format!(
                "This texture pack is for {name}. Choose a pack for {}.",
                self.serial
            ));
        }
        Ok(())
    }

    fn check_path(&self, path: &Path) -> Result<(), String> {
        for parent in path.ancestors().skip(1) {
            self.check_serial(parent)?;
        }
        Ok(())
    }

    fn folder(&mut self, root: &Path) -> Result<(), String> {
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            let entries = fs::read_dir(&dir).map_err(|_| unreadable(&dir))?;
            for entry in entries {
                let path = entry.map_err(|_| unreadable(&dir))?.path();
                let info = metadata(&path)?;
                if info.is_dir() {
                    pending.push(path);
                    continue;
                }
                if !info.is_file() {
                    return Err(unreadable(&path));
                }
                let relative = path.strip_prefix(root).map_err(|_| unreadable(&path))?;
                if extension_of(&path) == "zip" {
                    self.check_path(relative)?;
                    self.add_zip(&path, info.len())?;
                } else if let Some(name) = replacement(&path) {
                    self.check_path(relative)?;
                    let image = File::open(&path).map_err(|_| unreadable(&path))?;
                    self.add_image(name, image, info.len())?;
                    // PCSX2 looks up images by filename alone. Keep the names
                    // and omit wrapper folders that may be platform-specific.
                    let destination = Path::new("textures")
                        .join(&self.serial)
                        .join("replacements")
                        .join(name);
                    self.include(&path, destination, info.len())?;
                }
            }
        }
        Ok(())
    }

    fn add_zip(&mut self, path: &Path, bytes: u64) -> Result<(), String> {
        self.check_serial(path)?;
        let file = File::open(path).map_err(|_| unreadable(path))?;
        let mut zip = ZipArchive::new(BufReader::new(file))
            .map_err(|_| "We couldn't read this ZIP file. Choose a complete texture pack.")?;
        let before = self.names.len();
        for index in 0..zip.len() {
            let entry = zip.by_index(index).map_err(|_| "We couldn't open a file inside this pack. Use a standard ZIP without a password, or choose the unpacked folder.")?;
            let unsafe_entry =
                "This ZIP contains a link or an unsafe path. Choose another texture pack.";
            let relative = entry.enclosed_name().ok_or(unsafe_entry)?;
            if entry.is_symlink()
                || entry.name().contains('\\')
                || super::validate_relative_content_path(&relative).is_err()
            {
                return Err(unsafe_entry.into());
            }
            if entry.is_dir() {
                continue;
            }
            if let Some(name) = replacement(&relative) {
                self.check_path(&relative)?;
                let size = entry.size();
                self.add_image(name, entry, size)?;
            }
        }
        if before == self.names.len() {
            return Err("No PlayStation 2 textures found inside the ZIP. Choose a pack with PNG or DDS replacements.".into());
        }
        let destination = Path::new("textures").join(format!("{}.zip", self.serial));
        self.include(path, destination, bytes)
    }

    fn add_image(&mut self, name: &str, reader: impl Read, size: u64) -> Result<(), String> {
        let (stem, extension) = name.rsplit_once('.').unwrap();
        if !self.names.insert(stem.to_ascii_lowercase()) {
            return Err(format!(
                "This pack contains more than one replacement for {name}. Choose a single version."
            ));
        }
        if !image_header(reader, extension, size) {
            return Err(format!(
                "We couldn't read {name}. Choose a pack with valid PNG or DDS textures."
            ));
        }
        Ok(())
    }

    fn include(&mut self, source: &Path, relative: PathBuf, bytes: u64) -> Result<(), String> {
        self.bytes = self
            .bytes
            .checked_add(bytes)
            .ok_or("The texture pack is too large.")?;
        self.files.push(ContentFile {
            source: source.to_path_buf(),
            relative,
            staging: Staging::Copy,
            role: FileRole::Added,
        });
        Ok(())
    }
}

fn unreadable(path: &Path) -> String {
    format!(
        "We couldn't read {}. Check that the texture pack is available.",
        path.display()
    )
}

fn metadata(path: &Path) -> Result<fs::Metadata, String> {
    let info = fs::symlink_metadata(path).map_err(|_| unreadable(path))?;
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    #[cfg(unix)]
    let linked = info.is_symlink();
    if linked {
        return Err("This texture pack contains a link. Choose the original files instead.".into());
    }
    Ok(info)
}

fn is_serial(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() == 9
        && bytes[..4].iter().all(u8::is_ascii_alphabetic)
        && bytes[4..].iter().all(u8::is_ascii_digit)
}

fn is_replacements(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("replacements"))
}

// PCSX2 uses a texture hash, optional palette hash and region, and a final
// flags field. Older dumps have a packed region instead of width and height.
fn replacement(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    let (stem, extension) = name.rsplit_once('.')?;
    if !extension.eq_ignore_ascii_case("png") && !extension.eq_ignore_ascii_case("dds") {
        return None;
    }
    let (head, flags) = stem.rsplit_once('-')?;
    if !hex(flags, 8) {
        return None;
    }
    let hashes = if let Some((hashes, region)) = head.rsplit_once("-r") {
        let valid = match region.split_once('x') {
            Some((w, h)) => w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok(),
            None => hex(region, 16),
        };
        if !valid {
            return None;
        }
        hashes
    } else {
        head
    };
    let valid = match hashes.split_once('-') {
        Some((image, palette)) => hex(image, 16) && hex(palette, 16),
        None => hex(hashes, 16),
    };
    valid.then_some(name)
}

fn hex(field: &str, width: usize) -> bool {
    !field.is_empty() && field.len() <= width && field.bytes().all(|b| b.is_ascii_hexdigit())
}

fn image_header(mut reader: impl Read, extension: &str, size: u64) -> bool {
    if extension.eq_ignore_ascii_case("png") {
        let mut header = [0; 24];
        return size > 33
            && reader.read_exact(&mut header).is_ok()
            && &header[..16] == b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
            && header[16..20] != [0; 4]
            && header[20..24] != [0; 4];
    }
    let mut header = [0; 128];
    if size <= 128 || reader.read_exact(&mut header).is_err() || &header[..4] != b"DDS " {
        return false;
    }
    let field = |i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    field(4) >= 124
        && (1..32768).contains(&field(12))
        && (1..32768).contains(&field(16))
        && field(8) & 0x800000 == 0
}
