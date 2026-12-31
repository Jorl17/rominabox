use super::{preview_for_game, Adapter, Preview, Selection};
use crate::enhancements::{
    for_game,
    pcsx2_files::{self, GameOrigin},
};
use crate::packaging::ExportTarget;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Only an explicit installation request looks at local emulator preferences.
/// A saved project carries just the accepted values in its selection.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    #[serde(rename = "system")]
    console: String,
    target: ExportTarget,
    #[serde(default)]
    selection: Selection,
    scope: Option<super::Group>,
    source: Option<Source>,
    rom: Option<PathBuf>,
    #[serde(default)]
    edits: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Source {
    Installation {
        rom: PathBuf,
        folder: Option<PathBuf>,
        edition: Option<String>,
    },
    File {
        path: PathBuf,
    },
}

#[derive(Serialize)]
pub struct Review {
    #[serde(flatten)]
    preview: Preview,
    #[serde(rename = "patchFiles", skip_serializing_if = "Vec::is_empty")]
    patch_files: Vec<crate::enhancements::PatchFile>,
    global: bool,
    origin: Option<GameOrigin>,
}

impl Request {
    /// Apply global preferences first, then the matching edition, then edits.
    /// No source paths or unrecognised values leave the importer.
    pub fn review(self) -> Result<Review, String> {
        let adapter = for_game(&self.console, self.target.target())?
            .settings_import
            .ok_or("Settings import isn't available for this game.")?;
        let mut data_root = None;
        let mut origin = None;
        let mut global = None;
        let mut game = None;
        let disc = match &self.source {
            Some(Source::Installation { rom, .. }) => Some(rom.clone()),
            _ => self.rom,
        };
        match self.source {
            None => (),
            Some(Source::File { path }) if adapter == Adapter::Libretro => {
                if !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("opt"))
                {
                    return Err("Choose a game settings file (.opt).".into());
                }
                game = Some(
                    super::read(&path, super::INI_LIMIT)?.ok_or("Choose a game settings file.")?,
                );
            }
            Some(source) => {
                if adapter != Adapter::Pcsx2 {
                    return Err("Choose a game settings file.".into());
                }
                let files = match source {
                    Source::Installation {
                        rom,
                        folder,
                        edition,
                    } => pcsx2_files::discover_edition(
                        &rom,
                        folder.as_deref(),
                        None,
                        super::game_settings_path,
                        edition.as_deref(),
                    )?,
                    Source::File { path } => pcsx2_files::discover(
                        std::path::Path::new(""),
                        None,
                        Some(&path),
                        super::game_settings_path,
                    )?,
                };
                data_root = files.root;
                origin = Some(files.origin);
                global = files.global;
                game = files.game;
            }
        }
        let mut layers = global
            .iter()
            .chain(game.iter())
            .chain([&self.edits])
            .map(String::as_str)
            .collect::<Vec<_>>();
        let mut patch_files = if matches!(self.scope, None | Some(super::Group::Compatibility)) {
            if let (Some(root), Some(rom)) = (data_root.as_deref(), disc.as_deref()) {
                super::patches::discover(root, rom, global.as_deref().unwrap_or_default())?
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let mut effective = String::new();
        if data_root.is_some() && (global.is_some() || game.is_some() || !patch_files.is_empty()) {
            if let Some(options) = disc.as_deref().and_then(|rom| {
                for_game(&self.console, self.target.target())
                    .ok()?
                    .patch_source?
                    .choices(rom)
            }) {
                effective.push_str("[EmuCore]\nEnableWideScreenPatches = false\nEnableNoInterlacingPatches = false\n[Patches]\n");
                for name in options
                    .groups
                    .iter()
                    .filter(|n| crate::enhancements::GamePatches::dedicated(n).is_none())
                {
                    effective.push_str(&format!("Disable = {name}\n"));
                }
                layers.insert(0, &effective);
            }
        }
        let mut preview = preview_for_game(
            &self.console,
            self.target,
            &self.selection,
            &layers,
            disc.as_deref(),
            self.scope,
        )?;
        super::patches::apply_external(&layers, &mut patch_files, &mut preview);
        Ok(Review {
            patch_files,
            preview,
            global: global.is_some(),
            origin,
        })
    }
}
