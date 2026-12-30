use super::{metadata, unreadable, TexturePack};
use std::fs::File;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

pub(super) const SUFFIX: &str = ".tar.zst";
const INVALID: &str = "We couldn’t read this Android texture pack. Try a complete download or the PCSX2 version (DDS or PNG).";

/// Keep the source archive in a project and write DDS files on export.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct AndroidPack {
    pub source: PathBuf,
    pub directory: PathBuf,
}

/// On drop, look for a KTX header near the start of the tar stream. Check the
/// whole archive once we know the game. A compressed file can also be a ROM.
pub(super) fn probe(path: &Path) -> Result<bool, String> {
    if !has_texture(path) {
        return Err("We couldn’t find any HD textures in this archive. Choose an ARMSX2 texture pack or the PCSX2 version (DDS or PNG).".into());
    }
    Ok(true)
}

fn has_texture(path: &Path) -> bool {
    let Ok(input) = File::open(path) else {
        return false;
    };
    let Ok(mut decoder) = zstd::Decoder::new(input.take(1 << 20)) else {
        return false;
    };
    if decoder.window_log_max(27).is_err() {
        return false;
    }
    let mut prefix = Vec::new();
    let _ = decoder.take(64 * 1024).read_to_end(&mut prefix);
    prefix
        .chunks(512)
        .any(|block| block.starts_with(b"\xabKTX 11\xbb\r\n\x1a\n"))
}

impl AndroidPack {
    pub fn inspect(source: &Path, serial: &str) -> Result<TexturePack, String> {
        let input = File::open(source).map_err(|_| unreadable(source))?;
        let stats = astc2dds::inspect(input).map_err(|_| INVALID.to_string())?;
        // A BC3 image uses one byte per pixel plus its 128-byte DDS header.
        Ok(TexturePack {
            bytes: stats.base_pixels + 128 * stats.textures,
            count: stats.textures as usize,
            conversion: Some(Self {
                source: source.to_owned(),
                directory: Path::new("textures").join(serial).join("replacements"),
            }),
            ..TexturePack::default()
        })
    }

    pub fn convert(
        &self,
        destination: &Path,
        mut progress: impl FnMut(usize) -> ControlFlow<()>,
    ) -> Result<(), String> {
        if !metadata(&self.source)?.is_file() {
            return Err(unreadable(&self.source));
        }
        let input = File::open(&self.source).map_err(|_| unreadable(&self.source))?;
        astc2dds::convert(input, destination, astc2dds::Format::Bc3, |done| {
            progress(done.textures as usize)
        })
        .map_err(|err| {
            if let Some(io) = err.downcast_ref::<std::io::Error>() {
                return format!("We couldn’t convert the HD textures. {io}");
            }
            "We couldn’t convert this Android pack. Try the PCSX2 version (DDS or PNG).".to_owned()
        })?;
        // Also check the texture IDs against the PCSX2 naming rules.
        let files = std::fs::read_dir(destination).map_err(|_| unreadable(destination))?;
        for entry in files {
            let path = entry.map_err(|_| unreadable(destination))?.path();
            if super::replacement(&path).is_none() {
                return Err(INVALID.into());
            }
        }
        Ok(())
    }
}
