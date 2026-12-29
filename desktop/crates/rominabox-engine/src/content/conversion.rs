//! Optional lossless conversion of a single disc during export.
//!
//! We keep the original files for identification, projects and patches.
//! For the exported game we can substitute a smaller disc if the selected
//! core can read it and we have verified every sector against the source.

use std::fs::{self, File};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;

use super::{extension_of, ContentFile, ContentSet, FileRole, Staging};
use crate::chd_disc::TrackKind;
use crate::export_error::{ErrorStage, ExportError};

#[cfg(test)]
mod tests;
mod worker;

/// Formats eligible for conversion to CHD for a specific core and target.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscFormat {
    DvdIso,
    CdCue,
}

#[derive(Clone, Copy, Debug)]
enum Media {
    Dvd,
    Cd(TrackKind),
}

const DVD_SECTOR: u64 = 2048;
const DVD_HUNK: usize = 32768;
const CD_FRAME: u64 = 2352;
const CD_HUNK_FRAMES: usize = 8;

/// One source disc that we can represent in a single CHD.
#[derive(Debug)]
pub struct Conversion {
    media: Media,
    source: PathBuf,
    entrypoint: PathBuf,
    bytes: u64,
}

fn failed(path: &Path) -> impl Fn(io::Error) -> ExportError + '_ {
    move |error| ExportError::io(ErrorStage::Stage, path, error)
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), ExportError> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(ExportError::new(ErrorStage::Cancelled, "Export cancelled"));
    }
    Ok(())
}

impl Conversion {
    /// Return None for any other layout, including playlists, companion
    /// files and patches. We would lose their relationships by replacing
    /// just the entry point.
    pub fn plan(
        content: &ContentSet,
        permitted: &[DiscFormat],
    ) -> Result<Option<Self>, ExportError> {
        if content.discs != 1
            || content.compressed.is_some()
            || !content.played_patches.is_empty()
            || !content.refused_patches.is_empty()
            || content.patched_name.is_some()
        {
            return Ok(None);
        }
        let (media, input) = match content.files.as_slice() {
            [file]
                if permitted.contains(&DiscFormat::DvdIso)
                    && file.role == FileRole::Game
                    && extension_of(&file.relative) == "iso" =>
            {
                (Media::Dvd, file)
            }
            [sheet, track]
                if permitted.contains(&DiscFormat::CdCue)
                    && sheet.role == FileRole::Game
                    && track.role == FileRole::Named
                    && extension_of(&sheet.relative) == "cue" =>
            {
                let Some(kind) = single_track(sheet, track) else {
                    return Ok(None);
                };
                (Media::Cd(kind), track)
            }
            _ => return Ok(None),
        };
        if !matches!(input.staging, Staging::Copy) {
            return Ok(None);
        }
        let source = &input.source;
        let mut file = File::open(source).map_err(failed(source))?;
        let bytes = file.metadata().map_err(failed(source))?.len();
        let eligible = match media {
            Media::Dvd => dvd_iso(&mut file, bytes).map_err(failed(source))?,
            Media::Cd(_) => bytes != 0 && bytes.is_multiple_of(CD_FRAME),
        };
        Ok(eligible.then(|| Self {
            media,
            source: source.clone(),
            entrypoint: content.entrypoint.with_extension("chd"),
            bytes,
        }))
    }

    /// Bytes in the disc itself, excluding a separate track description.
    pub(crate) fn source_bytes(&self) -> u64 {
        self.bytes
    }

    /// Estimate space before starting chdman. Compress at most 3 MiB in
    /// independently deflated samples, one hunk per region of the image.
    /// Include extra space for the map and for variation across regions.
    pub fn estimated_bytes(&self) -> Result<u64, ExportError> {
        let hunk = match self.media {
            Media::Dvd => DVD_HUNK,
            Media::Cd(_) => CD_HUNK_FRAMES * CD_FRAME as usize,
        };
        let mut file = File::open(&self.source).map_err(failed(&self.source))?;
        estimate(&mut file, self.bytes, hunk).map_err(failed(&self.source))
    }

