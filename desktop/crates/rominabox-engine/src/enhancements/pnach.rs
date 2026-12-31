//! Store a snapshot of the author's patch sections with the project.
//! PCEE2 enables named external sections automatically, so export only the
//! selected sections and leave the commands in their original order.
use super::{import, GamePatches};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PatchFile {
    pub name: String,
    pub edition: String,
    pub text: String,
    pub groups: BTreeSet<String>,
    pub enabled: BTreeSet<String>,
    pub unlabelled: bool,
    pub use_unlabelled: bool,
}

fn sections(
    text: &str,
    mut visit: impl FnMut(&str, &str),
) -> Result<(BTreeSet<String>, bool), String> {
    let mut groups = BTreeSet::new();
    let mut unnamed = false;
    let mut group = "";
    if text.len() as u64 > import::INI_LIMIT || text.contains('\0') {
        return Err("Choose a text patch file up to 2 MB.".into());
    }
    for line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.split("//").next().unwrap_or("").trim();
        if trimmed.starts_with('[') {
            group = trimmed
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .filter(|s| {
                    !s.trim().is_empty() && s.trim() == *s && !s.chars().any(char::is_control)
                })
                .ok_or("This patch file contains a broken section name.")?;
        } else if trimmed
            .split_once('=')
            .is_some_and(|(key, _)| matches!(key.trim(), "patch" | "dpatch"))
        {
            if group.is_empty() {
                unnamed = true;
            } else {
                groups.insert(group.to_string());
            }
        }
        visit(group, line);
    }
    if !unnamed && groups.is_empty() {
        return Err("No patch commands found. Choose a PCSX2 .pnach file.".into());
    }
    Ok((groups, unnamed))
}

impl PatchFile {
    pub(crate) fn read(options: &GamePatches, path: &Path) -> Result<Self, String> {
        if super::codes::is_edition(&options.edition) {
            return super::codes::read(options, path);
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Choose a patch file.")?;
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("pnach"))
            || !path.symlink_metadata().is_ok_and(|m| m.is_file())
        {
            return Err("Choose a PCSX2 .pnach file.".into());
        }
        let stem = path
            .file_stem()
            .and_then(|x| x.to_str())
            .unwrap_or_default();
        let crc = options.edition.rsplit_once('_').unwrap().1;
        let looks_crc = |v: &str| v.len() == 8 && v.bytes().all(|b| b.is_ascii_hexdigit());
        if (looks_crc(stem) && !stem.eq_ignore_ascii_case(crc))
            || stem.split_once('_').is_some_and(|(serial, suffix)| {
                serial.contains('-')
                    && suffix.get(..8).is_some_and(looks_crc)
                    && !stem.to_ascii_uppercase().starts_with(&options.edition)
            })
        {
            return Err("This patch is for another edition of the game.".into());
        }
        let text = import::read(path, import::INI_LIMIT)
            .ok()
            .flatten()
            .ok_or("Couldn’t read this patch file. Choose a text file up to 2 MB.")?;
        let (groups, unlabelled) = sections(&text, |_, _| {})?;
        Ok(Self {
            name: name.into(),
            edition: options.edition.clone(),
            text,
            enabled: groups.clone(),
            groups,
            unlabelled,
            use_unlabelled: unlabelled,
        })
    }

    pub(crate) fn has_codes(&self) -> bool {
        super::codes::is_edition(&self.edition) && !self.enabled.is_empty()
    }

    pub(crate) fn keep_for_update(&self) -> bool {
        !super::codes::is_edition(&self.edition) || self.has_codes()
    }

    /// Projects keep editable sources. The runtime updater only needs the
    /// sections shipped with this game, including an empty selection.
    pub(crate) fn for_update(&self) -> Result<Self, String> {
        if super::codes::is_edition(&self.edition) {
            return super::codes::for_update(self);
        }
        let mut text = String::new();
        self.write_selected(&self.edition, &mut text, &mut BTreeSet::new())?;
        Ok(Self {
            name: self.name.clone(),
            edition: self.edition.clone(),
            text,
            groups: self.enabled.clone(),
            enabled: self.enabled.clone(),
            unlabelled: self.use_unlabelled,
            use_unlabelled: self.use_unlabelled,
        })
    }

    pub(super) fn write_selected(
        &self,
        edition: &str,
        output: &mut String,
        names: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if self.edition != edition
            || !self.enabled.is_subset(&self.groups)
            || self.use_unlabelled && !self.unlabelled
        {
            return Err("Check the patches for this edition.".into());
        }
        if self.enabled.iter().any(|name| !names.insert(name.clone())) {
            return Err(
                "Two selected patch files have the same section name. Select it in just one file."
                    .into(),
            );
        }
        if self.text.is_empty() && self.groups.is_empty() && !self.unlabelled {
            return Ok(());
        }
        let (groups, unnamed) = sections(&self.text, |group, line| {
            if (group.is_empty() && self.use_unlabelled) || self.enabled.contains(group) {
                output.push_str(line);
                output.push('\n');
            }
        })?;
        if groups != self.groups || unnamed != self.unlabelled {
            return Err("Check the sections in the patch file.".into());
        }
        Ok(())
    }
}
