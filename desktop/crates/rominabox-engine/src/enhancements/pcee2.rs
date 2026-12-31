use super::*;

/// Check the ROM directory and the version record, since PS2 BIOS dumps
/// have no single canonical filename. See PCSX2's BiosTools.cpp.
pub(crate) fn ps2_bios(path: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    if !matches!(file.metadata().map(|m| m.len()), Ok(4194304 | 8388608)) {
        return false;
    }
    let mut image = Vec::new();
    if file.take((8 << 20) + 1).read_to_end(&mut image).is_err()
        || !matches!(image.len(), 4194304 | 8388608)
    {
        return false;
    }
    let mut entries = image
        .chunks_exact(16)
        .skip_while(|e| !e.starts_with(b"RESET\0"));
    let mut offset = 0usize;
    for entry in &mut entries {
        if entry[0] == 0 || !entry[..10].contains(&0) {
            break;
        }
        let size = u32::from_le_bytes(entry[12..].try_into().unwrap()) as usize;
        if offset + size > image.len() {
            return false;
        }
        if entry.starts_with(b"ROMVER\0") && size >= 14 {
            let version = &image[offset..offset + 14];
            return version[..4]
                .iter()
                .chain(&version[6..])
                .all(u8::is_ascii_digit);
        }
        offset += size.next_multiple_of(16);
    }
    false
}

