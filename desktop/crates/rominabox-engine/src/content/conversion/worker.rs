//! Run chdman without a console window, then compare the result with
//! the original image using the same CHD reader we use for patching.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread;
use std::time::Duration;

use chd::metadata::MetadataTag;

use super::{check_cancelled, failed, Conversion, Media, DVD_HUNK, DVD_SECTOR};
use crate::chd_disc::{self, TrackKind};
use crate::export_error::{ErrorStage, ExportError};

pub(super) fn run(
    plan: &Conversion,
    tool: &Path,
    folder: &Path,
    limit: u64,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(f32),
) -> Result<bool, ExportError> {
    let image = folder.join("disc.chd");
    let cue = folder.join("disc.cue");
    let mut command = crate::helper::command(tool);
    command.current_dir(folder);
    match plan.media {
        Media::Dvd => {
            command
                .args(["createdvd", "-c", "zlib", "-hs"])
                .arg(DVD_HUNK.to_string())
                .arg("-i")
                .arg(&plan.source);
        }
        Media::Cd(kind) => {
            // We give chdman only the track we collected. Never reopen
            // the author's cue sheet after validating its references.
            let mode = match kind {
                TrackKind::Mode1Raw => "MODE1/2352",
                TrackKind::Mode2Raw => "MODE2/2352",
                _ => {
                    return Err(ExportError::new(
                        ErrorStage::Stage,
                        "Unsupported disc track",
                    ))
                }
            };
            let text = format!(
                "FILE \"{}\" BINARY\n  TRACK 01 {mode}\n    INDEX 01 00:00:00\n",
                plan.source.display()
            );
            fs::write(&cue, text).map_err(failed(&cue))?;
            command.args(["createcd", "-c", "cdzl", "-i", "disc.cue"]);
        }
    }
    command.args(["-o", "disc.chd", "-np", "1"]);
    let made = compress(&mut command, &image, limit, cancelled, progress);
    if matches!(plan.media, Media::Cd(_)) {
        fs::remove_file(&cue).map_err(failed(&cue))?;
    }
    if !made? {
        return Ok(false);
    }
    check_cancelled(cancelled)?;
    progress(0.8);
    let result = compare(plan, &image, cancelled, progress);
    check_cancelled(cancelled)?;
    result.map_err(failed(&image))?;
    Ok(true)
}

fn compress(
    command: &mut Command,
    image: &Path,
    limit: u64,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(f32),
) -> Result<bool, ExportError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed(Path::new(command.get_program())))?;
    let stderr = child.stderr.take().expect("piped standard error");
    let percent = AtomicU8::new(0);
    let (result, details) = thread::scope(|scope| {
        let reader = scope.spawn(|| diagnostics(stderr, &percent));
        let result = wait(&mut child, image, limit, cancelled, &percent, progress);
        if !matches!(result, Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
        (result, reader.join().unwrap_or_default())
    });
    let Some(status) = result? else {
        return Ok(false);
    };
    if !status.success() {
        return Err(ExportError::new(
            ErrorStage::Stage,
            format!("Disc conversion failed ({status}). {}", details.trim()),
        ));
    }
    Ok(fs::metadata(image).map_err(failed(image))?.len() <= limit)
}

fn wait(
    child: &mut Child,
    image: &Path,
    limit: u64,
    cancelled: &AtomicBool,
    percent: &AtomicU8,
    progress: &mut impl FnMut(f32),
) -> Result<Option<std::process::ExitStatus>, ExportError> {
    let mut last = 0;
    loop {
        check_cancelled(cancelled)?;
        if let Some(status) = child.try_wait().map_err(failed(image))? {
            return Ok(Some(status));
        }
        if fs::metadata(image).is_ok_and(|file| file.len() > limit) {
            return Ok(None);
        }
        let current = percent.load(Ordering::Relaxed);
        if current > last {
            progress(0.8 * f32::from(current) / 100.0);
            last = current;
        }
        thread::sleep(Duration::from_millis(75));
    }
}

fn diagnostics(stderr: impl Read, percent: &AtomicU8) -> String {
    let mut message = String::new();
    for line in BufReader::new(stderr).split(b'\r').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        if let Some(value) = line
            .strip_prefix("Compressing, ")
            .and_then(|s| s.split_once('%'))
            .and_then(|(n, _)| n.trim().parse::<f32>().ok())
        {
            percent.store((value as u8).min(100), Ordering::Relaxed);
        } else if message.len() < 2048 {
            message.push_str(&line);
        }
    }
    message
}

fn compare(
    plan: &Conversion,
    image: &Path,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(f32),
) -> io::Result<()> {
    let mismatch = || io::Error::other("The converted disc differs from its source");
    let mut source = BufReader::with_capacity(256 * 1024, File::open(&plan.source)?);
    let mut checked = 0;
    let mut last = 0;
    let mut compare_bytes = |data: &[u8]| {
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::other("Export cancelled"));
        }
        let mut rest = data;
        while !rest.is_empty() {
            let actual = source.fill_buf()?;
            let n = actual.len().min(rest.len());
            if n == 0 || actual[..n] != rest[..n] {
                return Err(mismatch());
            }
            source.consume(n);
            rest = &rest[n..];
        }
        checked += data.len() as u64;
        let percent = checked * 100 / plan.bytes;
        if percent > last && percent < 100 {
            progress(0.8 + percent as f32 * 0.002);
            last = percent;
        }
        Ok(())
    };
    match plan.media {
        Media::Dvd => {
            let mut disc = chd::Chd::open(BufReader::new(File::open(image)?), None)?;
            if disc.header().unit_bytes() != DVD_SECTOR as u32
                || disc.header().logical_bytes() != plan.bytes
                || !disc
                    .metadata_refs()
                    .any(|entry| entry.metatag() == u32::from_be_bytes(*b"DVD "))
            {
                return Err(mismatch());
            }
            let mut raw = chd::read::ChdReader::new(disc).take(plan.bytes);
            io::copy(&mut raw, &mut Compare(&mut compare_bytes))?;
        }
        Media::Cd(kind) => {
            let disc = chd_disc::read(image, "disc").map_err(io::Error::other)?;
            let [track] = disc.tracks.as_slice() else {
                return Err(mismatch());
            };
            if track.kind != kind || track.bytes() != plan.bytes || track.pregap != 0 {
                return Err(mismatch());
            }
            chd_disc::write_track(image, track, &mut Compare(&mut compare_bytes))?;
        }
    }
    if checked != plan.bytes || !source.fill_buf()?.is_empty() {
        return Err(mismatch());
    }
    Ok(())
}

struct Compare<F>(F);

impl<F: FnMut(&[u8]) -> io::Result<()>> Write for Compare<F> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        (self.0)(data)?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
