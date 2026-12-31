//! Optional BC7 to BC3 conversion. Only replace selected DDS files. Keep
//! the original mip levels, other images and the layout of any ZIP archives.
use super::{dds_header, metadata, ImageFormat};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use zip::{ZipArchive, ZipWriter};

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Plan {
    files: HashMap<PathBuf, Source>,
    pub count: usize,
    /// Recompressed entries can grow even though BC3 and BC7 blocks are the same size.
    pub reserve: u64,
}

#[derive(Debug, Eq, PartialEq)]
enum Source {
    Loose,
    Archive(HashSet<usize>),
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub(super) fn loose(&mut self, path: &Path) {
        self.files.insert(path.to_owned(), Source::Loose);
        self.count += 1;
    }

    pub(super) fn archived(&mut self, path: &Path, index: usize, size: u64, compressed: u64) {
        let Source::Archive(entries) = self
            .files
            .entry(path.to_owned())
            .or_insert_with(|| Source::Archive(HashSet::new()))
        else {
            unreachable!()
        };
        entries.insert(index);
        self.count += 1;
        self.reserve = self
            .reserve
            .saturating_add(size.saturating_sub(compressed))
            .saturating_add(size / 100 + 64);
    }

    /// Return false for files that can use the normal copy path.
    pub fn stage(
        &self,
        source: &Path,
        destination: &Path,
        cancelled: &AtomicBool,
        mut advance: impl FnMut(),
    ) -> Result<bool, String> {
        let Some(kind) = self.files.get(source) else {
            return Ok(false);
        };
        let info = metadata(source)?;
        if !info.is_file() {
            return Err(super::unreadable(source));
        }
        let mut write = || -> io::Result<()> {
            let input = BufReader::new(File::open(source)?);
            fs::create_dir_all(destination.parent().unwrap())?;
            let mut out = BufWriter::new(File::create_new(destination)?);
            match kind {
                Source::Loose => {
                    transcode(input, info.len(), &mut out, cancelled)?;
                    advance();
                }
                Source::Archive(entries) => {
                    let mut archive = ZipArchive::new(input)?;
                    let mut writer = ZipWriter::new(&mut out);
                    for i in 0..archive.len() {
                        check(cancelled)?;
                        let mut entry = archive.by_index(i)?;
                        if !entries.contains(&i) {
                            writer.raw_copy_file(entry)?;
                            continue;
                        }
                        writer.start_file(entry.name(), entry.options())?;
                        let len = entry.size();
                        transcode(&mut entry, len, &mut writer, cancelled)?;
                        advance();
                    }
                    writer.finish()?;
                }
            }
            out.flush()
        };
        write().map_err(|e| {
            format!(
                "We couldn’t convert the textures in {}. {e}",
                source.display()
            )
        })?;
        Ok(true)
    }
}

fn check(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::Error::other("Conversion cancelled."));
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Choose a complete BC7 texture pack.",
    )
}

// Decode four rows at a time. Even the smallest mip uses a full 4×4 block.
// Padding stays outside the dimensions recorded in the DDS header.
fn transcode(
    mut input: impl Read,
    len: u64,
    mut out: impl Write,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    let Some((mut header, ImageFormat::Bc7)) = dds_header(&mut input, len) else {
        return Err(invalid());
    };
    let field = |i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    let (mut width, mut height, levels) = (field(16), field(12), field(28).max(1));
    if levels > width.max(height).ilog2() + 1 || field(112) & 0xfe00 != 0 {
        return Err(invalid());
    }
    header[84..88].copy_from_slice(b"DXT5");
    out.write_all(&header)?;
    let mut compressed = vec![0u8; width.div_ceil(4) as usize * 16];
    let mut rgba = vec![0u8; compressed.len() * 4];
    for _ in 0..levels {
        let stride = width.div_ceil(4) as usize * 16;
        let blocks = &mut compressed[..stride];
        for _ in 0..height.div_ceil(4) {
            check(cancelled)?;
            input.read_exact(blocks)?;
            for (i, block) in blocks.chunks_exact(16).enumerate() {
                bcdec_rs::bc7(block, &mut rgba[i * 16..], stride);
            }
            let surface = intel_tex_2::RgbaSurface {
                width: stride as u32 / 4,
                height: 4,
                stride: stride as u32,
                data: &rgba[..stride * 4],
            };
            intel_tex_2::bc3::compress_blocks_into(&surface, blocks);
            out.write_all(blocks)?;
        }
        width = (width / 2).max(1);
        height = (height / 2).max(1);
    }
    // Read through the ZIP checksum and refuse to discard unexpected data.
    if input.read(&mut [0u8])? != 0 {
        return Err(invalid());
    }
    Ok(())
}