pub(super) fn profile(target: Target) -> Profile {
    use Binding::{Ini, Option as Key};
    use Group::*;
    use Setting::*;
    let renderer = match target {
        Target::MacosArm64 => "metal-gl",
        Target::WindowsX86_64 => "opengl",
        Target::MacosX86_64 => return Profile::default(),
    };
    let mut p = Profile {
        live_quality: true,
        textures: Some(TextureAdapter::Pcee2),
        patch_source: Some(PatchSource::Pcsx2),
        settings_import: Some(import::Adapter::Pcsx2),
        conversion: vec![DiscFormat::DvdIso, DiscFormat::CdCue],
        video: Some(VideoDriver::Glcore),
        options: vec![
            ("pcsx2_frame_limiter", "internal"),
            ("pcsx2_frame_handover", "previous"),
            ("pcsx2_rumble", "enabled"),
            ("pcsx2_osd_messages", "disabled"),
        ],
        ..Default::default()
    };
    p.detail("pcsx2_upscale_multiplier", &FACTORS[..6]);
    p.scales(FACTORS);
    p.control(Renderer, Picture, "Rendering",
        "Automatic uses the graphics processor. Software can fix drawing problems, but needs the original resolution and no HD textures.",
        Binding::Renderer("pcsx2_renderer", renderer), "auto", &[("auto","Automatic"),("software","Software")]);
    p.control(Trilinear, Picture, "Trilinear filtering",
        "Smooth transitions between levels of texture detail. Leave this on Automatic unless textures look wrong.",
        Key("pcsx2_trilinear_filtering"),"auto",&[("auto","Automatic"),("off","Off"),("ps2","Original"),("forced","Always")]);
    p.control(
        Mipmapping,
        Picture,
        "Distant texture detail",
        "Use smaller textures in the distance to reduce shimmering. Turn this off if textures disappear.",
        Key("pcsx2_mipmapping"),
        "enabled",
        SWITCH,
    );
    p.control(DatabasePatches, Compatibility, "Built-in game patches",
        "Apply corrections for this game from the built-in database. Additional patches for this edition are separate.",
        Ini("EmuCore","EnablePatches"),"true",&[("true","On"),("false","Off")]);
    p.control(
        InstantVu,
        Compatibility,
        "Instant VU1",
        "Finish graphics calculations earlier. Turn this off if a game has timing problems.",
        Key("pcsx2_instant_vu1"),
        "enabled",
        SWITCH,
    );
    p.control(HardwareDownloads, Compatibility, "Read graphics data",
        "Some games read back the picture to draw effects. Faster settings can cause missing effects or incorrect graphics.",
        Key("pcsx2_hw_download_mode"),"accurate",&[("accurate","Accurate"),("unsynchronized","Without waiting"),("disabled","Off")]);
    p.control(
        Widescreen,
        Picture,
        "Widescreen patches",
        "Use built-in widescreen patches where available. Leave this off for the original picture.",
        Key("pcsx2_widescreen_patches"),
        "disabled",
        SWITCH,
    );
    p.control(TextureLoading,Textures,"When to load images","Loading in the background keeps the game moving. Waiting for each texture can prevent a brief glimpse of the original.",Ini("EmuCore/GS","LoadTextureReplacementsAsync"),"true",&[("true","In the background"),("false","Before showing them")]);
    p.control(Precache,Textures,"Load the whole pack at startup","Can reduce pauses during play. Large packs may need several gigabytes of memory and take longer to start.",Ini("EmuCore/GS","PrecacheTextureReplacements"),"false",&[("false","Off"),("true","On")]);
    p.control(Blending,Picture,"Blending accuracy","Increase this if shadows or transparent effects look wrong. Higher settings can slow the game.",Key("pcsx2_blending_accuracy"),"basic",&[("minimum","Minimum"),("basic","Basic"),("medium","Medium"),("high","High"),("full","Full"),("maximum","Maximum")]);
    p.control(TextureFiltering,Picture,"Texture filtering","Choose how to smooth textures as they grow or shrink. The original setting follows the game.",Key("pcsx2_texture_filtering"),"bilinear_ps2",&[("bilinear_ps2","Original"),("nearest","Nearest"),("bilinear_forced","Bilinear"),("bilinear_forced_sprite","Bilinear except sprites")]);
    p.control(
        Anisotropy,
        Picture,
        "Anisotropic filtering",
        "Keep roads and other surfaces clearer when viewed at an angle.",
        Key("pcsx2_anisotropic_filtering"),
        "0",
        &[
            ("0", "Off"),
            ("2", "2×"),
            ("4", "4×"),
            ("8", "8×"),
            ("16", "16×"),
        ],
    );
    p.control(Deinterlace,Picture,"Deinterlacing","Try a different way of combining alternating lines if you see flickering or comb-like edges.",Key("pcsx2_deinterlace_mode"),"0",&[("0","Automatic"),("1","Off"),("2","Weave (top first)"),("3","Weave (bottom first)"),("4","Bob (top first)"),("5","Bob (bottom first)"),("6","Blend (top first)"),("7","Blend (bottom first)"),("8","Adaptive (top first)"),("9","Adaptive (bottom first)")]);
    p.control(NoInterlacing,Picture,"Progressive scan patches","Apply a built-in patch where available to draw complete frames instead of alternating lines.",Key("pcsx2_no_interlacing_patches"),"disabled",SWITCH);
    p.control(GameFixes,Compatibility,"Automatic game fixes","Apply compatibility fixes for this game from the built-in database. Leave this on unless troubleshooting.",Ini("EmuCore","EnableGameFixes"),"true",&[("true","On"),("false","Off")]);
    p.control(
        FastBoot,
        Compatibility,
        "Skip startup animation",
        "Start directly at the game. Turn this off if the game needs the console startup sequence.",
        Key("pcsx2_fast_boot"),
        "enabled",
        SWITCH,
    );
    p.control(Multithreading,Compatibility,"Multithreaded VU1","Run part of the console on a separate processor thread. Turning this off can help with timing problems.",Key("pcsx2_mtvu"),"enabled",SWITCH);
    p.control(CycleRate,Compatibility,"EE cycle rate","Change the speed of the emulated processor. This can affect game speed, sound and stability.",Key("pcsx2_ee_cycle_rate"),"0",&[("-3","50%"),("-2","60%"),("-1","75%"),("0","100%"),("1","130%"),("2","180%"),("3","300%")]);
    p.control(CycleSkip,Compatibility,"EE cycle stealing","Skip some processor cycles to reduce the load. This can cause stuttering or break game timing.",Key("pcsx2_ee_cycle_skip"),"0",&[("0","Off"),("1","Mild"),("2","Moderate"),("3","Maximum")]);
    p
}
