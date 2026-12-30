//! PCSX2 lists each patch on a separate Enable or Disable line. Keep each
//! choice under its own key so later layers can override a single group.
use super::{Adapter, Change, Entry, Imported, Rule, Selection, INVALID};
use crate::enhancements::GamePatches;

pub(super) fn setting(
    entry: &Entry<'_>,
    rules: &[Rule<'_>],
    patches: &Option<GamePatches>,
) -> Option<(String, String)> {
    let enabled = match entry.name {
        "Enable" => true,
        "Disable" => false,
        _ => return None,
    };
    let patches = patches.as_ref()?;
    if !patches.groups.contains(entry.value) {
        return None;
    }
    let key = if let Some(setting) = GamePatches::dedicated(entry.value) {
        rules
            .iter()
            .find(|r| r.control.is_some_and(|c| c.key == setting))?
            .key
            .to_owned()
    } else {
        format!("Patches/{}/{}", patches.edition, entry.value)
    };
    Some((key, enabled.to_string()))
}

pub(in crate::enhancements) struct Override<'a> {
    key: &'a str,
    pub(in crate::enhancements) edition: &'a str,
    pub(in crate::enhancements) name: &'a str,
    pub(in crate::enhancements) enabled: bool,
}

impl Override<'_> {
    pub(super) fn change(&self, selection: &Selection) -> Change {
        Change {
            key: self.key.into(),
            label: self.name.into(),
            patch: Some(self.name.into()),
            control: None,
            choice: Some(self.enabled.to_string()),
            value: if self.enabled { "On" } else { "Off" }.into(),
            overrides: selection
                .game_patches
                .as_ref()
                .is_some_and(|p| p.groups.contains(self.name))
                != self.enabled,
        }
    }
}

impl Imported {
    pub(in crate::enhancements) fn patches(&self) -> Result<Vec<Override<'_>>, String> {
        let mut result = Vec::new();
        let mut choices = None;
        for (key, value) in &self.values {
            let Some(group) = key.strip_prefix("Patches/") else {
                continue;
            };
            let (edition, name) = group.split_once('/').ok_or(INVALID)?;
            if self.adapter != Adapter::Pcsx2 || GamePatches::dedicated(name).is_some() {
                return Err(INVALID.into());
            }
            if choices.is_none() {
                choices = GamePatches::for_key(edition);
            }
            let patches = choices.as_ref().ok_or(INVALID)?;
            if patches.edition != edition || !patches.groups.contains(name) {
                return Err(INVALID.into());
            }
            result.push(Override {
                key,
                edition,
                name,
                enabled: value.parse().map_err(|_| INVALID)?,
            });
        }
        Ok(result)
    }
}
