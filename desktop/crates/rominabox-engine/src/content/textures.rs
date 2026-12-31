//! Plan read-only texture files for one game. Keep archives intact where
//! we can use them directly.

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
use crate::launch_contract::{resource, Resource};

mod android;
mod archives;
mod bc7;
mod dolphin;
mod loose;
use android::AndroidPack;

/// Select the naming, image formats and placement supported by a core.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TextureAdapter {
    Pcee2,
    Flycast,
    GlideN64,
    Dolphin,
}

/// Root directory for the paths returned in a texture plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextureLocation {
    /// Beside the entry point of the game.
    Content,
    /// Relative to the system directory for this game.
    System,
    /// Relative to the core’s per-game save directory.
    Saves,
}

/// A pack ready for the usual content staging step.
#[derive(Debug, Default)]
pub struct TexturePack {
    scratch: Vec<tempfile::TempDir>,
    pub(crate) conversion: Option<AndroidPack>,
    pub(crate) bc7: bc7::Plan,
    /// Destinations relative to the directory in [`TextureAdapter::location`].
    pub files: Vec<ContentFile>,
    /// Bytes to ship, including archive headers and any compression.
    pub bytes: u64,
    /// Number of replacement images, including those in archives.
    pub count: usize,
}

impl TextureAdapter {
    /// Archive formats that need conversion before we can use the images.
    pub(crate) fn conversion(self) -> Option<PackConversion> {
        match self {
            Self::Pcee2 => Some(PackConversion {
                suffix: android::SUFFIX,
                warning: "This pack was made for Android. We’ll convert it when you export. Some details may be lost. For the best picture, use the PCSX2 version (DDS or PNG) if available.",
            }),
            Self::Flycast | Self::GlideN64 | Self::Dolphin => None,
        }
    }

    pub(crate) fn converts(self, path: &Path) -> bool {
        self.conversion().is_some_and(|format| format.matches(path))
    }

    /// Where to stage the files returned by [`Self::inspect`].
    pub fn location(self) -> TextureLocation {
        match self.mapping() {
            None => TextureLocation::Content,
            Some(mapping) if mapping.root == "Saves" => TextureLocation::Saves,
            Some(_) => TextureLocation::System,
        }
    }

    pub(crate) fn mapping(self) -> Option<Resource> {
        match self {
            Self::Pcee2 => None,
            Self::Dolphin => Some(resource!(Dolphin)),
            Self::Flycast => Some(resource!(Flycast)),
            Self::GlideN64 => Some(resource!(GlideN64)),
        }
    }

