//! Choices for one game. Register a component here with the options that we
//! can apply on the selected target. The author sees labels and help, and
//! recipes contain stable setting names and the selected identifiers.
use crate::content::{conversion::DiscFormat, textures::TextureAdapter};
use crate::systems::{Core, PixelOption};
use crate::target::Target;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod discovery;
pub mod import;
pub use discovery::{Available, Query};
mod pcee2;
mod pcsx2_files;
pub(crate) use pcee2::ps2_bios;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Setting {
    Resolution,
    Renderer,
    Widescreen,
    GameFixes,
    TextureLoading,
    Precache,
    Blending,
    TextureFiltering,
    Anisotropy,
    Deinterlace,
    NoInterlacing,
    CycleRate,
    CycleSkip,
    Multithreading,
    FastBoot,
    ReduceFlicker,
    Palette,
    Sunlight,
    Mode7Detail,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Selection {
    pub choices: BTreeMap<Setting, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture_pack: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<import::Imported>,
}

impl Selection {
    pub fn is_default(&self) -> bool {
        self.choices.is_empty() && self.texture_pack.is_none() && self.imported.is_none()
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Picture,
    Textures,
    Compatibility,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Binding {
    Option(&'static str),
    Ini(&'static str, &'static str),
}

#[derive(Clone, Debug, Serialize)]
pub struct Control {
    pub key: Setting,
    pub group: Group,
    pub label: &'static str,
    pub help: &'static str,
    pub choices: Vec<(&'static str, &'static str)>,
    pub default: &'static str,
    #[serde(skip)]
    binding: Binding,
}

const SWITCH: &[(&str, &str)] = &[("disabled", "Off"), ("enabled", "On")];
const FACTORS: &[(&str, &str)] = &[
    ("1", "1× (Original)"),
    ("2", "2×"),
    ("3", "3×"),
    ("4", "4×"),
    ("5", "5×"),
    ("6", "6×"),
    ("7", "7×"),
    ("8", "8×"),
    ("9", "9×"),
    ("10", "10×"),
    ("11", "11×"),
    ("12", "12×"),
];
const DETAIL:&str = "Higher settings draw 3D scenes in more detail. If the game slows down, choose a lower setting.";
const WIDE: &str =
    "Show more of the scene on wide screens. Some games may draw objects incorrectly at the edges.";

#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub controls: Vec<Control>,
    pub textures: Option<TextureAdapter>,
    pub settings_import: Option<import::Adapter>,
    pub conversion: Vec<DiscFormat>,
    #[serde(skip)]
    options: Vec<(&'static str, &'static str)>,
    #[serde(skip)]
    pub(crate) video: Option<&'static str>,
}

impl Profile {
    fn control(
        &mut self,
        key: Setting,
        group: Group,
        label: &'static str,
        help: &'static str,
        binding: Binding,
        default: &'static str,
        choices: &[(&'static str, &'static str)],
    ) {
        self.controls.push(Control {
            key,
            group,
            label,
            help,
            binding,
            default,
            choices: choices.to_vec(),
        });
    }

    fn flicker(&mut self, option: &'static str) {
        self.control(
            Setting::ReduceFlicker,
            Group::Picture,
            "Reduce flicker",
            "Keep more moving objects visible in busy scenes. Some games rely on the original limit for special effects.",
            Binding::Option(option),
            "disabled",
            SWITCH,
        );
    }

    fn detail(&mut self, option: &'static str, values: &[(&'static str, &'static str)]) {
        self.control(
            Setting::Resolution,
            Group::Picture,
            "Internal Resolution",
            DETAIL,
            Binding::Option(option),
            values[0].0,
            values,
        );
    }

    /// Reject a project that asks for an unavailable setting or a value outside
    /// its declared list. Only values from the declaration reach an options file.
    pub(crate) fn apply(&self, selection: &Selection) -> Result<Applied, String> {
        if selection.texture_pack.is_some() && self.textures.is_none() {
            return Err("This game doesn't support HD texture packs.".into());
        }
        let mut settings = BTreeMap::new();
        for &(name, value) in &self.options {
            settings.insert(Binding::Option(name), value.to_string());
        }
        for key in selection.choices.keys() {
            if !self.controls.iter().any(|control| control.key == *key) {
                return Err("One of the advanced options isn't available for this game on the selected platform.".into());
            }
        }
        for control in &self.controls {
            let selected = selection.choices.get(&control.key).map(String::as_str);
            if control.group == Group::Textures
                && selection.texture_pack.is_none()
                && selected.is_some()
            {
                return Err(format!(
                    "Add a texture pack before choosing {}.",
                    control.label
                ));
            }
            if selected.is_none() && self.options.is_empty() {
                continue;
            }
            let chosen = selected.unwrap_or(control.default);
            let &(value, _) = control
                .choices
                .iter()
                .find(|(id, _)| *id == chosen)
                .ok_or_else(|| format!("Choose a supported value for {}.", control.label))?;
            settings.insert(control.binding, value.to_string());
        }
        if let Some(adapter) = self.textures.filter(|_| selection.texture_pack.is_some()) {
            for &(name, value) in adapter.options() {
                settings.insert(Binding::Option(name), value.to_string());
            }
        }
        if let Some(imported) = &selection.imported {
            settings.extend(import::resolve(self, imported)?);
        }
        Ok(Applied::from_settings(settings))
    }
}

#[derive(Default)]
pub(crate) struct Applied {
    pub options: Vec<PixelOption>,
    pub ini: String,
}

impl Applied {
    fn from_settings(settings: BTreeMap<Binding, String>) -> Self {
        let mut result = Self::default();
        let mut current = None;
        for (binding, value) in settings {
            match binding {
                Binding::Option(key) => result.options.push(PixelOption {
                    key: key.to_owned(),
                    value,
                }),
                Binding::Ini(section, key) => {
                    if current != Some(section) {
                        result.ini.push_str(&format!("[{section}]\n"));
                        current = Some(section);
                    }
                    result.ini.push_str(&format!("{key} = {value}\n"));
                }
            }
        }
        result
    }
}

/// Return only capabilities of the component and build selected for this game.
pub fn profile(core: &Core, target: Target) -> Profile {
    use Binding::Option as Key;
    use Setting::*;
    let mut p = Profile::default();
    if core.artifact_for(target).is_none() {
        return p;
    }
    if core.supports("chd") && core.supports("cue") {
        p.conversion.push(DiscFormat::CdCue);
    }
    match core.component.as_str() {
        "pcee2" => return pcee2::profile(target),
        "flycast" => {
            if target == Target::MacosArm64 {
                p.textures = Some(TextureAdapter::Flycast);
            }
            p.detail(
                "reicast_internal_resolution",
                &[
                    ("640x480", "1× (Original)"),
                    ("1280x960", "2×"),
                    ("1920x1440", "3×"),
                    ("2560x1920", "4×"),
                    ("3200x2400", "5×"),
                    ("3840x2880", "6×"),
                ],
            );
            p.control(
                Widescreen,
                Group::Picture,
                "Widescreen patches",
                WIDE,
                Key("reicast_widescreen_cheats"),
                "disabled",
                SWITCH,
            );
        }
        "mupen64plus_next" => {
            let mut values = vec![("0", "Automatic")];
            values.extend_from_slice(&FACTORS[..8]);
            p.detail("mupen64plus-EnableNativeResFactor", &values);
            p.control(
                Widescreen,
                Group::Picture,
                "Widescreen",
                WIDE,
                Key("mupen64plus-aspect"),
                "4:3",
                &[("4:3", "Original"), ("16:9 adjusted", "Wide")],
            );
        }
        "dolphin" => {
            p.detail("dolphin_efb_scale", FACTORS);
            p.control(
                Widescreen,
                Group::Picture,
                "Widescreen",
                WIDE,
                Key("dolphin_widescreen_hack"),
                "disabled",
                SWITCH,
            );
        }
        "pcsx_rearmed" if target == Target::MacosArm64 => {
            p.detail(
                "pcsx_rearmed_neon_enhancement_enable",
                &[("disabled", "Original"), ("enabled", "2× when available")],
            );
        }
        "nestopia" => p.flicker("nestopia_nospritelimit"),
        "genesis_plus_gx" => p.flicker("genesis_plus_gx_no_sprite_limit"),
        "beetle_pce_fast" => p.flicker("pce_fast_nospritelimit"),
        "snes9x" => {
            p.flicker("snes9x_reduce_sprite_flicker");
            p.control(
                Mode7Detail,
                Group::Picture,
                "Sharper rotating backgrounds",
                "Add detail to roads and landscapes in games that use Mode 7. Higher settings can slow the game down.",
                Key("snes9x_mode7_hires"),
                "disabled",
                &[("disabled", "Original"), ("2x", "2×"), ("4x", "4×")],
            );
        }
        "gambatte" => p.control(
            Palette,
            Group::Picture,
            "Game Boy colours",
            "Choose how to colour games made for the original Game Boy.",
            Key("gambatte_gb_colorization"),
            "auto",
            &[
                ("auto", "Automatic"),
                ("disabled", "Black and white"),
                ("GBC", "Game Boy Color"),
                ("SGB", "Super Game Boy"),
            ],
        ),
        "mgba" => p.control(
            Sunlight,
            Group::Compatibility,
            "Sunlight",
            "Set the amount of light for games with a sunlight sensor.",
            Key("mgba_solar_sensor_level"),
            "0",
            &[
                ("0", "None"),
                ("1", "1"),
                ("2", "2"),
                ("3", "3"),
                ("4", "4"),
                ("5", "5"),
                ("6", "6"),
                ("7", "7"),
                ("8", "8"),
                ("9", "9"),
                ("10", "Full sunlight"),
            ],
        ),
        _ => {}
    }
    if !p.controls.is_empty() {
        p.settings_import = Some(import::Adapter::Libretro);
    }
    p
}

pub fn for_game(system: &str, target: Target) -> Result<Profile, String> {
    let core = crate::systems::find(system)
        .and_then(|s| s.preferred_core())
        .ok_or("Choose a supported console.")?;
    if core.artifact_for(target).is_none() {
        return Err("This game isn't available for the selected computer.".into());
    }
    Ok(profile(core, target))
}
