//! Requests shared by the desktop and command line. Show only settings that
//! all selected builds can apply to the game.
use super::{for_game, Control, Target};
use crate::packaging::ExportTarget;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    #[serde(rename = "system")]
    console: String,
    target: ExportTarget,
    #[serde(default)]
    intel_macs: bool,
    #[serde(default)]
    both_platforms: bool,
    #[serde(default)]
    pack: Option<Pack>,
    #[serde(default)]
    patch_files: Vec<PathBuf>,
    rom: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    rom: PathBuf,
    path: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    patch_files: Vec<super::PatchFile>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    default_patches: std::collections::BTreeSet<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    patch_controls: std::collections::BTreeMap<String, super::Setting>,
    controls: Vec<Control>,
    quality: Vec<super::quality::Preset>,
    intel_macs_available: bool,
    textures: Option<Textures>,
    settings_import: Option<super::import::Adapter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_patches: Option<super::GamePatches>,
    #[serde(skip_serializing_if = "Option::is_none")]
    patch_format: Option<&'static str>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    matched_patches: std::collections::BTreeMap<super::Setting, bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Textures {
    accepts_zip: bool,
    accepts_7z: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    conversion: Option<crate::content::textures::PackConversion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    images: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    has_bc7: bool,
}

impl Query {
    /// With a pack, check its game, image names and layout before accepting it.
    /// No game data is copied during discovery.
    pub fn check(self) -> Result<Available, String> {
        let intel_macs_available = for_game(&self.console, Target::MacosX86_64).is_ok();
        let platforms = if self.both_platforms {
            &ExportTarget::ALL[..]
        } else {
            std::slice::from_ref(&self.target)
        };
        let mut targets = platforms
            .iter()
            .flat_map(|platform| platform.targets(self.intel_macs && intel_macs_available));
        let mut profile = for_game(&self.console, targets.next().unwrap())?;
        for target in targets {
            let other = for_game(&self.console, target)?;
            profile.controls.retain(|c| {
                other
                    .controls
                    .iter()
                    .any(|o| c.key == o.key && c.choices == o.choices && c.default == o.default)
            });
            if profile.settings_import != other.settings_import || profile.controls.is_empty() {
                profile.settings_import = None;
            }
            if profile.patch_source != other.patch_source {
                profile.patch_source = None;
            }
            if profile.textures != other.textures {
                profile.textures = None;
            }
        }
        let inspected = if let Some(pack) = self.pack {
            let adapter = profile
                .textures
                .ok_or("This game doesn't support HD textures.")?;
            Some(adapter.inspect(&pack.rom, &pack.path)?)
        } else {
            None
        };
        let mut game_patches = profile
            .patch_source
            .zip(self.rom.as_deref())
            .and_then(|(source, rom)| source.choices(rom));
        let patch_files = self
            .patch_files
            .iter()
            .map(|path| {
                super::PatchFile::read(
                    game_patches
                        .as_ref()
                        .ok_or("Choose a supported game for this patch.")?,
                    path,
                )
            })
            .collect::<Result<Vec<_>, String>>()?;
        if let Some(p) = &game_patches {
            p.set_defaults(&mut profile);
        }
        let default_patches = game_patches
            .as_ref()
            .map(super::GamePatches::defaults)
            .unwrap_or_default();
        let patch_controls = game_patches
            .as_ref()
            .map(super::GamePatches::controls)
            .unwrap_or_default();
        let matched_patches = game_patches
            .as_mut()
            .filter(|_| profile.patch_source == Some(super::PatchSource::Pcsx2))
            .map(super::GamePatches::separate_controls)
            .unwrap_or_default();
        Ok(Available {
            default_patches,
            patch_files,
            patch_controls,
            patch_format: profile.patch_source.map(super::PatchSource::extension),
            game_patches,
            matched_patches,
            quality: profile.quality(),
            controls: profile.controls,
            settings_import: profile.settings_import,
            intel_macs_available,
            textures: profile.textures.map(|adapter| Textures {
                accepts_zip: true,
                accepts_7z: true,
                conversion: adapter.conversion(),
                images: inspected.as_ref().map(|plan| plan.count),
                has_bc7: inspected.as_ref().is_some_and(|plan| !plan.bc7.is_empty()),
            }),
        })
    }
}
