//! A Windows game is one program file that contains the game's launcher
//! followed by the rest of the game in packed form. The first time someone
//! starts the game, we unpack the rest into a folder under that person's
//! local application data, which the game's sandbox can read but not write,
//! and run the game from there. We unpack in `launcher/windows/unpack.c`.
//!
//! The file contains the launcher's bytes, then every other file of the
//! game as one zstd frame each, then an index, then a trailer.
//!
//! ```text
//! index    "RIBPACK1"
//!          u16 + runtime folder, under the local application data, with "/"
//!          u16 + the launcher's name in that folder
//!          [32] the launcher's SHA-256 (the bytes before the first file)
//!          u32 + the dialog's logo (PNG)
//!          u32 + the dialog's lettering (TrueType)
//!          u32 file count, then per file:
//!            u16 + path under the folder, with "/"
//!            u64 where its frame starts, u64 the frame's length, u64 its size
//!            [32] its SHA-256
//!            u8 1 when we check all of it at each launch, 0 for only its ends
//!            [32] SHA-256 of its first and last 64 KB
//! trailer  u64 where the index starts, u64 its length, "RIBTAIL1"
//! ```
//!
//! All numbers are little-endian. At each launch we check the programs whole
//! and every other file only by its size and ends, which is fast for any disc.

use crate::export_error::{ErrorStage, ExportError};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const INDEX_MAGIC: &[u8; 8] = b"RIBPACK1";
const TRAILER_MAGIC: &[u8; 8] = b"RIBTAIL1";
/// How much of each end of a file we read at launch.
const END: u64 = 64 * 1024;
/// The dialog we show while we unpack a game on its first launch, with the
/// builder's logo and the lettering of the ROM-in-a-Box menus.
const DIALOG_LOGO: &[u8] = include_bytes!("../../../../src-tauri/icons/icon-large.png");
const DIALOG_FONT: &[u8] = include_bytes!("../../../../../integrations/designs/native/ScienceGothic-Bold.ttf");

struct Entry {
    path: String,
    offset: u64,
    packed: u64,
    size: u64,
    whole: [u8; 32],
    read_whole: bool,
    ends: [u8; 32],
}

/// Leave space for the executable metadata even after the last frame.
/// No write to the output file can take it across the limit.
pub(super) const PROGRAM_LIMIT: u64 = (1 << 32) - (16 << 20);

/// The encoder unwraps errors from Read and Write. Stop feeding it after a
/// failed operation or cancellation and return the original error to the author.
struct Encoding<'a> {
    cancelled: &'a AtomicBool,
    error: std::cell::Cell<Option<io::Error>>,
    full: std::cell::Cell<bool>,
}

struct Hashing<'a, R> {
    inner: R,
    hash: Sha256,
    read: u64,
    state: &'a Encoding<'a>,
}

impl<R: Read> Read for Hashing<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.state.full.get() || self.state.cancelled.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let count = match self.inner.read(buffer) {
            Ok(count) => count,
            Err(error) => {
                self.state.error.set(Some(error));
                self.state.full.set(true);
                return Ok(0);
            }
        };
        self.hash.update(&buffer[..count]);
        self.read += count as u64;
        Ok(count)
    }
}

struct Counting<'a, W> {
    inner: W,
    written: u64,
    limit: u64,
    state: &'a Encoding<'a>,
}

impl<W: Write> Write for Counting<'_, W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.state.full.get() || buffer.len() as u64 > self.limit - self.written {
            self.state.full.set(true);
        } else if let Err(error) = self.inner.write_all(buffer) {
            self.state.error.set(Some(error));
            self.state.full.set(true);
        } else {
            self.written += buffer.len() as u64;
        }
        Ok(buffer.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(super) fn ends_of(path: &Path, size: u64) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let head = size.min(END);
    let mut buffer = vec![0u8; head as usize];
    file.read_exact(&mut buffer)?;
    hash.update(&buffer);
    let tail = size.min(END);
    file.seek(SeekFrom::Start(size - tail))?;
    buffer.resize(tail as usize, 0);
    file.read_exact(&mut buffer)?;
    hash.update(&buffer);
    Ok(hash.finalize().into())
}

