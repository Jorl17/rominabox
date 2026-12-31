//! Translate only declared settings between the editor and a game's own core options.
use super::{quality::Preset, Binding, Control, Group, Profile, Selection, Setting};
use std::collections::BTreeMap;

pub(crate) const PLAYER_INI: &str =
    crate::launch_contract::declared(&["RIB_INI_FILE"], "PlayerIni", 1);
pub(crate) type Choices = BTreeMap<Setting, String>;

impl Control {
    fn option_key(&self) -> Option<&'static str> {
        match self.binding {
            Binding::Option(key) | Binding::Renderer(key, _) => Some(key),
            Binding::Ini(_, _) => None,
        }
    }

    fn file_key(&self) -> Option<String> {
        match self.binding {
            Binding::Ini(section, key) => Some(format!("{section}/{key}")),
            _ => None,
        }
    }

    fn read(&self, raw: &str) -> Option<&'static str> {
        let value = match self.binding {
            Binding::Renderer(_, hardware) if hardware == raw => "auto",
            _ => raw,
        };
        self.choices
            .iter()
            .find(|(id, _)| *id == value)
            .map(|(id, _)| *id)
    }
}

/// Keep presets and the list of controls together, using the same profile
/// as an export for this core and target.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorOptions {
    pub controls: Vec<Control>,
    quality: Vec<Preset>,
    settings_import: Option<super::import::Adapter>,
    edition: Option<String>,
}

impl Profile {
    /// Package only the keys controlled by Original, including for games
    /// that skip the menu entirely.
    pub(crate) fn startup_quality(&self, library: &str) -> Option<String> {
        let first = self.quality().into_iter().next()?;
        let mut recipe = format!("library = \"{library}\"\n");
        for (setting, value) in first.choices {
            let key = self
                .controls
                .iter()
                .find(|c| c.key == setting)?
                .option_key()?;
            recipe.push_str(&format!("{key} = \"{value}\"\n"));
        }
        Some(recipe)
    }

    pub(crate) fn editable(mut self) -> Self {
        self.controls.retain(|c| c.group != Group::Textures);
        self
    }

    /// Older packages have no editable INI. Only expose controls whose
    /// bindings the package actually shipped.
    pub(crate) fn with_files(mut self, files: &str) -> Self {
        self.controls.retain(|c| {
            c.file_key()
                .is_none_or(|key| files.lines().filter_map(line).any(|(name, _)| name == key))
        });
        self
    }

    pub(crate) fn file_options(&self, ini: &str, disc: &std::path::Path) -> String {
        let mut section = "";
        let mut result = String::new();
        if self.settings_import == Some(super::import::Adapter::Pcsx2) {
            if let Some((serial, crc)) = super::pcsx2_files::identify(disc) {
                result.push_str(&format!("edition = \"{serial}_{crc:08X}\"\n"));
            }
        }
        for row in ini.lines() {
            if let Some(name) = row.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name;
            } else if let Some((key, value)) = line(row) {
                let name = format!("{section}/{key}");
                if self
                    .controls
                    .iter()
                    .any(|c| c.file_key().as_ref() == Some(&name))
                {
                    result.push_str(&format!("{name} = \"{value}\"\n"));
                }
            }
        }
        result
    }

    pub(crate) fn editor_options(self, files: &str) -> EditorOptions {
        EditorOptions {
            settings_import: self.settings_import,
            edition: files
                .lines()
                .filter_map(line)
                .find(|(k, _)| *k == "edition")
                .map(|(_, v)| v.into()),
            quality: self.quality(),
            controls: self.controls,
        }
    }

    pub(crate) fn read_choices(&self, source: &str) -> Choices {
        let mut choices = Choices::new();
        for (key, value) in source.lines().filter_map(line) {
            if let Some(c) = self
                .controls
                .iter()
                .find(|c| c.option_key() == Some(key) || c.file_key().as_deref() == Some(key))
            {
                if let Some(choice) = c.read(value) {
                    choices.insert(c.key, choice.to_string());
                }
            }
        }
        choices
    }

    /// Keep unknown keys, comments and settings written by the core. A
    /// missing choice means the declared default, including after Reset.
    #[cfg(test)]
    pub(crate) fn edit_options(&self, source: &str, choices: Choices) -> Result<String, String> {
        let edits = self.option_edits(source, choices)?;
        Ok(Self::merge_options(source, &edits))
    }

    pub(crate) fn merge_options(source: &str, edits: &[super::PixelOption]) -> String {
        let changed: Vec<_> = edits.iter().map(|opt| opt.key.as_str()).collect();
        if changed.is_empty() {
            return source.to_owned();
        }
        let mut result = String::new();
        for existing in source.split_inclusive('\n') {
            if !line(existing).is_some_and(|(key, _)| changed.contains(&key)) {
                result.push_str(existing);
            }
        }
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        for option in edits {
            result.push_str(&format!("{} = \"{}\"\n", option.key, option.value));
        }
        result
    }

    pub(crate) fn option_edits(
        &self,
        source: &str,
        choices: Choices,
    ) -> Result<Vec<super::PixelOption>, String> {
        let before = self.read_choices(source);
        let mut selection = Selection {
            choices,
            ..Default::default()
        };
        let mut changed = Vec::new();
        for control in &self.controls {
            let new = selection
                .choices
                .entry(control.key)
                .or_insert_with(|| control.default.into());
            let old = before
                .get(&control.key)
                .map(String::as_str)
                .unwrap_or(control.default);
            if new != old {
                changed.push(control);
            }
        }
        let applied = self.apply(&selection)?;
        let mut result = Vec::new();
        for control in changed {
            if let Some(key) = control.file_key() {
                result.push(super::PixelOption {
                    key,
                    value: selection.choices[&control.key].clone(),
                });
            } else if let Some(option) = applied
                .options
                .iter()
                .find(|o| Some(o.key.as_str()) == control.option_key())
            {
                result.push(option.clone());
            }
        }
        Ok(result)
    }
}

