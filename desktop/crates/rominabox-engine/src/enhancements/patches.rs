//! Only enable groups present in the core for this edition. The names come
//! from scripts/pcee2/patch_groups.py and the patches stay inside the core.
use super::{pcsx2_files, Setting};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PatchSource {
    Pcsx2,
    RetroArch(super::codes::Adapter),
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GamePatches {
    pub(super) edition: String,
    pub(super) groups: BTreeSet<String>,
}

const WIDE: &str = "Widescreen 16:9";
const PROGRESSIVE: &str = "No-Interlacing";
const MISMATCH: &str = "These patches don’t match this edition. Choose patches for this game.";

type Groups = Vec<(Vec<String>, Vec<String>)>;

fn available(serial: &str, crc: u32) -> GamePatches {
    static GROUPS: OnceLock<Groups> = OnceLock::new();
    let groups = GROUPS.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../integrations/consoles/ps2/patch-groups.json"
        ))
        .expect("built-in patch names")
    });
    let edition = format!("{serial}_{crc:08X}");
    // PCSX2 tries the legacy checksum alone only when no edition file exists.
    let names = [&edition, &format!("{crc:08X}")]
        .into_iter()
        .find_map(|key| {
            groups
                .iter()
                .find(|(_, ids)| ids.binary_search(key).is_ok())
                .map(|(names, _)| names)
        });
    GamePatches {
        edition,
        groups: names.into_iter().flatten().cloned().collect(),
    }
}

impl PatchSource {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Pcsx2 => "pnach",
            Self::RetroArch(_) => "cht",
        }
    }

    pub(super) fn choices(self, rom: &Path) -> Option<GamePatches> {
        match self {
            Self::RetroArch(adapter) => Some(GamePatches {
                edition: adapter.edition(),
                groups: BTreeSet::new(),
            }),
            Self::Pcsx2 => {
                let (serial, crc) = pcsx2_files::identify(rom)?;
                Some(available(&serial, crc))
            }
        }
    }

    pub(super) fn configure(
        self,
        rom: &Path,
        selection: &super::Selection,
        applied: &mut super::Applied,
    ) -> Result<(), String> {
        if let Self::RetroArch(adapter) = self {
            return adapter.configure(selection, applied);
        }
        let overrides = selection
            .imported
            .as_ref()
            .map(super::import::Imported::patches)
            .transpose()?
            .unwrap_or_default();
        let Some(options) = self.choices(rom) else {
            if selection.game_patches.is_some()
                || !overrides.is_empty()
                || !selection.patch_files.is_empty()
                || selection.only_patch_files
            {
                return Err(MISMATCH.into());
            }
            return Ok(());
        };
        let mut selected = options.defaults();
        if let Some(chosen) = &selection.game_patches {
            if options.edition != chosen.edition
                || !chosen.groups.is_subset(&options.groups)
                || chosen
                    .groups
                    .iter()
                    .any(|g| GamePatches::dedicated(g).is_some())
            {
                return Err(MISMATCH.into());
            }
            selected.clone_from(&chosen.groups);
        }
        for item in overrides {
            if item.edition != options.edition || !options.groups.contains(item.name) {
                return Err(MISMATCH.into());
            }
            if item.enabled {
                selected.insert(item.name.to_owned());
            } else {
                selected.remove(item.name);
            }
        }
        let mut external = BTreeSet::new();
        if selection.only_patch_files && selection.patch_files.is_empty() {
            return Err("Add a patch file first.".into());
        }
        let only =
            selection.only_patch_files || selection.patch_files.iter().any(|f| f.use_unlabelled);
        for (i, file) in selection.patch_files.iter().enumerate() {
            let mut text = String::new();
            file.write_selected(&options.edition, &mut text, &mut external)?;
            if !text.is_empty() {
                applied
                    .patch_files
                    .push((format!("{}-{}.pnach", options.edition, i), text));
            }
        }
        if only {
            selected.clear();
        }
        for (name, key, setting) in [
            (WIDE, "pcsx2_widescreen_patches", Setting::Widescreen),
            (
                PROGRESSIVE,
                "pcsx2_no_interlacing_patches",
                Setting::NoInterlacing,
            ),
        ] {
            if let Some(option) = applied.options.iter_mut().find(|p| p.key == key) {
                let explicit = selection.choices.contains_key(&setting)
                    || selection
                        .imported
                        .as_ref()
                        .is_some_and(|i| i.has_option(setting));
                if external.contains(name) {
                    option.value = "enabled".into();
                } else if only {
                    option.value = "disabled".into();
                } else if !explicit && options.enabled_by_default(name) {
                    option.value = "enabled".into();
                }
            }
        }
        selected.retain(|name| !external.contains(name));
        if !selected.is_empty() {
            let mut ini = String::from("[Patches]\n");
            for group in selected {
                ini.push_str(&format!("Enable = {group}\n"));
            }
            applied.game_settings = Some((format!("{}.ini", options.edition), ini));
        }
        Ok(())
    }
}

impl GamePatches {
    fn enabled_by_default(&self, name: &str) -> bool {
        self.groups.contains(name) && matches!(name, WIDE | "High-Res Mode")
    }
    pub(super) fn defaults(&self) -> BTreeSet<String> {
        self.groups
            .iter()
            .filter(|n| Self::dedicated(n).is_none() && self.enabled_by_default(n))
            .cloned()
            .collect()
    }
    pub(super) fn set_defaults(&self, profile: &mut super::Profile) {
        if self.enabled_by_default(WIDE) {
            if let Some(control) = profile
                .controls
                .iter_mut()
                .find(|c| c.key == Setting::Widescreen)
            {
                control.default = "enabled";
            }
        }
    }

    pub(super) fn for_key(key: &str) -> Option<Self> {
        let (serial, crc) = key.rsplit_once('_')?;
        if serial.len() > 20 || crc.len() != 8 {
            return None;
        }
        let result = available(serial, u32::from_str_radix(crc, 16).ok()?);
        (result.edition == key).then_some(result)
    }

    pub(super) fn dedicated(name: &str) -> Option<Setting> {
        match name {
            WIDE => Some(Setting::Widescreen),
            PROGRESSIVE => Some(Setting::NoInterlacing),
            _ => None,
        }
    }

    pub(super) fn controls(&self) -> BTreeMap<String, Setting> {
        self.groups
            .iter()
            .filter_map(|name| Self::dedicated(name).map(|key| (name.clone(), key)))
            .collect()
    }
    /// These two groups already have dedicated core options.
    pub(super) fn separate_controls(&mut self) -> BTreeMap<Setting, bool> {
        BTreeMap::from([
            (Setting::Widescreen, self.groups.remove(WIDE)),
            (Setting::NoInterlacing, self.groups.remove(PROGRESSIVE)),
        ])
    }
}
