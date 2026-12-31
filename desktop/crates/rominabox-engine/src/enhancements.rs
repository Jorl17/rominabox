//! Choices for one game. Register a component here with the options that we
//! can apply on the selected target. The author sees labels and help, and
//! recipes contain stable setting names and the selected identifiers.
use crate::content::{conversion::DiscFormat, textures::TextureAdapter};
use crate::shader_format::VideoDriver;
use crate::systems::{Core, PixelOption};
use crate::target::Target;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod codes;
mod discovery;
pub mod import;
mod quality;
pub(crate) mod player;
pub use discovery::{Available, Query};
mod patches;
mod pnach;
pub use patches::GamePatches;
use patches::PatchSource;
pub use pnach::PatchFile;
mod dolphin;
pub(crate) use dolphin::gamecube_ipl;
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
    Language,
    Region,
    Orientation,
    FrameBlending,
    FramebufferEmulation,
    SecondStick,
    Dithering,
    Trilinear,
    Mipmapping,
    HardwareDownloads,
    InstantVu,
    DatabasePatches,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Selection {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub patch_files: Vec<PatchFile>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_patch_files: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub additional_texture_packs: Vec<PackChoice>,
    pub choices: BTreeMap<Setting, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture_pack: Option<PathBuf>,
    /// Re-encode BC7 replacements as BC3 only when staging the exported copy.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub convert_bc7: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<import::Imported>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_patches: Option<GamePatches>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PackChoice {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub convert_bc7: bool,
}

impl Selection {
    /// Keep the first pack in the original project fields.
    pub fn packs(&self) -> impl Iterator<Item = (&Path, bool)> {
        self.texture_pack
            .as_deref()
            .map(|p| (p, self.convert_bc7))
            .into_iter()
            .chain(
                self.additional_texture_packs
                    .iter()
                    .map(|p| (p.path.as_path(), p.convert_bc7)),
            )
    }

    pub(crate) fn pack_paths(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.texture_pack.iter_mut().chain(
            self.additional_texture_packs
                .iter_mut()
                .map(|p| &mut p.path),
        )
    }