/// Every file under `folder` except `launcher`, by its path under `folder`
/// with "/", in a fixed order.
pub(super) fn files(folder: &Path, launcher: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(directory) = waiting.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            #[cfg(windows)]
            if crate::files::linked(&fs::symlink_metadata(&path)?) {
                return Err(io::Error::other("A game folder contains a link."));
            }
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) {
                return Err(io::Error::other("A game folder contains a link or special file."));
            }
            if kind.is_dir() {
                waiting.push(path);
            } else if kind.is_file() && path != launcher {
                let relative = path
                    .strip_prefix(folder)
                    .expect("found under the folder")
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                found.push((relative, path));
            }
        }
    }
    found.sort();
    Ok(found)
}

pub(super) fn compressed(path: &Path) -> bool {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    matches!(ext.to_ascii_lowercase().as_str(), "chd" | "zip" | "7z" | "gz" | "zst" | "rvz" | "cso")
}

/// Estimate the program size from the launcher and the files we would
/// pack. Use the same margins and sampling before and after staging.
pub(super) struct ProgramBudget {
    staged: u64,
    total: u64,
    samples: Vec<(u64, PathBuf)>,
}

impl ProgramBudget {
    pub(super) fn new(launcher: u64) -> Self {
        Self {
            staged: launcher,
            total: launcher.saturating_add((DIALOG_FONT.len() + DIALOG_LOGO.len()) as u64 + 4096),
            samples: Vec::new(),
        }
    }

    pub(super) fn staged(&self) -> u64 {
        self.staged
    }

    pub(super) fn reserve(&mut self, size: u64, name_bytes: usize) {
        self.reserve_files(size, 1, name_bytes);
    }

    pub(super) fn reserve_files(&mut self, size: u64, count: usize, name_bytes: usize) {
        self.staged = self.staged.saturating_add(size);
        self.total = self.total.saturating_add(size)
            .saturating_add(size / 128)
            .saturating_add((name_bytes as u64 + 160).saturating_mul(count as u64));
    }

    pub(super) fn file(&mut self, path: &Path, name_bytes: usize) -> Result<(), ExportError> {
        let size = fs::metadata(path).map_err(failed(path))?.len();
        self.reserve(size, name_bytes);
        if size >= 64 << 20 && !compressed(path) {
            self.samples.push((size, path.to_owned()));
        }
        Ok(())
    }

