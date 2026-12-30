//! Resolve an automatic BIOS once per export, including a two-platform export.
//! The recipe keeps the author's empty selection so a later build checks again.
use super::{check_cancelled, legal, ErrorStage, ExportError};
use crate::{cores::Transport, systems::FirmwareSource};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::atomic::AtomicBool};

const REPO: &str = "TamaribaEmu/OpenPS2BIOS";
const LICENCE: &str = "data/openps2bios.txt";
pub(super) const MAX_BYTES: u64 = 8 << 20;
const PAGE: usize = 30;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

impl Release {
    fn bios(&self) -> Option<&Asset> {
        if self.draft || self.prerelease {
            return None;
        }
        let tag = &self.tag_name;
        let version = tag.strip_prefix('v').unwrap_or(tag);
        if version.is_empty()
            || !version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        {
            return None;
        }
        let file = format!("OpenPS2BIOS-{version}.bin");
        self.assets
            .iter()
            .find(|asset| asset.state == "uploaded" && asset.name == file)
    }
}

pub(super) struct Download {
    version: String,
    name: String,
    image: Vec<u8>,
}

fn failed(reason: &str) -> ExportError {
    ExportError::new(
        ErrorStage::Refused,
        format!("OpenPS2BIOS {reason}. Try again or add a PS2 BIOS file in Game details."),
    )
}

pub(super) fn fetch(
    source: FirmwareSource,
    transport: &dyn Transport,
    cancelled: &AtomicBool,
) -> Result<Download, ExportError> {
    let FirmwareSource::OpenPs2Bios = source;
    // GitHub lists releases newest first. A release can be published
    // before its binaries, so /latest alone cannot answer this question.
    let mut page = 1;
    loop {
        check_cancelled(cancelled)?;
        let url =
            format!("https://api.github.com/repos/{REPO}/releases?per_page={PAGE}&page={page}");
        let bytes = transport
            .get_limited(&url, 4 << 20)
            .map_err(|_| failed("couldn’t be reached"))?;
        let releases: Vec<Release> =
            serde_json::from_slice(&bytes).map_err(|_| failed("releases couldn’t be read"))?;
        for release in &releases {
            let Some(asset) = release.bios() else {
                continue;
            };
            check_cancelled(cancelled)?;
            let digest = asset
                .digest
                .as_deref()
                .filter(|_| matches!(asset.size, 4194304 | 8388608))
                .ok_or_else(|| failed("could not be verified"))?;
            let url = format!(
                "https://github.com/{REPO}/releases/download/{}/{}",
                release.tag_name, asset.name
            );
            let image = transport
                .get_limited(&url, asset.size)
                .map_err(|_| failed("couldn’t be downloaded"))?;
            if image.len() as u64 != asset.size
                || format!("sha256:{:x}", Sha256::digest(&image)) != digest
            {
                return Err(failed("could not be verified"));
            }
            return Ok(Download {
                name: asset.name.clone(),
                version: release.tag_name.clone(),
                image,
            });
        }
        if releases.len() < PAGE {
            return Err(failed("has no release with a BIOS file"));
        }
        page += 1;
    }
}

impl Download {
    pub(super) fn write(&self, destination: &Path) -> Result<String, ExportError> {
        let name = format!("pcsx2/bios/{}", self.name);
        let path = destination.join(&name);
        fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| fs::write(&path, &self.image))
            .map_err(|error| ExportError::io(ErrorStage::Stage, &path, error))?;
        if !crate::enhancements::ps2_bios(&path) {
            return Err(failed("could not be verified"));
        }
        Ok(name)
    }

    pub(super) fn licence(&self) -> legal::Row {
        legal::Row {
            group: legal::Group::Data,
            title: "OpenPS2BIOS".into(),
            version: self.version.clone(),
            licence: "MIT".into(),
            file: LICENCE.into(),
            copyright: String::new(),
        }
    }
}

/// The builder supplies this licence only for games using the download.
pub(super) fn write_licence(folder: &Path, row: &legal::Row) -> Result<bool, ExportError> {
    if row.file != LICENCE {
        return Ok(false);
    }
    let path = folder.join(LICENCE);
    let text = include_str!("../../../../../licenses/data/openps2bios.txt");
    let (_, licence) = text
        .split_once("MIT License")
        .expect("OpenPS2BIOS MIT licence");
    let notice = format!(
        "OpenPS2BIOS {}\nhttps://github.com/{REPO}\n\nMIT License{licence}",
        row.version
    );
    fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::write(&path, notice))
        .map_err(|error| ExportError::io(ErrorStage::Stage, &path, error))?;
    Ok(true)
}