    pub fn is_default(&self) -> bool {
        self.patch_files.is_empty()
            && !self.only_patch_files
            && self.choices.is_empty()
            && self.additional_texture_packs.is_empty()
            && !self.convert_bc7
            && self.texture_pack.is_none()
            && self.imported.is_none()
            && self.game_patches.is_none()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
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
    Renderer(&'static str, &'static str),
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
    #[serde(skip)]
    scales: Option<[&'static str; 5]>,
    #[serde(skip)]
    live_quality: bool,
    pub textures: Option<TextureAdapter>,
    pub settings_import: Option<import::Adapter>,
    pub conversion: Vec<DiscFormat>,
    #[serde(skip)]
    options: Vec<(&'static str, &'static str)>,
    #[serde(skip)]
    patch_source: Option<PatchSource>,
    #[serde(skip)]
    pub(crate) video: Option<VideoDriver>,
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

    /// The first choice selects the game's region automatically.
    fn region(&mut self, option: &'static str, choices: &[(&'static str, &'static str)]) {
        self.control(
            Setting::Region,
            Group::Compatibility,
            "Region",
            "Choose the region the game was made for if it won't start or runs at the wrong speed.",
            Binding::Option(option),
            choices[0].0,
            choices,
        );
    }

    fn flicker(&mut self, option: &'static str) {
        self.control(
            Setting::ReduceFlicker,
            Group::Compatibility,
            "Reduce flicker",
            "Keep more moving objects visible in busy scenes. Some games rely on the original limit for special effects.",
            Binding::Option(option),
            "disabled",
            SWITCH,
        );
    }

    /// Declare the ordered resolutions available to the quality presets.
    fn scales(&mut self, factors: &[(&'static str, &'static str)]) {
        self.scales = Some([0, 1, 2, 3, 5].map(|index| factors[index].0));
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

    pub(crate) fn read_patch(&self, rom: &Path, path: &Path) -> Result<PatchFile, String> {
        let options = self
            .patch_source
            .and_then(|s| s.choices(rom))
            .ok_or("Choose a supported game for this patch.")?;
        PatchFile::read(&options, path)
    }

    pub(crate) fn apply_to_game(
        &self,
        selection: &Selection,
        rom: &Path,
    ) -> Result<Applied, String> {
        let mut applied = self.apply(selection)?;
        if let Some(source) = self.patch_source {
            source.configure(rom, selection, &mut applied)?;
        } else if selection.game_patches.is_some()
            || !selection.patch_files.is_empty()
            || selection.only_patch_files
        {
            return Err("This game doesn’t support game patches.".into());
        }
        Ok(applied)
    }

    /// Reject a project that asks for an unavailable setting or a value outside
    /// its declared list. Only values from the declaration reach an options file.
    pub(crate) fn apply(&self, selection: &Selection) -> Result<Applied, String> {
        if (selection.convert_bc7 || !selection.additional_texture_packs.is_empty())
            && selection.texture_pack.is_none()
        {
            return Err("Add a texture pack before choosing conversion.".into());
        }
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
            // Some cores ship with a fixed region. Always send the declared
            // automatic choice when the author leaves Region untouched.
            if selected.is_none() && self.options.is_empty() && control.key != Setting::Region {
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
        if let Some(value) = self
            .controls
            .iter()
            .find(|c| c.key == Setting::Renderer)
            .and_then(|c| settings.get(&c.binding))
        {
            if value == "software"
                && (selection.texture_pack.is_some()
                    || self
                        .controls
                        .iter()
                        .filter(|c| c.key == Setting::Resolution)
                        .any(|c| settings.get(&c.binding).is_some_and(|v| v != c.default)))
            {
                return Err(
                    "Choose Automatic rendering to use HD textures or a higher resolution.".into(),
                );
            }
        }
        Ok(Applied::from_settings(settings))
    }
}

#[derive(Default)]
pub(crate) struct Applied {
    pub options: Vec<PixelOption>,
    pub ini: String,
    pub game_settings: Option<(String, String)>,
    pub codes: Option<String>,
    pub patch_files: Vec<(String, String)>,
}

impl Applied {
    fn from_settings(settings: BTreeMap<Binding, String>) -> Self {
        let mut result = Self::default();
        let mut current = None;
        for (binding, value) in settings {
            match binding {
                Binding::Renderer(key, hardware) => result.options.push(PixelOption {
                    key: key.into(),
                    value: if value == "auto" {
                        hardware.to_owned()
                    } else {
                        value
                    },
                }),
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
    p.patch_source = codes::source(&core.component);
    match core.component.as_str() {
        "pcee2" => return pcee2::profile(target),
        "flycast" => {
            p.region("reicast_region", &[
                ("Default", "Automatic"), ("USA", "USA"), ("Europe", "Europe"), ("Japan", "Japan"),
            ]);
            p.textures = Some(TextureAdapter::Flycast);
            p.control(Precache, Group::Textures, "Load the whole pack at startup",
                "Can reduce pauses during play. Large packs need more memory and take longer to start.",
                Key("reicast_preload_custom_textures"), "disabled", SWITCH);
            p.control(Anisotropy, Group::Picture, "Anisotropic filtering",
                "Keep roads and other surfaces clearer when viewed at an angle.",
                Key("reicast_anisotropic_filtering"), "4",
                &[("off","Off"),("2","2×"),("4","4×"),("8","8×"),("16","16×")]);
            p.control(Language,Group::Compatibility,"Console language",
                "Some games follow the language set on the console.",Key("reicast_language"),"English",
                &[("English","English"),("French","French"),("German","German"),("Italian","Italian"),("Japanese","Japanese"),("Spanish","Spanish")]);
            let resolutions = &[
                    ("640x480", "1× (Original)"),
                    ("1280x960", "2×"),
                    ("1920x1440", "3×"),
                    ("2560x1920", "4×"),
                    ("3200x2400", "5×"),
                    ("3840x2880", "6×"),
                ];
            p.detail("reicast_internal_resolution", resolutions);
            p.scales(resolutions);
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
            p.textures = Some(TextureAdapter::GlideN64);
            let mut values = vec![("0", "Automatic")];
            values.extend_from_slice(&FACTORS[..8]);
            p.detail("mupen64plus-EnableNativeResFactor", &values);
            p.scales(FACTORS);
            p.control(
                Widescreen,
                Group::Picture,
                "Widescreen",
                WIDE,
                Key("mupen64plus-aspect"),
                "4:3",
                &[("4:3", "Original"), ("16:9 adjusted", "Wide")],
            );
            p.control(
                FramebufferEmulation,
                Group::Compatibility,
                "Framebuffer effects",
                "If the screen stays black, try turning this off. Some effects and on-screen displays may disappear.",
                Key("mupen64plus-EnableFBEmulation"),
                "True",
                &[("True", "On"), ("False", "Off")],
            );
        }
        "dolphin" => {
            p.textures = Some(TextureAdapter::Dolphin);
            p.options.push(("dolphin_osd_enabled", "disabled"));
            // On macOS we get a core context for Dolphin's OpenGL 3 request.
            // The legacy GLSL shaders in the gl driver cannot compile there.
            p.video = match target {
                Target::MacosArm64 | Target::MacosX86_64 => Some(VideoDriver::Glcore),
                Target::WindowsX86_64 => None,
            };
            p.control(Precache, Group::Textures, "Load the whole pack at startup",
                "Can reduce pauses during play. Large packs need more memory and take longer to start.",
                Key("dolphin_cache_custom_textures"), "disabled", SWITCH);
            p.detail("dolphin_efb_scale", FACTORS);
            p.scales(FACTORS);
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
        "pcsx_rearmed" => {
            p.region("pcsx_rearmed_region", &[
                ("auto", "Automatic"), ("NTSC", "North America / Japan (NTSC)"), ("PAL", "Europe / Australia (PAL)"),
            ]);
            p.control(
                Dithering,
                Group::Picture,
                "Dithering",
                "Use the console’s dot pattern to soften colour transitions. Turn it off for a cleaner picture with fewer colours.",
                Key("pcsx_rearmed_dithering"),
                "enabled",
                SWITCH,
            );
            if target == Target::MacosArm64 {
                p.detail(
                "pcsx_rearmed_neon_enhancement_enable",
                &[("disabled", "Original"), ("enabled", "2× when available")],
            );
            }
        }
        "nestopia" => {
            p.region("nestopia_force_system", &[
                ("auto", "Automatic"), ("ntsc", "North America (NTSC)"), ("pal", "Europe / Australia (PAL)"),
                ("famicom", "Japan (Famicom)"), ("dendy", "Dendy"),
            ]);
            p.flicker("nestopia_nospritelimit");
        }
        "genesis_plus_gx" => {
            p.region("genesis_plus_gx_region_detect", &[
                ("auto", "Automatic"), ("ntsc-u", "North America"), ("pal", "Europe / Australia"), ("ntsc-j", "Japan"),
            ]);
            p.flicker("genesis_plus_gx_no_sprite_limit");
        }
        "stella" => p.region("stella_console", &[
            ("auto", "Automatic"), ("ntsc", "North America (NTSC)"), ("pal", "Europe / Australia (PAL)"),
            ("secam", "France (SECAM)"), ("ntsc50", "NTSC 50 Hz"), ("pal60", "PAL 60 Hz"), ("secam60", "SECAM 60 Hz"),
        ]),
        "beetle_pce_fast" => p.flicker("pce_fast_nospritelimit"),
        "snes9x" => {
            p.region("snes9x_region", &[
                ("auto", "Automatic"), ("ntsc", "North America / Japan (NTSC)"), ("pal", "Europe / Australia (PAL)"),
            ]);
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
        "beetle_cygne" | "beetle_neopop" => {
            let key = if core.component == "beetle_cygne" { "wswan_language" } else { "ngp_language" };
            p.control(Language,Group::Compatibility,"Console language",
                "Some games follow the language set on the console.",Key(key),"english",
                &[("english","English"),("japanese","Japanese")]);
        }
        "prosystem" => p.control(SecondStick,Group::Compatibility,"Use both sticks",
            "Use the right stick for the second joystick in games that use two joysticks per player.",
            Key("prosystem_gamepad_dual_stick_hack"),"disabled",SWITCH),
        "handy" => p.control(Orientation,Group::Picture,"Screen orientation",
            "If a game appears sideways, turn the screen to match how the handheld was held.",
            Key("handy_rot"),"Auto",&[("Auto","Automatic"),("None","Original"),("90","90°"),("180","180°"),("270","270°")]),
        "a5200" => p.control(FrameBlending,Group::Picture,"Blend alternating frames",
            "Combine consecutive frames to make rapidly flashing objects look steadier.",
            Key("a5200_mix_frames"),"disabled",&[("disabled","Off"),("mix","On")]),
        "mgba" => {
            p.control(FrameBlending,Group::Picture,"Reduce flashing",
                "Blend frames only when the game alternates images to create transparency.",
                Key("mgba_interframe_blending"),"OFF",&[("OFF","Off"),("mix_smart","On")]);
            p.control(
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
        );
        }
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
