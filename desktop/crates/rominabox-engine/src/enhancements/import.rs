//! Import only settings we can reproduce with the selected core. Never copy
//! a source file, its paths or unrecognised values into a project.
use super::{for_game, Binding, Control, Group, Profile, Selection, Setting};
use crate::packaging::ExportTarget;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod patches;
mod pcsx2;
mod request;
pub use request::{Request, Review};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};
pub(super) const INI_LIMIT: u64 = 2 * 1024 * 1024;
pub(super) const UNREADABLE: &str =
    "We couldn't read these settings. Choose another settings file.";

pub(super) fn read(path: &Path, limit: u64) -> Result<Option<String>, String> {
    match fs::metadata(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(info) if info.is_file() && info.len() <= limit => {}
        _ => return Err(UNREADABLE.into()),
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_string(&mut text))
        .map_err(|_| UNREADABLE)?;
    if text.len() as u64 > limit || text.contains('\0') {
        return Err(UNREADABLE.into());
    }
    Ok(Some(text))
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Adapter {
    Pcsx2,
    Libretro,
}

/// Canonical source keys and values. Recheck them against the destination
/// profile on every use, including a project from another computer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Imported {
    adapter: Adapter,
    values: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub imported: Imported,
    pub applied: Vec<Change>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub group: Group,
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<Setting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    pub overrides: bool,
}

#[derive(Debug, Serialize, Ord, PartialOrd, Eq, PartialEq)]
pub struct Skipped {
    pub key: &'static str,
    pub reason: &'static str,
}

/// Each source value has one representation for storage and one for the core.
#[derive(Clone, Copy)]
enum Format {
    Direct,
    Boolean,
    Switch,
    Integer(i32, i32),
    Factor,
    Map(&'static [(&'static str, &'static str)]),
}

struct Value {
    stored: String,
    output: String,
}

struct Rule<'a> {
    group: Group,
    key: &'static str,
    label: &'static str,
    binding: Binding,
    format: Format,
    control: Option<&'a Control>,
}

impl<'a> Rule<'a> {
    fn control(control: &'a Control, key: &'static str, format: Format) -> Self {
        Self {
            key,
            group: control.group,
            label: control.label,
            binding: control.binding,
            format,
            control: Some(control),
        }
    }

    fn parse(&self, raw: &str) -> Option<Value> {
        use Format::*;
        let same = |value: String| Value {
            stored: value.clone(),
            output: value,
        };
        let parsed = match self.format {
            Direct => {
                let control = self.control?;
                let &(id, _) = control
                    .choices
                    .iter()
                    .find(|(id, _)| id.eq_ignore_ascii_case(raw))?;
                same(id.to_owned())
            }
            Boolean | Switch => {
                let on = boolean(raw)?;
                if matches!(self.format, Boolean) {
                    same(on.to_string())
                } else {
                    Value {
                        stored: on.to_string(),
                        output: if on { "enabled" } else { "disabled" }.into(),
                    }
                }
            }
            Integer(min, max) => {
                let number = raw.parse::<i32>().ok()?;
                if !(min..=max).contains(&number) {
                    return None;
                }
                same(number.to_string())
            }
            Factor => {
                // PCSX2 stores a float. Rounding fractional values would
                // select a rendering resolution the author did not choose.
                let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
                if !fraction.bytes().all(|b| b == b'0') {
                    return None;
                }
                same(whole.parse::<u32>().ok()?.to_string())
            }
            Map(pairs) => {
                let &(source, option) = pairs.iter().find(|(s, _)| s.eq_ignore_ascii_case(raw))?;
                Value {
                    stored: source.into(),
                    output: option.into(),
                }
            }
        };
        if let Some(control) = self.control {
            if !control.choices.iter().any(|(id, _)| *id == parsed.output) {
                return None;
            }
        }
        Some(parsed)
    }

    fn change(&self, selection: &Selection, value: Value) -> Change {
        let mut change = Change {
            group: self.group,
            key: self.key.into(),
            label: self.label.into(),
            patch: None,
            value: match value.output.as_str() {
                "true" | "enabled" => "On".into(),
                "false" | "disabled" => "Off".into(),
                other => other.to_string(),
            },
            control: None,
            choice: None,
            overrides: false,
        };
        if let Some(control) = self.control {
            let previous = selection
                .choices
                .get(&control.key)
                .map(String::as_str)
                .unwrap_or(control.default);
            change.overrides = previous != value.output;
            change.control = Some(control.key);
            change.value = control
                .choices
                .iter()
                .find(|(id, _)| *id == value.output)
                .unwrap()
                .1
                .into();
            change.choice = Some(value.output);
        }
        change
    }
}

impl Adapter {
    fn rules(self, profile: &Profile) -> Vec<Rule<'_>> {
        match self {
            Self::Pcsx2 => pcsx2::rules(profile),
            Self::Libretro => profile
                .controls
                .iter()
                .filter_map(|control| match control.binding {
                    Binding::Option(key) => Some(Rule::control(control, key, Format::Direct)),
                    Binding::Ini(_, _) | Binding::Renderer(_, _) => None,
                })
                .collect(),
        }
    }
}

const INVALID: &str =
    "These imported settings don't match the game or computer. Remove them or import them again.";

fn checked<'a>(
    profile: &'a Profile,
    imported: &Imported,
) -> Result<Vec<(Rule<'a>, Value)>, String> {
    if profile.settings_import != Some(imported.adapter) {
        return Err(INVALID.into());
    }
    let mut resolved = Vec::new();
    for rule in imported.adapter.rules(profile) {
        if let Some(raw) = imported.values.get(rule.key) {
            let value = rule
                .parse(raw)
                .filter(|v| v.stored == *raw)
                .ok_or(INVALID)?;
            resolved.push((rule, value));
        }
    }
    if resolved.len() + imported.patches()?.len() != imported.values.len() {
        return Err(INVALID.into());
    }
    Ok(resolved)
}

