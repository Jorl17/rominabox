//! RetroArch sends enabled handler-zero codes to retro_cheat_set at launch.
//! Keep the order supplied by the author. Never copy configuration directives
//! or RetroArch memory operations into the game's settings.
use super::{import, GamePatches, PatchFile, PatchSource, Selection};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const PREFIX: &str = "cht:";

pub(super) fn is_edition(edition: &str) -> bool {
    edition.starts_with(PREFIX)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Adapter {
    component: &'static str,
    enable: Option<&'static str>,
}

impl Adapter {
    pub(super) fn edition(self) -> String {
        format!("{PREFIX}{}", self.component)
    }

    pub(super) fn configure(
        self,
        selection: &Selection,
        applied: &mut super::Applied,
    ) -> Result<(), String> {
        applied.codes = selected(&self.edition(), selection)?;
        if let Some(key) = self.enable.filter(|_| applied.codes.is_some()) {
            applied.options.push(crate::systems::PixelOption {
                key: key.into(),
                value: "enabled".into(),
            });
        }
        Ok(())
    }
}

pub(super) fn source(component: &str) -> Option<PatchSource> {
    // All libretro cores export this symbol, including cores with a no-op handler.
    [
        ("beetle_cygne", None),
        ("beetle_pce_fast", None),
        ("dolphin", Some("dolphin_cheats_enabled")),
        ("gambatte", None),
        ("genesis_plus_gx", None),
        ("mgba", None),
        ("mupen64plus_next", None),
        ("nestopia", None),
        ("pcsx_rearmed", None),
        ("snes9x", None),
    ]
    .into_iter()
    .find(|(id, _)| *id == component)
    .map(|(component, enable)| PatchSource::RetroArch(Adapter { component, enable }))
}

const INVALID: &str = "Choose a RetroArch .cht file with game codes.";
const LIMIT: usize = 4096;

struct Code<'a> {
    label: String,
    value: &'a str,
    enabled: bool,
}

fn parse(text: &str) -> Result<Vec<Code<'_>>, String> {
    if text.len() as u64 > import::INI_LIMIT || text.contains('\0') {
        return Err(INVALID.into());
    }
    let mut fields = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, raw) = line.split_once('=').ok_or(INVALID)?;
        let raw = raw.trim();
        let value = if let Some(quoted) = raw.strip_prefix('"') {
            quoted.strip_suffix('"').ok_or(INVALID)?
        } else {
            raw
        };
        if fields.insert(key.trim(), value).is_some() {
            return Err(INVALID.into());
        }
    }
    let count = fields
        .get("cheats")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| (1..=LIMIT).contains(n))
        .ok_or(INVALID)?;
    let mut codes = Vec::new();
    let mut names = BTreeSet::new();
    let mut suffixes = BTreeMap::new();
    for index in 0..count {
        let field = |key| fields.get(format!("cheat{index}_{key}").as_str()).copied();
        if field("handler").is_some_and(|h| h != "0") {
            return Err(
                "This file includes memory edits. Choose a file with emulator codes only.".into(),
            );
        }
        let value = field("code")
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && s.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                    && !s.contains(['"', '\\', '#'])
            })
            .ok_or(INVALID)?;
        let desc = field("desc")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(value);
        let mut label = desc.to_owned();
        let suffix = suffixes.entry(desc).or_insert(1);
        while !names.insert(label.clone()) {
            *suffix += 1;
            label = format!("{desc} ({suffix})");
        }
        let enabled = match field("enable").unwrap_or("false") {
            "1" | "true" => true,
            "0" | "false" => false,
            _ => return Err(INVALID.into()),
        };
        codes.push(Code {
            label,
            value,
            enabled,
        });
    }
    Ok(codes)
}

pub(super) fn read(options: &GamePatches, path: &Path) -> Result<PatchFile, String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("cht"))
        || !path.symlink_metadata().is_ok_and(|m| m.is_file())
    {
        return Err(INVALID.into());
    }
    let text = import::read(path, import::INI_LIMIT)?.ok_or(INVALID)?;
    let codes = parse(&text)?;
    Ok(PatchFile {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        edition: options.edition.clone(),
        enabled: codes
            .iter()
            .filter(|c| c.enabled)
            .map(|c| c.label.clone())
            .collect(),
        groups: codes.into_iter().map(|c| c.label).collect(),
        text,
        unlabelled: false,
        use_unlabelled: false,
    })
}

fn checked(file: &PatchFile) -> Result<Vec<Code<'_>>, String> {
    let codes = parse(&file.text)?;
    let groups = codes.iter().map(|c| c.label.clone()).collect();
    if file.groups != groups
        || !file.enabled.is_subset(&groups)
        || file.unlabelled
        || file.use_unlabelled
    {
        return Err(INVALID.into());
    }
    Ok(codes
        .into_iter()
        .filter(|c| file.enabled.contains(&c.label))
        .collect())
}

fn encode(codes: &[Code<'_>]) -> Result<String, String> {
    if codes.len() > LIMIT {
        return Err("Select fewer game codes.".into());
    }
    let mut result = format!("cheats = \"{}\"\n", codes.len());
    for (i, code) in codes.iter().enumerate() {
        result.push_str(&format!(
            "cheat{i}_code = \"{}\"\ncheat{i}_enable = \"true\"\n",
            code.value
        ));
    }
    if result.len() as u64 > import::INI_LIMIT {
        return Err("Select fewer game codes.".into());
    }
    Ok(result)
}

fn selected(edition: &str, selection: &Selection) -> Result<Option<String>, String> {
    if selection.only_patch_files || selection.game_patches.is_some() {
        return Err(INVALID.into());
    }
    let mut enabled = Vec::new();
    for file in &selection.patch_files {
        if file.edition != edition {
            return Err("Choose patch files for this emulator.".into());
        }
        enabled.extend(checked(file)?);
    }
    if enabled.is_empty() {
        Ok(None)
    } else {
        encode(&enabled).map(Some)
    }
}

pub(super) fn for_update(file: &PatchFile) -> Result<PatchFile, String> {
    let text = encode(&checked(file)?)?;
    let groups: BTreeSet<_> = parse(&text)?.into_iter().map(|c| c.label).collect();
    Ok(PatchFile {
        text,
        enabled: groups.clone(),
        groups,
        ..file.clone()
    })
}
