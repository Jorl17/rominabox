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
            group: super::Group::Compatibility,
            key: self.key.into(),
            label: self.name.into(),
            patch: Some(self.name.into()),
            control: None,
            choice: Some(self.enabled.to_string()),
            value: if self.enabled { "On" } else { "Off" }.into(),
            overrides: selection.game_patches.as_ref().map_or_else(
                || {
                    GamePatches::for_key(self.edition)
                        .is_some_and(|p| p.defaults().contains(self.name))
                },
                |p| p.groups.contains(self.name),
            ) != self.enabled,
        }
    }
}

impl Imported {
    pub(in crate::enhancements) fn has_option(
        &self,
        setting: crate::enhancements::Setting,
    ) -> bool {
        super::pcsx2::control(setting).is_some_and(|(key, _)| self.values.contains_key(key))
    }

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

/// Only read the patch files that PCSX2 would find for this executable.
pub(super) fn discover(
    root: &std::path::Path,
    rom: &std::path::Path,
    global: &str,
) -> Result<Vec<crate::enhancements::PatchFile>, String> {
    use crate::enhancements::{patches::PatchSource, pcsx2_files, PatchFile};
    let Some(options) = PatchSource::Pcsx2.choices(rom) else {
        return Ok(Vec::new());
    };
    let folder = super::entries(global)
        .flatten()
        .filter(|e| {
            e.section.eq_ignore_ascii_case("Folders")
                && e.name.eq_ignore_ascii_case("Patches")
                && !e.value.is_empty()
        })
        .last()
        .map_or("patches", |e| e.value);
    let path = pcsx2_files::configured_folder(root, folder)?;
    let dir = match std::fs::read_dir(path) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("Couldn’t open the PCSX2 patches folder.".into()),
    };
    let crc = options.edition.rsplit_once('_').unwrap().1;
    let mut files = Vec::new();
    for entry in dir {
        let path = entry
            .map_err(|_| "Couldn’t read the patches folder.")?
            .path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_uppercase();
        if name.ends_with(".PNACH") && (name.starts_with(&options.edition) || name.starts_with(crc))
        {
            files.push(PatchFile::read(&options, &path)?);
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

pub(super) fn apply_external(
    layers: &[&str],
    files: &mut [crate::enhancements::PatchFile],
    preview: &mut super::Preview,
) {
    if files.is_empty() {
        return;
    }
    let catalog = GamePatches::for_key(&files[0].edition);
    let mut unknown = false;
    for file in files.iter_mut() {
        file.enabled.clear();
    }
    for line in layers
        .iter()
        .flat_map(|text| super::entries(text).flatten())
    {
        if line.section.eq_ignore_ascii_case("EmuCore") {
            for file in files.iter_mut() {
                for name in &file.groups {
                    let Some((key, _)) =
                        GamePatches::dedicated(name).and_then(super::pcsx2::control)
                    else {
                        continue;
                    };
                    if !line.matches(key) {
                        continue;
                    }
                    match super::boolean(line.value) {
                        Some(true) => {
                            file.enabled.insert(name.clone());
                        }
                        Some(false) => {
                            file.enabled.remove(name);
                        }
                        None => (),
                    }
                }
            }
        }
        if !line.section.eq_ignore_ascii_case("Patches")
            || !matches!(line.name, "Enable" | "Disable")
        {
            continue;
        }
        if let Some(file) = files.iter_mut().find(|f| f.groups.contains(line.value)) {
            if line.name == "Enable" {
                file.enabled.insert(line.value.into());
            } else {
                file.enabled.remove(line.value);
            }
        } else if !catalog
            .as_ref()
            .is_some_and(|p| p.groups.contains(line.value))
        {
            unknown = true;
        }
    }
    if !unknown {
        preview.skipped.retain(|s| s.key != "Game patches");
    }
}