    /// Use a trusted absolute path to the authoring tool and an isolated
    /// export staging directory. Report progress from zero to one, including
    /// verification. Return None if the result exceeds the available bytes.
    /// The caller keeps staging until it copies the returned game file.
    pub fn convert(
        &self,
        chdman: &Path,
        staging: &Path,
        max_bytes: u64,
        cancelled: &AtomicBool,
        mut progress: impl FnMut(f32),
    ) -> Result<Option<ContentSet>, ExportError> {
        check_cancelled(cancelled)?;
        if !chdman.is_absolute() || !chdman.is_file() {
            return Err(ExportError::new(
                ErrorStage::Missing,
                "The disc converter is missing.",
            ));
        }
        progress(0.0);
        check_cancelled(cancelled)?;
        let folder = staging.join("disc-conversion");
        fs::create_dir(&folder).map_err(failed(&folder))?;
        let image = folder.join("disc.chd");
        let result = worker::run(self, chdman, &folder, max_bytes, cancelled, &mut progress);
        if !matches!(result, Ok(true)) {
            let _ = fs::remove_file(&image);
            let _ = fs::remove_dir(&folder);
            result?;
            return Ok(None);
        }
        progress(1.0);
        Ok(Some(ContentSet {
            entrypoint: self.entrypoint.clone(),
            files: vec![ContentFile {
                source: image,
                relative: self.entrypoint.clone(),
                staging: Staging::Copy,
                role: FileRole::Game,
            }],
            discs: 1,
            patched_name: None,
            refused_patches: Vec::new(),
            compressed: None,
            played_patches: Vec::new(),
        }))
    }
}

/// A small ISO could be a CD. Limit DVD conversion to larger images with
/// an ISO 9660 primary volume descriptor and complete 2048-byte sectors.
fn dvd_iso(file: &mut File, bytes: u64) -> io::Result<bool> {
    if bytes <= 1024 * 1024 * 1024 || !bytes.is_multiple_of(DVD_SECTOR) {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(16 * DVD_SECTOR))?;
    let mut signature = [0; 7];
    file.read_exact(&mut signature)?;
    Ok(&signature == b"\x01CD001\x01")
}

/// We can substitute this sheet only if the entire data track starts
/// at sector zero. Keep audio, extra indexes, gaps and flags as authored.
fn single_track(sheet: &ContentFile, track: &ContentFile) -> Option<TrackKind> {
    let Staging::Bytes(bytes) = &sheet.staging else {
        return None;
    };
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    let file = lines.next()?;
    let kind = lines.next()?;
    let name = track.relative.to_str()?;
    if !file.eq_ignore_ascii_case(&format!("FILE \"{name}\" BINARY"))
        || !lines.next()?.eq_ignore_ascii_case("INDEX 01 00:00:00")
        || lines.next().is_some()
        || track.source.to_str()?.contains(['"', '\r', '\n'])
    {
        return None;
    }
    if kind.eq_ignore_ascii_case("TRACK 01 MODE1/2352") {
        Some(TrackKind::Mode1Raw)
    } else if kind.eq_ignore_ascii_case("TRACK 01 MODE2/2352") {
        Some(TrackKind::Mode2Raw)
    } else {
        None
    }
}

fn estimate(file: &mut File, bytes: u64, hunk: usize) -> io::Result<u64> {
    let mut buffer = vec![0; hunk];
    let hunks = bytes.div_ceil(hunk as u64);
    let count = hunks.min(96);
    let mut sum = 0.0;
    let mut squares = 0.0;
    for index in 0..count {
        // A regular interval can coincide with padding in every region.
        // Vary the position within each region, repeatably for each export.
        let first = index * hunks / count;
        let width = (index + 1) * hunks / count - first;
        let within = u64::from(crc32fast::hash(&index.to_le_bytes())) % width;
        let offset = (first + within) * hunk as u64;
        file.seek(SeekFrom::Start(offset))?;
        let n = (bytes - offset).min(hunk as u64) as usize;
        file.read_exact(&mut buffer[..n])?;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("hunk", options)?;
        zip.write_all(&buffer[..n])?;
        let ratio = zip.finish()?.into_inner().len() as f64 / n as f64;
        sum += ratio;
        squares += ratio * ratio;
    }
    let mean = sum / count as f64;
    let variance = (squares / count as f64 - mean * mean).max(0.0);
    let allowance = 0.05 + 3.0 * (variance / count as f64).sqrt();
    Ok(((mean + allowance) * bytes as f64).ceil() as u64 + 64 * 1024)
}