    pub(super) fn fits(self, limit: u64, cancelled: &AtomicBool) -> Result<bool, ExportError> {
        let budget = limit.saturating_sub(limit / 20);
        let mut total = self.total;
        if total <= budget {
            return Ok(true);
        }
        if total > limit.saturating_mul(2) {
            return Ok(false);
        }
        // Sample only marginal exports. Use the least compressible sample
        // and leave more space for the parts we didn't read.
        let budget = budget.saturating_sub(limit / 20);
        for (size, path) in self.samples {
            super::check_cancelled(cancelled)?;
            let estimate = sampled_size(&path, size, cancelled)?;
            total -= size.saturating_sub(estimate);
            if total <= budget {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(super) fn fits(
    app: &Path,
    launcher: &Path,
    limit: u64,
    cancelled: &AtomicBool,
) -> Result<bool, ExportError> {
    let mut budget = ProgramBudget::new(fs::metadata(launcher).map_err(failed(launcher))?.len());
    for (name, path) in files(app, launcher).map_err(failed(app))? {
        budget.file(&path, name.len())?;
    }
    budget.fits(limit, cancelled)
}

fn sampled_size(path: &Path, size: u64, cancelled: &AtomicBool) -> Result<u64, ExportError> {
    const SAMPLE: u64 = 256 << 10;
    let mut file = File::open(path).map_err(failed(path))?;
    let mut data = vec![0; SAMPLE as usize];
    let mut largest = 0;
    for part in 0..17 {
        super::check_cancelled(cancelled)?;
        file.seek(SeekFrom::Start((size - SAMPLE) * part / 16)).map_err(failed(path))?;
        file.read_exact(&mut data).map_err(failed(path))?;
        let packed = ruzstd::encoding::compress_to_vec(&data[..], ruzstd::encoding::CompressionLevel::Fastest);
        largest = largest.max(packed.len() as u64);
        if largest >= SAMPLE {
            return Ok(size);
        }
    }
    Ok(size * largest.max(SAMPLE / 2) / SAMPLE)
}

fn is_program(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".dll") || lower.ends_with("/content.index")
}

/// The error for a failure to read or write `path` while we pack.
fn failed(path: &Path) -> impl Fn(io::Error) -> ExportError + '_ {
    move |error| ExportError::io(ErrorStage::Sign, path, error)
}

fn short(text: &str, stage: ErrorStage) -> Result<u16, ExportError> {
    u16::try_from(text.len()).map_err(|_| ExportError::new(stage, format!("a name is too long to pack: {text}")))
}

/// How many characters of the pack's id we use in the folder name.
pub(crate) const PACK_ID_CHARS: usize = 8;

/// Pack the Windows game laid out in `folder`, with `launcher` as its
/// program, into the single program `destination`. We unpack the game into
/// the folder `runtime` under the local application data, with the pack's
/// id added, so we never unpack a new export over the copy that is running.
pub(crate) fn pack(
    folder: &Path,
    launcher: &Path,
    runtime: &str,
    destination: &Path,
    cancelled: &AtomicBool,
) -> Result<(), ExportError> {
    if !pack_with_limit(folder, launcher, runtime, destination, cancelled, PROGRAM_LIMIT)? {
        return Err(ExportError::new(ErrorStage::Sign, "The player and its support files are too large for a Windows program."));
    }
    Ok(())
}

pub(super) fn pack_with_limit(
    folder: &Path,
    launcher: &Path,
    runtime: &str,
    destination: &Path,
    cancelled: &AtomicBool,
    limit: u64,
) -> Result<bool, ExportError> {
    let state = Encoding { cancelled, error: Default::default(), full: Default::default() };
    let head = fs::read(launcher).map_err(failed(launcher))?;
    let head_hash: [u8; 32] = Sha256::digest(&head).into();
    let mut output = Counting {
        inner: BufWriter::new(File::create(destination).map_err(failed(destination))?),
        written: 0,
        limit,
        state: &state,
    };
    output.write_all(&head).map_err(failed(destination))?;

    let mut entries = Vec::new();
    for (relative, path) in files(folder, launcher).map_err(failed(folder))? {
        if cancelled.load(Ordering::SeqCst) {
            return Err(ExportError::new(ErrorStage::Cancelled, "Export cancelled"));
        }
        let Some(entry) = encode(&mut output, relative, &path)? else {
            return Ok(false);
        };
        entries.push(entry);
    }
    let program = launcher
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    finish_pack(&mut output, destination, runtime, &program, head_hash, [DIALOG_LOGO, DIALOG_FONT], &entries)
}

type Output<'a> = Counting<'a, BufWriter<File>>;

fn encode(output: &mut Output<'_>, relative: String, path: &Path) -> Result<Option<Entry>, ExportError> {
    let state = output.state;
    let size = fs::metadata(path).map_err(failed(path))?.len();
    let offset = output.written;
    let mut reading = Hashing {
        inner: BufReader::new(File::open(path).map_err(failed(path))?),
        hash: Sha256::new(),
        read: 0,
        state,
    };
    let level = if compressed(path) {
        ruzstd::encoding::CompressionLevel::Uncompressed
    } else {
        ruzstd::encoding::CompressionLevel::Fastest
    };
    ruzstd::encoding::compress(&mut reading, &mut *output, level);
    super::check_cancelled(state.cancelled)?;
    if let Some(error) = state.error.take() {
        return Err(failed(path)(error));
    }
    if state.full.get() {
        return Ok(None);
    }
    if reading.read != size {
        return Err(ExportError::new(ErrorStage::Sign, format!("{} changed while it was packed", path.display())));
    }
    Ok(Some(Entry {
        ends: ends_of(path, size).map_err(failed(path))?,
        read_whole: is_program(&relative),
        path: relative,
        offset,
        packed: output.written - offset,
        size,
        whole: reading.hash.finalize().into(),
    }))
}

fn revision(head_hash: [u8; 32], entries: &[Entry]) -> String {
    // The pack's id is a hash of the name and content of every file.
    let mut id = Sha256::new();
    id.update(head_hash);
    for entry in entries {
        id.update(entry.path.as_bytes());
        id.update([0]);
        id.update(entry.whole);
    }
    let id = format!("{:x}", id.finalize());
    id[..PACK_ID_CHARS].to_string()
}

fn finish_pack(
    output: &mut Output<'_>,
    destination: &Path,
    runtime: &str,
    program: &str,
    head_hash: [u8; 32],
    artwork: [&[u8]; 2],
    entries: &[Entry],
) -> Result<bool, ExportError> {
    let stage = ErrorStage::Sign;
    let state = output.state;

    let id = revision(head_hash, entries);
    let runtime = format!("{runtime}-{id}");
    let mut index = Vec::new();
    index.extend_from_slice(INDEX_MAGIC);
    for text in [runtime.as_str(), program] {
        index.extend_from_slice(&short(text, stage)?.to_le_bytes());
        index.extend_from_slice(text.as_bytes());
    }
    index.extend_from_slice(&head_hash);
    for blob in artwork {
        index.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        index.extend_from_slice(blob);
    }
    index.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for entry in entries {
        index.extend_from_slice(&short(&entry.path, stage)?.to_le_bytes());
        index.extend_from_slice(entry.path.as_bytes());
        for number in [entry.offset, entry.packed, entry.size] {
            index.extend_from_slice(&number.to_le_bytes());
        }
        index.extend_from_slice(&entry.whole);
        index.push(u8::from(entry.read_whole));
        index.extend_from_slice(&entry.ends);
    }
    let index_offset = output.written;
    output.write_all(&index).map_err(failed(destination))?;
    output.write_all(&index_offset.to_le_bytes()).map_err(failed(destination))?;
    output.write_all(&(index.len() as u64).to_le_bytes()).map_err(failed(destination))?;
    output.write_all(TRAILER_MAGIC).map_err(failed(destination))?;
    output.flush().map_err(failed(destination))?;
    if let Some(error) = state.error.take() {
        return Err(failed(destination)(error));
    }
    let bytes = fs::metadata(destination).map_err(failed(destination))?.len();
    Ok(!state.full.get() && bytes == output.written && bytes <= output.limit)
}

/// Reads the index of a pack from its start.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let slice = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(slice)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn text(&mut self) -> Option<String> {
        let size = u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize;
        String::from_utf8(self.take(size)?.to_vec()).ok()
    }
}