pub(super) fn resolve(
    profile: &Profile,
    imported: &Imported,
) -> Result<Vec<(Binding, String)>, String> {
    Ok(checked(profile, imported)?
        .into_iter()
        .map(|(rule, value)| (rule.binding, value.output))
        .collect())
}

fn boolean(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" => Some(true),
        "false" | "0" | "off" | "no" => Some(false),
        _ => None,
    }
}

struct Entry<'a> {
    section: &'a str,
    name: &'a str,
    value: &'a str,
}

/// Read sectioned PCSX2 settings and flat libretro options. A broken
/// section header must never assign the next keys to the previous section.
fn entries(text: &str) -> impl Iterator<Item = Option<Entry<'_>>> {
    let mut section = Some("");
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(move |line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with([';', '#']) {
                return None;
            }
            if line.starts_with('[') {
                section = line
                    .strip_suffix(']')
                    .map(|s| s[1..].trim())
                    .filter(|s| !s.is_empty());
                return section.is_none().then_some(None);
            }
            let Some((name, value)) = line.split_once('=') else {
                return Some(None);
            };
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            Some(section.map(|section| Entry {
                section,
                name: name.trim(),
                value,
            }))
        })
}

/// Use a custom game settings folder only while locating the input files.
pub(super) fn game_settings_path(ini: &str) -> Option<String> {
    entries(ini)
        .flatten()
        .filter(|e| {
            e.section.eq_ignore_ascii_case("Folders") && e.name.eq_ignore_ascii_case("GameSettings")
        })
        .last()
        .filter(|e| !e.value.is_empty())
        .map(|e| e.value.to_string())
}

impl Entry<'_> {
    fn matches(&self, key: &str) -> bool {
        let (section, name) = key.rsplit_once('/').unwrap_or(("", key));
        (self.section.is_empty() && key.eq_ignore_ascii_case(self.name))
            || ((self.section.is_empty() || section.eq_ignore_ascii_case(self.section))
                && name.eq_ignore_ascii_case(self.name))
    }
}

/// Apply layers in order after the existing snapshot. For a PCSX2 install,
/// pass the global file first, then the matching game file and any edits.
/// With no layers, return display values for a saved selection.
pub fn preview(
    console: &str,
    target: ExportTarget,
    selection: &Selection,
    layers: &[&str],
) -> Result<Preview, String> {
    preview_for_game(console, target, selection, layers, None, None)
}

fn preview_for_game(
    console: &str,
    target: ExportTarget,
    selection: &Selection,
    layers: &[&str],
    rom: Option<&std::path::Path>,
    scope: Option<Group>,
) -> Result<Preview, String> {
    let mut profile = for_game(console, target.target())?;
    let patches = profile
        .patch_source
        .zip(rom)
        .and_then(|(source, rom)| source.choices(rom));
    if let Some(p) = &patches {
        p.set_defaults(&mut profile);
    }
    let adapter = profile
        .settings_import
        .ok_or("Settings import isn't available for this game.")?;
    let mut imported = selection.imported.clone().unwrap_or_else(|| Imported {
        adapter,
        values: BTreeMap::new(),
    });
    checked(&profile, &imported)?;
    let rules = adapter.rules(&profile);
    let mut skipped = BTreeSet::new();
    for text in layers {
        if text.len() > 2 << 20 || text.lines().count() > 32_768 || text.contains('\0') {
            return Err("Choose a text settings file up to 2 MB.".into());
        }
        for entry in entries(text) {
            let Some(entry) = entry else {
                skipped.insert(Skipped {
                    key: "Unreadable lines",
                    reason: "Use one setting per line, with a name and a value separated by =.",
                });
                continue;
            };
            if adapter == Adapter::Pcsx2 && entry.section.eq_ignore_ascii_case("Patches") {
                if let Some((key, value)) = patches::setting(&entry, &rules, &patches) {
                    let group = rules
                        .iter()
                        .find(|r| r.key == key)
                        .map_or(Group::Compatibility, |r| r.group);
                    if scope.is_none_or(|s| s == group) {
                        imported.values.insert(key, value);
                    }
                } else {
                    skipped.insert(Skipped {
                        key: "Game patches",
                        reason: "Choose a built-in patch for this edition.",
                    });
                }
                continue;
            }
            let Some(rule) = rules.iter().find(|rule| entry.matches(rule.key)) else {
                // Unknown keys can themselves contain personal information.
                skipped.insert(Skipped { key: "Other settings", reason: "Only supported game settings can be imported. Personal and computer settings stay here." });
                continue;
            };
            if scope.is_some_and(|s| s != rule.group) {
                continue;
            }
            if let Some(value) = rule.parse(entry.value) {
                imported.values.insert(rule.key.to_owned(), value.stored);
            } else {
                skipped.insert(Skipped {
                    key: rule.key,
                    reason: "This value isn't supported for this game.",
                });
            }
        }
    }
    let mut applied: Vec<_> = checked(&profile, &imported)?
        .into_iter()
        .map(|(rule, value)| rule.change(selection, value))
        .collect();
    for item in imported.patches()? {
        applied.push(item.change(selection));
    }
    applied.retain(|c| scope.is_none_or(|s| s == c.group));
    Ok(Preview {
        imported,
        applied,
        skipped: skipped.into_iter().collect(),
    })
}