fn line(text: &str) -> Option<(&str, &str)> {
    let (key, value) = text.split_once('=')?;
    let value = value.trim();
    Some((
        key.trim(),
        value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value),
    ))
}

/// Resolve the same recipes the builder displays into the core's own
/// option names. The player reads the table without knowing the console.
pub(crate) struct PlayerMenu {
    pub list: Option<crate::lists::List>,
    pub config: String,
}

pub(crate) fn quality_menu(
    manifest: &mut crate::menu::Manifest,
    console: &str,
    target: super::Target,
    selection: &Selection,
) -> Result<Option<PlayerMenu>, String> {
    use crate::lists::{List, ListContent, ListItem};
    let Some(screen) = manifest.screen(crate::menu::ScreenRole::Quality).cloned() else {
        return Ok(None);
    };
    let Ok(profile) = super::for_game(console, target) else {
        return Ok(None);
    };
    let allowed = profile
        .controls
        .iter()
        .filter(|c| c.group != Group::Textures)
        .filter_map(Control::option_key)
        .collect::<Vec<_>>();
    if allowed.is_empty() {
        return Ok(None);
    }
    let files = profile
        .controls
        .iter()
        .filter_map(Control::file_key)
        .collect::<Vec<_>>();
    let editor = format!(
        "editable = \"{}\"\nfile-keys = \"{}\"\nfile-path = \"{}\"\n",
        allowed.join("|"),
        files.join("|"),
        PLAYER_INI
    );
    let levels = profile.quality();
    let Some(first) = levels.first() else {
        let config = format!("count = \"0\"\n{editor}");
        return Ok(Some(PlayerMenu { list: None, config }));
    };
    let applied = profile.apply(selection)?;
    let fields = first
        .choices
        .keys()
        .map(|key| profile.controls.iter().find(|c| c.key == *key).unwrap())
        .collect::<Vec<_>>();
    let mut keys = Vec::new();
    let mut shipped = Vec::new();
    for field in &fields {
        let key = field.option_key().ok_or("Unsupported quality setting.")?;
        keys.push(key);
        shipped.push(
            applied
                .options
                .iter()
                .find(|opt| opt.key == key)
                .map(|opt| opt.value.as_str())
                .unwrap_or(field.default),
        );
    }
    let mut config = format!(
        "live = \"{}\"\nkeys = \"{}\"\nshipped = \"{}\"\n",
        profile.live_quality,
        keys.join("|"),
        shipped.join("|")
    );
    config.push_str(&editor);
    let mut items = Vec::new();
    for (index, level) in levels.iter().enumerate() {
        let id = format!("quality-{index}");
        let values = fields
            .iter()
            .map(|c| level.choices[&c.key])
            .collect::<Vec<_>>();
        let detail = fields
            .iter()
            .find(|c| c.key == Setting::Resolution)
            .and_then(|c| {
                c.choices
                    .iter()
                    .find(|(id, _)| *id == level.choices[&c.key])
            })
            .map(|(_, label)| label.trim_end_matches(" (Original)"))
            .unwrap_or_default();
        let name = level.name.to_uppercase();
        config.push_str(&format!(
            "{id} = \"{}\"\n{id}-name = \"{name}\"\n",
            values.join("|")
        ));
        items.push(ListItem {
            id,
            icon: String::new(),
            title: name,
            detail: detail.into(),
            state: String::new(),
            selected: values == shipped,
            accent: false,
            line: false,
        });
    }
    config.push_str(&format!("count = \"{}\"\n", items.len()));
    items.push(ListItem {
        id: "quality-custom".into(),
        icon: String::new(),
        title: "CUSTOM".into(),
        detail: String::new(),
        state: String::new(),
        selected: !items.iter().any(|i| i.selected),
        accent: false,
        line: true,
    });
    if let Some(video) = manifest
        .screens
        .iter_mut()
        .find(|s| Some(&s.id) == screen.opener.as_ref())
    {
        video.heading = "VIDEO & QUALITY".into();
        video.option_label = Some(video.heading.clone());
    }
    Ok(Some(PlayerMenu {
        list: Some(List {
            screen,
            content: ListContent::Static(items),
            prompt: String::new(),
        }),
        config,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{systems, target::Target};

    #[test]
    fn each_editable_choice_survives_a_save_and_a_reset_on_each_supported_target() {
        let mut tested = 0;
        for system in systems::registry() {
            for target in Target::ALL {
                let Ok(profile) = super::super::for_game(&system.id, target) else {
                    continue;
                };
                let profile = profile.editable();
                for control in &profile.controls {
                    let key = control
                        .file_key()
                        .unwrap_or_else(|| control.option_key().unwrap().into());
                    for &(choice, _) in &control.choices {
                        if choice == control.default {
                            continue;
                        }
                        let source = "# keep\nother = \"unchanged\"\n";
                        let selected = Choices::from([(control.key, choice.to_owned())]);
                        let result = profile.edit_options(source, selected.clone()).unwrap();
                        let name = format!("{} {target:?} {key} {choice}", system.id);
                        assert_eq!(profile.read_choices(&result), selected, "{name}");
                        let reset = profile.edit_options(&result, Choices::new()).unwrap();
                        assert!(reset.starts_with(source), "{name}");
                        assert_eq!(
                            profile.read_choices(&reset)[&control.key],
                            control.default,
                            "{name}"
                        );
                        tested += 1;
                    }
                }
            }
        }
        assert!(tested > 0);
        println!("Checked {tested} non-default choices across the system and target registry");
    }
}
