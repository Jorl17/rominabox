//! Read the ISO 9660 directory entries for SYSTEM.CNF and the BOOT2
//! executable, without searching through game data for a serial.

use crate::content::{collect_for, FileRole};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

const SECTOR: usize = 2048;

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

pub(in crate::enhancements) fn identify(path: &Path) -> Option<(String, u32)> {
    let image = match extension(path).as_str() {
        "m3u" | "cue" => {
            collect_for(path, Some("ps2"))
                .ok()?
                .files
                .into_iter()
                .find(|f| {
                    f.role == FileRole::Named
                        && !matches!(extension(&f.source).as_str(), "m3u" | "cue")
                })?
                .source
        }
        "iso" | "chd" => path.to_owned(),
        _ => return None,
    };
    let mut file = BufReader::new(File::open(&image).ok()?);
    if extension(&image) == "chd" {
        let chd = chd::Chd::open(file, None).ok()?;
        let width = chd.header().unit_bytes() as usize;
        if !matches!(width, SECTOR | 2336 | 2352 | 2448)
            || !(1..=(4 << 20)).contains(&chd.header().hunk_size())
        {
            return None;
        }
        identify_image(&mut chd::read::ChdReader::new(chd), &[width])
    } else {
        identify_image(&mut file, &[SECTOR, 2352, 2336])
    }
}

/// A CD sector can include a header before its user data, and a CHD
/// frame can have additional subcode after it.
#[derive(Clone, Copy)]
struct Layout {
    width: usize,
    offset: usize,
}

#[derive(Clone, Copy)]
struct Entry {
    start: u32,
    bytes: usize,
    directory: bool,
}

impl Entry {
    fn parse(record: &[u8]) -> Option<Self> {
        let record = record.get(..usize::from(*record.first()?))?;
        if record.len() < 34 || record[1] != 0 || record[25] & 0x80 != 0 || record[26..28] != [0, 0]
        {
            return None;
        }
        Some(Self {
            start: u32::from_le_bytes(record[2..6].try_into().ok()?),
            bytes: u32::from_le_bytes(record[10..14].try_into().ok()?) as usize,
            directory: record[25] & 2 != 0,
        })
    }

    fn each_sector(
        self,
        file: &mut (impl Read + Seek),
        layout: Layout,
        mut visit: impl FnMut(&[u8]),
    ) -> Option<()> {
        file.seek(SeekFrom::Start(u64::from(self.start) * layout.width as u64))
            .ok()?;
        let mut frame = [0; 2448];
        for at in (0..self.bytes).step_by(SECTOR) {
            file.read_exact(&mut frame[..layout.width]).ok()?;
            visit(&frame[layout.offset..layout.offset + SECTOR.min(self.bytes - at)]);
        }
        Some(())
    }

    fn read(self, file: &mut (impl Read + Seek), layout: Layout, limit: usize) -> Option<Vec<u8>> {
        if self.bytes > limit {
            return None;
        }
        let mut bytes = Vec::with_capacity(self.bytes);
        self.each_sector(file, layout, |part| bytes.extend_from_slice(part))?;
        Some(bytes)
    }
}

fn root(file: &mut (impl Read + Seek), widths: &[usize]) -> Option<(Layout, Entry)> {
    let mut sector = [0u8; 2448];
    for &width in widths {
        if file.seek(SeekFrom::Start(16 * width as u64)).is_err() {
            continue;
        }
        for _ in 0..16 {
            if file.read_exact(&mut sector[..width]).is_err() {
                break;
            }
            for offset in [0, 16, 24, 8] {
                if offset + SECTOR <= width && &sector[offset..offset + 7] == b"\x01CD001\x01" {
                    let entry = Entry::parse(&sector[offset + 156..offset + SECTOR])?;
                    return entry.directory.then_some((Layout { width, offset }, entry));
                }
            }
        }
    }
    None
}

fn find(directory: &[u8], name: &str) -> Option<Entry> {
    for mut sector in directory.chunks(SECTOR) {
        while let Some(&size) = sector.first() {
            if size == 0 {
                break;
            }
            let (record, rest) = sector.split_at_checked(size as usize)?;
            sector = rest;
            let name_len = usize::from(*record.get(32)?);
            let filename = record
                .get(33..33 + name_len)?
                .split(|&c| c == b';' || c == 0)
                .next()?;
            if filename.eq_ignore_ascii_case(name.as_bytes()) {
                return Entry::parse(record);
            }
        }
    }
    None
}

fn serial(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    if bytes.len() < 11
        || !matches!(bytes[4], b'_' | b'-')
        || bytes[8] != b'.'
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'-' | b'.'))
    {
        return None;
    }
    Some(name.to_ascii_uppercase().replace('.', "").replace('_', "-"))
}

fn identify_image(file: &mut (impl Read + Seek), widths: &[usize]) -> Option<(String, u32)> {
    let (layout, root) = root(file, widths)?;
    let mut directory = root.read(file, layout, 1024 * 1024)?;
    let config = find(&directory, "SYSTEM.CNF")?;
    if config.directory {
        return None;
    }
    let config = config.read(file, layout, 64 * 1024)?;
    let boot = config.split(|&byte| byte == b'\n').rev().find_map(|line| {
        let (key, value) = std::str::from_utf8(line).ok()?.split_once('=')?;
        (key.trim() == "BOOT2").then_some(value.trim())
    })?;
    let (device, path) = boot.split_once(':')?;
    if !device.eq_ignore_ascii_case("cdrom0") && !device.eq_ignore_ascii_case("cdrom") {
        return None;
    }
    let mut parts = path
        .split(';')
        .next()?
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .rev();
    let name = parts.next()?;
    let serial = serial(name)?;
    for (depth, part) in parts.rev().enumerate() {
        if depth >= 8 || matches!(part, "." | "..") {
            return None;
        }
        let nested = find(&directory, part)?;
        if !nested.directory {
            return None;
        }
        directory = nested.read(file, layout, 1024 * 1024)?;
    }
    let elf = find(&directory, name)?;
    if elf.directory || !(53..=64 * 1024 * 1024).contains(&elf.bytes) {
        return None;
    }
    // PCSX2 calls this a CRC. In ElfObject::GetCRC the checksum is the
    // XOR of complete little-endian words, excluding sector padding.
    let mut checksum = 0;
    elf.each_sector(file, layout, |bytes| {
        for word in bytes.chunks_exact(4) {
            checksum ^= u32::from_le_bytes(word.try_into().unwrap());
        }
    })?;
    (checksum != 0).then_some((serial, checksum))
}