    /// Core options to apply only while the author has selected a pack.
    pub fn options(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Pcee2 => &[("pcsx2_texture_replacements", "content")],
            Self::Dolphin => &[("dolphin_load_custom_textures", "enabled")],
            Self::Flycast => &[("reicast_custom_textures", "enabled")],
            Self::GlideN64 => &[
                ("mupen64plus-rdp-plugin", "gliden64"),
                ("mupen64plus-txHiresEnable", "True"),
                ("mupen64plus-txHiresFullAlphaChannel", "True"),
                // We can change packs between exports of the same game.
                // Reusing a disk cache by game name would hide the new images.
                ("mupen64plus-EnableTextureCache", "False"),
            ],
        }
    }

    /// Whether the core can read a single ZIP without unpacking it.
    pub fn keeps_zip(self) -> bool {
        matches!(self, Self::Pcee2)
    }

    /// Check names and image headers. Keep temporary sources until staging completes.
    pub fn inspect(self, game: &Path, pack: &Path) -> Result<TexturePack, String> {
        self.plan(
            game,
            pack,
            false,
            &std::sync::atomic::AtomicBool::new(false),
        )
    }

    fn loose_plan(self, game: &Path, pack: &Path) -> Result<TexturePack, String> {
        match self {
            Self::Pcee2 => Pcee2Pack::for_game(game)?.inspect(pack),
            Self::Dolphin => dolphin::inspect(game, pack),
            Self::Flycast => loose::flycast(game, pack),
            Self::GlideN64 => loose::glide_n64(game, pack),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct PackConversion {
    suffix: &'static str,
    warning: &'static str,
}

impl PackConversion {
    fn matches(&self, path: &Path) -> bool {
        path.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.to_ascii_lowercase().ends_with(self.suffix))
    }
}

struct Pcee2Pack {
    serial: String,
    names: HashSet<String>,
    pack: TexturePack,
}

impl Pcee2Pack {
    fn for_game(game: &Path) -> Result<Self, String> {
        let missing = "We couldn't identify this PlayStation 2 disc. Choose a disc with a readable game ID to add HD textures.";
        // Use the content collector to keep references within the game's
        // folder. Start with the first disc.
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
            pack: TexturePack::default(),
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
        } else if info.is_file() && TextureAdapter::Pcee2.converts(root) {
            let stem = root.with_extension("").with_extension("");
            self.check_serial(&stem)?;
            return AndroidPack::inspect(root, &self.serial);
        } else if info.is_file() && extension_of(root) == "zip" {
            self.add_zip(root, info.len())?;
        } else {
            return Err(
                "Choose a texture pack (.zip, .7z or .tar.zst) or a folder of HD textures.".into(),
            );
        }

        if self.names.is_empty() {
            return Err("No PlayStation 2 replacements found. Choose a pack with the original PNG or DDS texture names.".into());
        }
        // For PCSX2 we can put a single ZIP beside the serial folder or
        // multiple ZIPs inside replacements. Number these in path order
        // so equally named archives in different folders stay distinct.
        let mut archives: Vec<_> = self
            .pack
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
        self.pack.count = self.names.len();
        self.pack.sort();
        Ok(self.pack)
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
        visit_files(root, |path, size| {
            let relative = path.strip_prefix(root).map_err(|_| unreadable(path))?;
            if extension_of(path) == "zip" {
                self.check_path(relative)?;
                self.add_zip(path, size)?;
            } else if let Some(name) = replacement(path) {
                self.check_path(relative)?;
                let image = File::open(path).map_err(|_| unreadable(path))?;
                if self.add_image(name, image, size)? == ImageFormat::Bc7 {
                    self.pack.bc7.loose(path);
                }
                // In PCSX2 only the filename identifies the texture.
                // Omit wrapper folders specific to the source platform.
                let destination = Path::new("textures")
                    .join(&self.serial)
                    .join("replacements")
                    .join(name);
                self.pack.include(path, destination, size)?;
            }

            Ok(())
        })
    }

    fn add_zip(&mut self, path: &Path, bytes: u64) -> Result<(), String> {
        self.check_serial(path)?;
        let file = File::open(path).map_err(|_| unreadable(path))?;
        let mut zip = ZipArchive::new(BufReader::new(file))
            .map_err(|_| "We couldn't read this ZIP file. Choose a complete texture pack.")?;
        let before = self.names.len();
        let directory = zip.central_directory_start();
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
            if entry.data_start() > directory
                || entry.compressed_size() > directory - entry.data_start()
            {
                return Err("Part of this ZIP is missing. Choose a complete texture pack.".into());
            }
            if entry.is_dir() {
                continue;
            }
            if let Some(name) = replacement(&relative) {
                self.check_path(&relative)?;
                let size = entry.size();
                let compressed = entry.compressed_size();
                if self.add_image(name, entry, size)? == ImageFormat::Bc7 {
                    self.pack.bc7.archived(path, index, size, compressed);
                }
            }
        }
        if before == self.names.len() {
            return Err("No PlayStation 2 textures found inside the ZIP. Choose a pack with PNG or DDS replacements.".into());
        }
        let destination = Path::new("textures").join(format!("{}.zip", self.serial));
        self.pack.include(path, destination, bytes)
    }

    fn add_image(
        &mut self,
        name: &str,
        reader: impl Read,
        size: u64,
    ) -> Result<ImageFormat, String> {
        let (stem, extension) = name.rsplit_once('.').unwrap();
        if !self.names.insert(stem.to_ascii_lowercase()) {
            return Err(format!(
                "This pack contains more than one replacement for {name}. Choose a single version."
            ));
        }
        image_format(reader, extension, size).ok_or_else(|| {
            format!("We couldn't read {name}. Choose a pack with valid PNG or DDS textures.")
        })
    }
}

