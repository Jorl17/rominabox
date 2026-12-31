//! Translate PCSX2 settings at the point where PCEE2 reads them. For the
//! settings in Libretro.cpp that we set again from a core option, writing
//! the standalone INI key would have no effect.
use super::{Binding, Format, Profile, Rule, Setting};
use Format::{Boolean, Factor, Integer, Map, Switch};

// Numeric choices in pcsx2/Config.h are in a different order from some
// of the menus. Map the numbers explicitly rather than using menu indices.
const BLEND: Format = Map(&[
    ("0", "minimum"),
    ("1", "basic"),
    ("2", "medium"),
    ("3", "high"),
    ("4", "full"),
    ("5", "maximum"),
]);
const FILTER: Format = Map(&[
    ("0", "nearest"),
    ("1", "bilinear_forced"),
    ("2", "bilinear_ps2"),
    ("3", "bilinear_forced_sprite"),
]);

pub(super) fn control(setting: Setting) -> Option<(&'static str, Format)> {
    use Setting::*;
    Some(match setting {
        Renderer => (
            "EmuCore/GS/Renderer",
            Map(&[("-1", "auto"), ("13", "software")]),
        ),
        Mipmapping => ("EmuCore/GS/hw_mipmap", Switch),
        InstantVu => ("EmuCore/Speedhacks/vu1Instant", Switch),
        Trilinear => (
            "EmuCore/GS/TriFilter",
            Map(&[("-1", "auto"), ("0", "off"), ("1", "ps2"), ("2", "forced")]),
        ),
        HardwareDownloads => (
            "EmuCore/GS/HWDownloadMode",
            Map(&[
                ("0", "accurate"),
                ("3", "unsynchronized"),
                ("4", "disabled"),
            ]),
        ),
        DatabasePatches => ("EmuCore/EnablePatches", Boolean),
        Resolution => ("EmuCore/GS/upscale_multiplier", Factor),
        Blending => ("EmuCore/GS/accurate_blending_unit", BLEND),
        TextureFiltering => ("EmuCore/GS/filter", FILTER),
        Anisotropy => ("EmuCore/GS/MaxAnisotropy", Format::Direct),
        Deinterlace => ("EmuCore/GS/deinterlace_mode", Format::Direct),
        TextureLoading => ("EmuCore/GS/LoadTextureReplacementsAsync", Boolean),
        Precache => ("EmuCore/GS/PrecacheTextureReplacements", Boolean),
        GameFixes => ("EmuCore/EnableGameFixes", Boolean),
        FastBoot => ("EmuCore/EnableFastBoot", Switch),
        Widescreen => ("EmuCore/EnableWideScreenPatches", Switch),
        NoInterlacing => ("EmuCore/EnableNoInterlacingPatches", Switch),
        CycleRate => ("EmuCore/Speedhacks/EECycleRate", Format::Direct),
        CycleSkip => ("EmuCore/Speedhacks/EECycleSkip", Format::Direct),
        Multithreading => ("EmuCore/Speedhacks/vuThread", Switch),
        _ => return None,
    })
}

const OPTIONS: &[(&str, &str, &str, Format)] = &[
    (
        "EmuCore/GS/fxaa",
        "Smooth jagged edges",
        "pcsx2_fxaa",
        Switch,
    ),
    (
        "EmuCore/GS/dithering_ps2",
        "Dithering",
        "pcsx2_dithering",
        Integer(0, 3),
    ),
    (
        "EmuCore/GS/SkipDuplicateFrames",
        "Skip duplicate frames",
        "pcsx2_skip_duplicate_frames",
        Switch,
    ),
    (
        "EmuCore/GS/AspectRatio",
        "Aspect ratio",
        "pcsx2_aspect_ratio",
        Map(&[("Auto 4:3/3:2", "auto"), ("4:3", "4:3"), ("16:9", "16:9")]),
    ),
    (
        "EmuCore/GS/CASMode",
        "Adaptive sharpening",
        "pcsx2_cas_mode",
        Map(&[("0", "disabled"), ("1", "sharpen")]),
    ),
    (
        "EmuCore/GS/CASSharpness",
        "Sharpness",
        "pcsx2_cas_sharpness",
        Map(&[
            ("10", "10"),
            ("20", "20"),
            ("30", "30"),
            ("40", "40"),
            ("50", "50"),
            ("60", "60"),
            ("70", "70"),
            ("80", "80"),
            ("90", "90"),
            ("100", "100"),
        ]),
    ),
    (
        "EmuCore/CPU/Recompiler/EnableEE",
        "EE recompiler",
        "pcsx2_rec_ee",
        Switch,
    ),
    (
        "EmuCore/CPU/Recompiler/EnableIOP",
        "IOP recompiler",
        "pcsx2_rec_iop",
        Switch,
    ),
    (
        "EmuCore/CPU/Recompiler/EnableVU0",
        "VU0 recompiler",
        "pcsx2_rec_vu0",
        Switch,
    ),
    (
        "EmuCore/CPU/Recompiler/EnableVU1",
        "VU1 recompiler",
        "pcsx2_rec_vu1",
        Switch,
    ),
];

