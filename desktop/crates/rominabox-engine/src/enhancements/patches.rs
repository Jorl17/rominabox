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
    pub(super) fn choices(self, rom: &Path) -> Option<GamePatches> {
        match self {
            Self::Pcsx2 => {
                let (serial, crc) = pcsx2_files::identify(rom)?;
                Some(available(&serial, crc))
            }
        }
    }

    pub(super) fn selected(
        self,
        rom: &Path,
        selection: &super::Selection,
    ) -> Result<Option<(String, String)>, String> {
        let overrides = selection
            .imported
            .as_ref()
            .map(super::import::Imported::patches)
            .transpose()?
            .unwrap_or_default();
        if selection.game_patches.is_none() && overrides.is_empty() {
            return Ok(None);
        }
        let options = self.choices(rom).ok_or(MISMATCH)?;
        let mut selected = BTreeSet::new();
        if let Some(chosen) = &selection.game_patches {
            if options.edition != chosen.edition
                || chosen.groups.is_empty()
                || !chosen.groups.is_subset(&options.groups)
                || chosen.groups.contains(WIDE)
                || chosen.groups.contains(PROGRESSIVE)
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
        if selected.is_empty() {
            return Ok(None);
        }
        let mut ini = String::from("[Patches]\n");
        for group in &selected {
            ini.push_str(&format!("Enable = {group}\n"));
        }
        Ok(Some((format!("{}.ini", options.edition), ini)))
    }
}

impl GamePatches {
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

    /// These two groups already have dedicated core options.
    pub(super) fn separate_controls(&mut self) -> BTreeMap<Setting, bool> {
        BTreeMap::from([
            (Setting::Widescreen, self.groups.remove(WIDE)),
            (Setting::NoInterlacing, self.groups.remove(PROGRESSIVE)),
        ])
    }
}