impl TexturePack {
    fn sort(&mut self) {
        self.files.sort_by(|a, b| a.relative.cmp(&b.relative));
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
    if crate::files::linked(&info) {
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

// A PCSX2 filename contains a texture hash, optional palette hash and region, and a final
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

#[derive(PartialEq, Eq)]
enum ImageFormat {
    Bc7,
    Other,
}

fn image_header(reader: impl Read, extension: &str, size: u64) -> bool {
    image_format(reader, extension, size).is_some()
}

fn image_format(mut reader: impl Read, extension: &str, size: u64) -> Option<ImageFormat> {
    if extension.eq_ignore_ascii_case("png") {
        let mut header = [0; 24];
        return (size > 33
            && reader.read_exact(&mut header).is_ok()
            && &header[..16] == b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
            && header[16..20] != [0; 4]
            && header[20..24] != [0; 4])
            .then_some(ImageFormat::Other);
    }
    dds_header(&mut reader, size).map(|(_, format)| format)
}

// Leave the stream positioned at the first pixel block, after any DX10 fields.
fn dds_header(mut reader: impl Read, size: u64) -> Option<([u8; 128], ImageFormat)> {
    let mut header = [0; 128];
    reader.read_exact(&mut header).ok()?;
    let field = |i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    let width = u64::from(field(16));
    let height = u64::from(field(12));
    if &header[..4] != b"DDS "
        || field(4) < 124
        || field(8) & 0x800000 != 0
        || !(1..32768).contains(&width)
        || !(1..32768).contains(&height)
    {
        return None;
    }
    let mut offset = 128;
    let mut format = ImageFormat::Other;
    let (block, bytes) = if field(80) & 4 == 0 {
        match field(88) {
            24 => (1, 3),
            32 => (1, 4),
            _ => return None,
        }
    } else {
        let bytes = match &header[84..88] {
            b"DXT1" => 8,
            b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5" => 16,
            b"DX10" => {
                let mut extra = [0; 20];
                reader.read_exact(&mut extra).ok()?;
                if extra[4..8] != 3u32.to_le_bytes() || extra[12..16] != 1u32.to_le_bytes() {
                    return None;
                }
                offset += 20;
                match u32::from_le_bytes(extra[..4].try_into().unwrap()) {
                    71 => 8,
                    74 | 77 => 16,
                    98 => {
                        format = ImageFormat::Bc7;
                        16
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        (4, bytes)
    };
    let pitch = if field(8) & 0x80008 == 0x80008 {
        u64::from(field(20))
    } else {
        width.div_ceil(block) * bytes
    };
    (pitch >= bytes && offset + pitch * height.div_ceil(block) <= size).then_some((header, format))
}

fn visit_files(
    root: &Path,
    mut visit: impl FnMut(&Path, u64) -> Result<(), String>,
) -> Result<(), String> {
    find_file(root, |path, size| visit(path, size).map(|()| false)).map(|_| ())
}

/// Stop as soon as we can recognise a pack. Use the same link checks during
/// recognition and when collecting all its files.
fn find_file(
    root: &Path,
    mut matches: impl FnMut(&Path, u64) -> Result<bool, String>,
) -> Result<bool, String> {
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

            if matches(&path, info.len())? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Only probe formats that we offer in a game profile. Identification here
/// needs one image. At selection and export we check the entire pack against
/// the game, including its serial and any duplicate names.
pub(super) fn looks_like_pack(path: &Path) -> Result<bool, String> {
    static ADAPTERS: std::sync::OnceLock<Vec<TextureAdapter>> = std::sync::OnceLock::new();
    let adapters = ADAPTERS.get_or_init(|| {
        let mut active = Vec::new();
        for core in crate::systems::registry()
            .iter()
            .filter_map(|s| s.preferred_core())
        {
            for target in crate::target::Target::ALL {
                let Some(adapter) = crate::enhancements::profile(core, target).textures else {
                    continue;
                };
                if !active.contains(&adapter) {
                    active.push(adapter);
                }
            }
        }
        active
    });
    let Ok(info) = metadata(path) else {
        return Ok(false);
    };
    if info.is_file()
        && matches!(extension_of(path).as_str(), "7z" | "zip")
        && archives::candidate(path)?
    {
        return Ok(true);
    }
    if info.is_dir() {
        // A game folder can also contain a texture pack. Keep the ordinary
        // folder drop and let the author select any enhancements separately.
        let Ok(entries) = fs::read_dir(path) else {
            return Ok(false);
        };
        if entries.flatten().any(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && super::drop_selection::game_candidate(&entry.path())
        }) {
            return Ok(false);
        }
    }
    for adapter in adapters {
        if info.is_file() && adapter.converts(path) {
            return android::probe(path);
        }
        let found = match adapter {
            TextureAdapter::Dolphin if info.is_dir() => dolphin::recognize(path)?,
            TextureAdapter::GlideN64 if info.is_dir() => loose::looks_like_rice(path)?,
            TextureAdapter::Flycast if info.is_dir() => loose::looks_like_flycast(path)?,
            TextureAdapter::Pcee2 if info.is_dir() => {
                let mut probe = ReplacementProbe::default();
                let found = find_file(path, |file, size| {
                    if extension_of(file) == "zip" {
                        return archive_has_replacement(file);
                    }
                    Ok(probe.candidate(file)
                        && File::open(file)
                            .is_ok_and(|image| image_header(image, &extension_of(file), size)))
                });
                probe.result(found?)?
            }
            TextureAdapter::Pcee2 if info.is_file() && extension_of(path) == "zip" => {
                archive_has_replacement(path)?
            }
            _ => false,
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Short hexadecimal names such as 1-2.png also occur in ordinary picture
/// folders. Outside a replacements folder, require the full flags field.
fn distinctive_replacement(path: &Path) -> bool {
    replacement(path).is_some()
        && (path.ancestors().skip(1).any(is_replacements)
            || path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.rsplit_once('-'))
                .is_some_and(|(_, flags)| flags.len() == 8))
}

/// A single numbered picture can also occur in a manual. With several
/// texture IDs or a replacements folder, explain an unreadable pack.
#[derive(Default)]
struct ReplacementProbe {
    ids: usize,
    replacements: bool,
}

impl ReplacementProbe {
    fn candidate(&mut self, path: &Path) -> bool {
        if !matches!(
            extension_of(path).as_str(),
            "png" | "dds" | "ktx" | "ktx2" | "webp"
        ) {
            return false;
        }
        self.replacements |= path.ancestors().skip(1).any(is_replacements);
        if !distinctive_replacement(path) {
            return false;
        }
        self.ids += 1;
        true
    }

    fn result(self, found: bool) -> Result<bool, String> {
        if !found && (self.replacements || self.ids > 1) {
            return Err("This looks like an HD texture pack, but we couldn’t read the images. Choose a PCSX2 pack with the original PNG or DDS files.".into());
        }
        Ok(found)
    }
}

fn archive_has_replacement(path: &Path) -> Result<bool, String> {
    let Ok(file) = File::open(path) else {
        return Ok(false);
    };
    let Ok(mut zip) = ZipArchive::new(BufReader::new(file)) else {
        return Ok(false);
    };
    let mut probe = ReplacementProbe::default();
    let mut candidate = None;
    for name in zip.file_names() {
        let path = Path::new(name);
        if !name.ends_with('/') && super::drop_selection::game_candidate(path) {
            return Ok(false);
        }
        if probe.candidate(path) && candidate.is_none() {
            candidate = Some(name.to_owned());
        }
    }
    let found = candidate.is_some_and(|name| {
        zip.by_name(&name).is_ok_and(|image| {
            let size = image.size();
            !image.is_symlink()
                && image.enclosed_name().is_some()
                && image_header(image, &extension_of(Path::new(&name)), size)
        })
    });
    probe.result(found)
}