// PCEE2 accepts selected sections of PCSX2.ini. Limit each one to
// portable emulation settings. The author chooses assets separately.
const INI: &[(&str, &str, Format)] = &[
    ("EmuCore/Speedhacks/fastCDVD", "Fast disc access", Boolean),
    ("EmuCore/Speedhacks/IntcStat", "Interrupt polling", Boolean),
    (
        "EmuCore/Speedhacks/WaitLoop",
        "Wait loop detection",
        Boolean,
    ),
    (
        "EmuCore/Speedhacks/vuFlagHack",
        "VU flag optimisation",
        Boolean,
    ),
    ("EmuCore/CPU/FPU.Roundmode", "FPU rounding", Integer(0, 3)),
    (
        "EmuCore/CPU/FPUDiv.Roundmode",
        "Division rounding",
        Integer(0, 3),
    ),
    ("EmuCore/CPU/VU0.Roundmode", "VU0 rounding", Integer(0, 3)),
    ("EmuCore/CPU/VU1.Roundmode", "VU1 rounding", Integer(0, 3)),
    (
        "EmuCore/CPU/Recompiler/vu0Overflow",
        "VU0 overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu0ExtraOverflow",
        "Extra VU0 overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu0SignOverflow",
        "VU0 sign overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu0Underflow",
        "VU0 underflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu1Overflow",
        "VU1 overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu1ExtraOverflow",
        "Extra VU1 overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu1SignOverflow",
        "VU1 sign overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/vu1Underflow",
        "VU1 underflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/fpuOverflow",
        "FPU overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/fpuExtraOverflow",
        "Extra FPU overflow",
        Boolean,
    ),
    (
        "EmuCore/CPU/Recompiler/fpuFullMode",
        "Full FPU clamping",
        Boolean,
    ),
    ("EmuCore/GS/pcrtc_antiblur", "Reduce blur", Boolean),
    (
        "EmuCore/GS/disable_interlace_offset",
        "Disable interlace offset",
        Boolean,
    ),
    ("EmuCore/GS/pcrtc_offsets", "Screen offsets", Boolean),
    ("EmuCore/GS/pcrtc_overscan", "Overscan", Boolean),
    (
        "EmuCore/GS/paltex",
        "Convert palettes on the graphics card",
        Boolean,
    ),
    (
        "EmuCore/GS/preload_frame_with_gs_data",
        "Preload frame data",
        Boolean,
    ),
    (
        "EmuCore/GS/texture_preloading",
        "Texture preloading",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/HWAccurateAlphaTest",
        "Accurate alpha testing",
        Boolean,
    ),
    ("EmuCore/GS/HWAA1", "Hardware anti-aliasing", Boolean),
    ("EmuCore/GS/ShadeBoost", "Colour adjustment", Boolean),
    (
        "EmuCore/GS/ShadeBoost_Brightness",
        "Brightness",
        Integer(0, 100),
    ),
    (
        "EmuCore/GS/ShadeBoost_Contrast",
        "Contrast",
        Integer(0, 100),
    ),
    (
        "EmuCore/GS/ShadeBoost_Saturation",
        "Saturation",
        Integer(0, 100),
    ),
    ("EmuCore/GS/ShadeBoost_Gamma", "Gamma", Integer(0, 100)),
    ("EmuCore/GS/UserHacks", "Manual rendering fixes", Boolean),
    (
        "EmuCore/GS/UserHacks_align_sprite_X",
        "Align sprites",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_AutoFlushLevel",
        "Automatic flushing",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/UserHacks_CPU_FB_Conversion",
        "Convert frames on the CPU",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_DisableDepthSupport",
        "Disable depth emulation",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_DisablePartialInvalidation",
        "Disable partial invalidation",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_Disable_Safe_Features",
        "Disable safe features",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_DisableRenderFixes",
        "Disable rendering fixes",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_merge_pp_sprite",
        "Merge sprites",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_ForceEvenSpritePosition",
        "Even sprite positions",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_BilinearHack",
        "Bilinear filtering fix",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/UserHacks_HalfPixelOffset",
        "Half-pixel offset",
        Integer(0, 5),
    ),
    (
        "EmuCore/GS/UserHacks_round_sprite_offset",
        "Round sprite offsets",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/UserHacks_native_scaling",
        "Native scaling",
        Integer(0, 4),
    ),
    (
        "EmuCore/GS/UserHacks_SkipDraw_Start",
        "First draw to skip",
        Integer(0, 10000),
    ),
    (
        "EmuCore/GS/UserHacks_SkipDraw_End",
        "Last draw to skip",
        Integer(0, 10000),
    ),
    (
        "EmuCore/GS/UserHacks_TextureInsideRt",
        "Textures inside targets",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/UserHacks_Limit24BitDepth",
        "Limit 24-bit depth",
        Integer(0, 2),
    ),
    (
        "EmuCore/GS/UserHacks_EstimateTextureRegion",
        "Estimate texture region",
        Boolean,
    ),
    (
        "EmuCore/GS/UserHacks_GPUTargetCLUTMode",
        "GPU palette targets",
        Integer(0, 2),
    ),
    (
        "EmuCore/Gamefixes/VuAddSubHack",
        "VU addition and subtraction fix",
        Boolean,
    ),
    (
        "EmuCore/Gamefixes/FpuMulHack",
        "FPU multiplication fix",
        Boolean,
    ),
    ("EmuCore/Gamefixes/XgKickHack", "XGKick fix", Boolean),
    ("EmuCore/Gamefixes/EETimingHack", "EE timing fix", Boolean),
    ("EmuCore/Gamefixes/InstantDMAHack", "Instant DMA", Boolean),
    (
        "EmuCore/Gamefixes/SoftwareRendererFMVHack",
        "Software rendering for cutscenes",
        Boolean,
    ),
    (
        "EmuCore/Gamefixes/SkipMPEGHack",
        "Skip MPEG videos",
        Boolean,
    ),
    ("EmuCore/Gamefixes/OPHFlagHack", "OPH flag fix", Boolean),
    ("EmuCore/Gamefixes/DMABusyHack", "DMA busy fix", Boolean),
    ("EmuCore/Gamefixes/VIFFIFOHack", "VIF queue fix", Boolean),
    ("EmuCore/Gamefixes/VIF1StallHack", "VIF1 stall fix", Boolean),
    ("EmuCore/Gamefixes/GIFFIFOHack", "GIF queue fix", Boolean),
    ("EmuCore/Gamefixes/GoemonTlbHack", "Goemon TLB fix", Boolean),
    ("EmuCore/Gamefixes/IbitHack", "I bit fix", Boolean),
    (
        "EmuCore/Gamefixes/VUSyncHack",
        "VU synchronisation",
        Boolean,
    ),
    (
        "EmuCore/Gamefixes/VUOverflowHack",
        "VU overflow fix",
        Boolean,
    ),
    (
        "EmuCore/Gamefixes/BlitInternalFPSHack",
        "Internal frame counter fix",
        Boolean,
    ),
    (
        "EmuCore/Gamefixes/FullVU0SyncHack",
        "Full VU0 synchronisation",
        Boolean,
    ),
];

// Controls declare their own group. Extra GS settings affect the picture,
// while the CPU and game-fix sections belong with compatibility.
fn group(key: &str) -> super::Group {
    if key.starts_with("EmuCore/GS/") {
        super::Group::Picture
    } else {
        super::Group::Compatibility
    }
}

pub(super) fn rules(profile: &Profile) -> Vec<Rule<'_>> {
    let mut rules: Vec<_> = profile
        .controls
        .iter()
        .filter_map(|c| {
            let (key, format) = control(c.key)?;
            Some(Rule::control(c, key, format))
        })
        .collect();
    for &(key, label, name, format) in OPTIONS {
        rules.push(Rule {
            group: group(key),
            key,
            label,
            binding: Binding::Option(name),
            format,
            control: None,
        });
    }
    for &(key, label, format) in INI {
        let (section, name) = key.rsplit_once('/').unwrap();
        rules.push(Rule {
            group: group(key),
            key,
            label,
            binding: Binding::Ini(section, name),
            format,
            control: None,
        });
    }
    rules
}