mod core_update;

pub(crate) struct PackedGame {
    file: File,
    runtime: String,
    program_name: String,
    head_hash: [u8; 32],
    head_size: u64,
    artwork: [Vec<u8>; 2],
    entries: Vec<Entry>,
}

// Read the index once. Even a small runtime update can involve a multi-GB disc.
pub(crate) fn open_pack(program: &Path) -> io::Result<PackedGame> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {what}", program.display()));
    let mut file = File::open(program)?;
    let end = file.seek(SeekFrom::End(-24))?;
    let mut trailer = [0; 24];
    file.read_exact(&mut trailer)?;
    if &trailer[16..] != TRAILER_MAGIC {
        return Err(invalid("not a packed game"));
    }
    let index_at = u64::from_le_bytes(trailer[..8].try_into().unwrap());
    let length = u64::from_le_bytes(trailer[8..16].try_into().unwrap());
    if index_at.checked_add(length) != Some(end) || length > 128 << 20 {
        return Err(invalid("index out of the file"));
    }
    file.seek(SeekFrom::Start(index_at))?;
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    let index = bytes.as_slice();
    let mut index = Cursor { bytes: index, at: 0 };
    if index.take(8).ok_or_else(|| invalid("index cut short"))? != INDEX_MAGIC {
        return Err(invalid("no index"));
    }
    let mut parse = || {
        let runtime = index.text()?;
        let program_name = index.text()?;
        let head_hash: [u8; 32] = index.take(32)?.try_into().ok()?;
        let mut artwork = [Vec::new(), Vec::new()];
        for blob in &mut artwork {
            let size = index.u32()? as usize;
            *blob = index.take(size)?.to_vec();
        }
        let mut entries = Vec::new();
        for _ in 0..index.u32()? {
            let path = index.text()?;
            entries.push(Entry {
                path,
                offset: index.u64()?,
                packed: index.u64()?,
                size: index.u64()?,
                whole: index.take(32)?.try_into().ok()?,
                read_whole: index.take(1)?[0] != 0,
                ends: index.take(32)?.try_into().ok()?,
            });
        }
        Some((runtime, program_name, head_hash, artwork, entries))
    };
    let (runtime, program_name, head_hash, artwork, entries) = parse().ok_or_else(|| invalid("index cut short"))?;
    if !safe_path(&program_name) || program_name.contains('/') {
        return Err(invalid("invalid launcher name"));
    }
    let mut head_size = index_at;
    for Entry { path: name, offset, packed, .. } in &entries {
        if !safe_path(name) || !offset.checked_add(*packed).is_some_and(|end| end <= index_at) {
            return Err(invalid("a file outside the game"));
        }
        head_size = head_size.min(*offset);
    }
    Ok(PackedGame { file, runtime, program_name, head_hash, head_size, artwork, entries })
}

