use std::{fs::File, io::Read, path::Path};

/// The first 256 bytes of a GameCube IPL are its plain-text version record.
/// Dolphin searches Sys/GC/{USA,EUR,JAP}/IPL.bin for the original fonts.
/// US and Japanese systems share the NTSC ROM.
pub(crate) fn gamecube_ipl(path: &Path) -> Option<&'static str> {
    let mut image = File::open(path).ok()?;
    if image.metadata().ok()?.len() != 2 << 20 {
        return None;
    }
    let mut header = [0; 256];
    image.read_exact(&mut header).ok()?;
    let version = std::str::from_utf8(header.split(|&b| b == 0).next()?).ok()?;
    if !version.starts_with("(C) 1999-") || !version.contains("Nintendo.") || !version.contains("ArtX Inc.") {
        return None;
    }
    Some(if version.contains("PAL ") && !version.contains("MPAL ") {
        "EUR"
    } else {
        "USA"
    })
}