fn safe_path(name: &str) -> bool {
    !name.contains(['\\', ':']) && name.split('/').all(|part| !part.is_empty() && !part.ends_with(['.', ' ']))
}

fn decode(file: &mut File, entry: &Entry, mut out: impl Write) -> io::Result<()> {
    let Entry { offset, packed, size, whole, .. } = *entry;
    file.seek(SeekFrom::Start(offset))?;
    #[cfg(test)]
    core_update_tests::DECODED.set(core_update_tests::DECODED.get() + size);
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(file.take(packed))
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    let mut digest = Sha256::new();
    let mut left = size;
    let mut block = vec![0; 256 * 1024];
    loop {
        let n = decoder.read(&mut block)?;
        if n == 0 { break; }
        left = left.checked_sub(n as u64).ok_or_else(|| io::Error::other("File too large"))?;
        digest.update(&block[..n]);
        out.write_all(&block[..n])?;
    }
    if left != 0 || <[u8; 32]>::from(digest.finalize()) != whole {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "The packed file is damaged."));
    }
    out.flush()
}

/// Read only the inventory when removing installed content.
pub(super) fn content_index(program: &Path) -> io::Result<Option<String>> {
    let mut pack = open_pack(program)?;
    let name = format!("{}/{}", crate::launch_contract::windows_part!(Resources), super::supporting::INDEX);
    for entry in pack.entries {
        if entry.path == name {
            if entry.size > 64 << 20 {
                return Err(io::Error::other("The game file list is too large."));
            }
            let mut text = Vec::new();
            decode(&mut pack.file, &entry, &mut text)?;
            return String::from_utf8(text).map(Some).map_err(io::Error::other);
        }
    }
    Ok(None)
}

fn base_runtime(runtime: &str) -> io::Result<&str> {
    runtime.rsplit_once('-')
        .filter(|(_, id)| id.len() == PACK_ID_CHARS)
        .map(|(base, _)| base)
        .ok_or_else(|| io::Error::other("the runtime folder has no pack id"))
}

/// Unpack the launcher and its resources into a fresh staging directory.
pub(crate) fn unpack(program: &Path, folder: &Path) -> io::Result<()> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {what}", program.display()));
    let PackedGame { mut file, runtime, program_name, head_hash, head_size, entries, .. } = open_pack(program)?;
    file.rewind()?;
    let mut head = Vec::new();
    (&mut file).take(head_size).read_to_end(&mut head)?;
    if <[u8; 32]>::from(Sha256::digest(&head)) != head_hash {
        return Err(invalid("the launcher does not match its hash"));
    }
    base_runtime(&runtime)?;
    let launcher = folder.join(&program_name);
    fs::write(&launcher, head)?;
    for entry in entries {
        let destination = folder.join(&entry.path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        decode(&mut file, &entry, BufWriter::new(File::create(destination)?))?;
    }
    Ok(())
}

/// The runtime folder in the index of `program`, a game made into one
/// program, or None when `program` is not one.
pub(crate) fn packed_runtime(program: &Path) -> Option<String> {
    let mut file = File::open(program).ok()?;
    let length = file.metadata().ok()?.len();
    let trailer_at = length.checked_sub(24)?;
    file.seek(SeekFrom::Start(trailer_at)).ok()?;
    let mut trailer = [0u8; 24];
    file.read_exact(&mut trailer).ok()?;
    if &trailer[16..] != TRAILER_MAGIC {
        return None;
    }
    let index_at = u64::from_le_bytes(trailer[..8].try_into().ok()?);
    if index_at >= trailer_at {
        return None;
    }
    file.seek(SeekFrom::Start(index_at)).ok()?;
    let mut head = [0u8; 10];
    file.read_exact(&mut head).ok()?;
    if &head[..8] != INDEX_MAGIC {
        return None;
    }
    let mut runtime = vec![0u8; u16::from_le_bytes([head[8], head[9]]) as usize];
    file.read_exact(&mut runtime).ok()?;
    String::from_utf8(runtime).ok()
}

#[cfg(test)]
mod core_update_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use rominabox_scratch::Scratch;

    #[test]
    fn reserve_five_percent_of_the_program_limit_for_unsampled_data() {
        let cancel = AtomicBool::new(false);
        let overhead = ProgramBudget::new(0).total;
        let edge = PROGRAM_LIMIT - PROGRAM_LIMIT / 20 - overhead;
        for (size, fits) in [(edge - 1, true), (edge, true), (edge + 1, false)] {
            assert_eq!(ProgramBudget::new(size).fits(PROGRAM_LIMIT, &cancel).unwrap(), fits);
        }
    }

    #[test]
    fn the_limit_includes_the_last_byte_of_the_index() {
        let root = Scratch::dir("rominabox-pack-boundary");
        let app = root.join("Game");
        fs::create_dir_all(app.join("Resources")).unwrap();
        fs::write(app.join("Resources/game.json"), b"{}").unwrap();
        let launcher = app.join("Game.exe");
        fs::write(&launcher, b"MZ launcher").unwrap();
        let output = root.join("Game.exe");
        let cancel = AtomicBool::new(false);
        let write = |limit| pack_with_limit(&app, &launcher, "game", &output, &cancel, limit).unwrap();
        assert!(write(PROGRAM_LIMIT));
        let size = fs::metadata(&output).unwrap().len();
        for limit in [size - 1, size, size + 1] {
            assert_eq!(write(limit), limit >= size);
            assert!(fs::metadata(&output).unwrap().len() <= limit);
            if limit >= size {
                let dest = root.join(limit.to_string());
                fs::create_dir(&dest).unwrap();
                unpack(&output, &dest).unwrap();
                assert_eq!(base_runtime(&packed_runtime(&output).unwrap()).unwrap(), "game");
                assert_eq!(fs::read(dest.join("Resources/game.json")).unwrap(), b"{}");
            }
        }
    }

    /// What we unpack from a packed game is what we packed: the launcher at
    /// its name, every other file at its path, and the runtime folder as we
    /// gave it, so that we can pack the folder again.
    #[test]
    fn a_packed_game_unpacks_to_the_folder_it_was_packed_from() {
        let root = Scratch::dir("rominabox-windows-pack-round-trip");
        let laid_out = root.join("laid-out");
        let files = [
            ("Resources/game.json", b"{\"identity\":\"x\"}".to_vec()),
            ("Resources/game-core.dll", vec![7u8; 300_000]),
            ("Resources/content/game.md", b"the game".to_vec()),
        ];
        for (path, bytes) in &files {
            let file = laid_out.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        let launcher = laid_out.join("Game.exe");
        fs::write(&launcher, b"MZ the launcher").unwrap();
        let program = root.join("Game.exe");
        pack(&laid_out, &launcher, "ROM-in-a-Box/Runtimes/x", &program, &AtomicBool::new(false)).unwrap();

        let unpacked_into = root.join("unpacked");
        fs::create_dir_all(&unpacked_into).unwrap();
        unpack(&program, &unpacked_into).unwrap();

        let packed = open_pack(&program).unwrap();
        assert_eq!(base_runtime(&packed.runtime).unwrap(), "ROM-in-a-Box/Runtimes/x");
        assert_eq!(packed.program_name, "Game.exe");
        assert_eq!(fs::read(unpacked_into.join("Game.exe")).unwrap(), b"MZ the launcher");
        for (path, bytes) in &files {
            assert_eq!(&fs::read(unpacked_into.join(path)).unwrap(), bytes, "{path}");
        }
    }

    /// A pack whose file does not match its hash in the index is refused.
    #[test]
    fn a_damaged_pack_is_refused() {
        let root = Scratch::dir("rominabox-windows-pack-damaged");
        let laid_out = root.join("laid-out");
        fs::create_dir_all(laid_out.join("Resources")).unwrap();
        fs::write(laid_out.join("Resources/game.json"), b"{}").unwrap();
        let launcher = laid_out.join("Game.exe");
        fs::write(&launcher, b"MZ the launcher").unwrap();
        let program = root.join("Game.exe");
        pack(&laid_out, &launcher, "ROM-in-a-Box/Runtimes/x", &program, &AtomicBool::new(false)).unwrap();
        let mut bytes = fs::read(&program).unwrap();
        bytes[0] = b'N';
        fs::write(&program, bytes).unwrap();
        let unpacked_into = root.join("unpacked");
        fs::create_dir_all(&unpacked_into).unwrap();
        assert!(unpack(&program, &unpacked_into).is_err());
    }
}
