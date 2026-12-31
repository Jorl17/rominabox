//! Import from ordinary settings text. Never read an installed emulator.
use rominabox_engine::enhancements::{import::preview, Query, Selection, Setting};
use rominabox_engine::packaging::ExportTarget::Windows;
use serde_json::{from_value, json, to_value};

#[test]
fn only_offer_import_for_settings_the_selected_cores_share() {
    for (system, expected) in [
        ("ps2", json!("pcsx2")),
        ("gb", json!("libretro")),
        ("megadrive", json!("libretro")),
        ("atari2600", json!("libretro")),
    ] {
        let query: Query =
            from_value(json!({"system":system,"target":"windows","bothPlatforms":true})).unwrap();
        assert_eq!(
            to_value(query.check().unwrap()).unwrap()["settingsImport"],
            expected
        );
    }
}

#[test]
fn region_choices_follow_the_core_on_both_platforms() {
    for (system, option, choice) in [
        ("nes", "nestopia_force_system", "famicom"),
        ("snes", "snes9x_region", "pal"),
        ("megadrive", "genesis_plus_gx_region_detect", "ntsc-j"),
        ("ps1", "pcsx_rearmed_region", "PAL"),
        ("dreamcast", "reicast_region", "Europe"),
        ("atari2600", "stella_console", "secam"),
    ] {
        let query: Query =
            from_value(json!({"system":system,"target":"windows","bothPlatforms":true})).unwrap();
        let available = to_value(query.check().unwrap()).unwrap();
        let control = available["controls"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"] == "region")
            .unwrap();
        assert_eq!(control["group"], "compatibility");
        assert_eq!(
            control["default"],
            if system == "dreamcast" {
                "Default"
            } else {
                "auto"
            }
        );
        assert_eq!(control["choices"][0][1], "Automatic");
        let line = format!("{option} = \"{choice}\"");
        let review = preview(system, Windows, &Selection::default(), &[&line]).unwrap();
        assert_eq!(review.applied[0].control, Some(Setting::Region));
        assert_eq!(review.applied[0].choice.as_deref(), Some(choice));
    }
}

#[test]
fn picture_choices_use_the_option_of_each_console() {
    for (console, option) in [
        ("nes", "nestopia_nospritelimit"),
        ("snes", "snes9x_reduce_sprite_flicker"),
        ("megadrive", "genesis_plus_gx_no_sprite_limit"),
        ("pce", "pce_fast_nospritelimit"),
    ] {
        let line = format!("{option} = \"enabled\"");
        let review = preview(console, Windows, &Selection::default(), &[&line]).unwrap();
        assert_eq!(review.applied[0].control, Some(Setting::ReduceFlicker));
        assert_eq!(review.applied[0].choice.as_deref(), Some("enabled"));
    }
    let review = preview(
        "snes",
        Windows,
        &Selection::default(),
        &["snes9x_mode7_hires=4x"],
    )
    .unwrap();
    assert_eq!(review.applied[0].control, Some(Setting::Mode7Detail));
}

#[test]
fn direct_core_options_must_match_the_selected_game() {
    let mut selection = Selection::default();
    let file = "# a core option\ngambatte_gb_colorization = \"gbc\"\nreicast_custom_textures = \"enabled\"";
    let result = preview("gb", Windows, &selection, &[file]).unwrap();
    assert_eq!(result.applied.len(), 1);
    let item = &result.applied[0];
    assert_eq!(item.control, Some(Setting::Palette));
    assert_eq!(item.choice.as_deref(), Some("GBC"));
    assert!(!result.skipped.is_empty());
    selection.imported = Some(result.imported);
    assert!(preview("n64", Windows, &selection, &[]).is_err());
    assert!(preview("ps2", Windows, &selection, &[]).is_err());
    assert_eq!(
        preview("gb", Windows, &selection, &[]).unwrap().applied[0].value,
        item.value
    );
}

#[test]
fn reject_tampered_snapshot_values_and_unavailable_keys() {
    for (key, value) in [
        ("Folders/BIOS", "private"),
        ("EmuCore/GS/upscale_multiplier", "7"),
        ("EmuCore/GS/Renderer", "0"),
        ("EmuCore/GS/UserHacks", "true\nHostFs = true"),
        ("EmuCore/GS/UserHacks_AutoFlushLevel", "3"),
        ("emucore/EnableGameFixes", "false"),
    ] {
        let selection =
            from_value(json!({"imported":{"adapter":"pcsx2","values":{(key):value}}})).unwrap();
        let message = preview("ps2", Windows, &selection, &[]).unwrap_err();
        assert!(!message.contains("private"));
    }
}

#[test]
fn keep_personal_settings_out_of_the_snapshot_and_the_preview() {
    let invalid = "C:\\private=secret\n[Folders]\nGameSettings=C:\\private\n\
        [EmuCore/GS]\nRenderer=11\nupscale_multiplier=2.5\nfilter=private\n\
        [EmuCore]\nHostFs=true\nEnablePINE=true\n[MemoryCards]\nSlot1_Filename=secret\n\
        [EmuCore/GS]\n[broken\nfxaa=true\n[EmuCore/GS]\nCASSharpness=17";
    let result = preview("ps2", Windows, &Selection::default(), &[invalid]).unwrap();
    assert!(result.applied.is_empty());
    assert!(!result.skipped.is_empty());
    let encoded = serde_json::to_string(&result).unwrap();
    assert!(!encoded.contains("private") && !encoded.contains("secret"));
    for text in [
        "\0".to_string(),
        "x".repeat((2 << 20) + 1),
        "\n".repeat(32_769),
    ] {
        assert!(preview("ps2", Windows, &Selection::default(), &[&text]).is_err());
    }
}

#[test]
fn preserve_global_values_when_no_game_file_exists_and_allow_removal() {
    let mut settings = Selection::default();
    settings.choices.insert(Setting::Resolution, "1".into());
    let result = preview(
        "ps2",
        Windows,
        &settings,
        &["[EmuCore/GS]\nupscale_multiplier=4.0"],
    )
    .unwrap();
    assert_eq!(result.applied[0].choice.as_deref(), Some("4"));
    settings.imported = Some(result.imported);
    assert_eq!(
        to_value(&settings).unwrap()["imported"],
        json!({
            "adapter":"pcsx2","values":{"EmuCore/GS/upscale_multiplier":"4"}
        })
    );
    settings.imported = None;
    assert_eq!(
        to_value(&settings).unwrap(),
        json!({"choices":{"resolution":"1"}})
    );
}

#[test]
fn import_verified_core_values_for_other_consoles() {
    for (system, line, control) in [
        (
            "gba",
            "mgba_interframe_blending=mix_smart",
            Setting::FrameBlending,
        ),
        ("lynx", "handy_rot=90", Setting::Orientation),
        ("wonderswan", "wswan_language=japanese", Setting::Language),
        ("neogeopocket", "ngp_language=japanese", Setting::Language),
        ("atari5200", "a5200_mix_frames=mix", Setting::FrameBlending),
        (
            "atari7800",
            "prosystem_gamepad_dual_stick_hack=enabled",
            Setting::SecondStick,
        ),
        ("ps1", "pcsx_rearmed_dithering=disabled", Setting::Dithering),
        (
            "dreamcast",
            "reicast_anisotropic_filtering=8",
            Setting::Anisotropy,
        ),
    ] {
        let review = preview(system, Windows, &Selection::default(), &[line]).unwrap();
        assert_eq!(review.applied[0].control, Some(control), "{system}");
    }
}

#[test]
fn scoped_imports_keep_other_groups_and_filter_extra_options() {
    use rominabox_engine::enhancements::import::Request;
    let review = |scope: &str, selection: serde_json::Value, edits: &str| {
        let request: Request = from_value(json!({
            "system":"ps2","target":"windows","scope":scope,"selection":selection,"edits":edits
        }))
        .unwrap();
        to_value(request.review().unwrap()).unwrap()
    };
    let mixed = "[EmuCore/GS]\nupscale_multiplier=4\nfxaa=true\n[EmuCore/Speedhacks]\nEECycleRate=1\nfastCDVD=true";
    let first = review("picture", json!({}), mixed);
    assert_eq!(
        first["imported"]["values"],
        json!({"EmuCore/GS/upscale_multiplier":"4","EmuCore/GS/fxaa":"true"})
    );
    let second = review(
        "compatibility",
        json!({"imported":first["imported"]}),
        &mixed.replace("multiplier=4", "multiplier=2"),
    );
    assert_eq!(second["applied"].as_array().unwrap().len(), 2);
    assert!(second["applied"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["group"] == "compatibility"));
    assert_eq!(
        second["imported"]["values"],
        json!({"EmuCore/GS/upscale_multiplier":"4","EmuCore/GS/fxaa":"true","EmuCore/Speedhacks/EECycleRate":"1","EmuCore/Speedhacks/fastCDVD":"true"})
    );
}

#[test]
fn presets_expand_to_supported_choices_on_both_targets() {
    for (system, ultra) in [
        ("ps2", "6"),
        ("dreamcast", "3840x2880"),
        ("n64", "6"),
        ("gamecube", "6"),
    ] {
        let query: Query =
            from_value(json!({"system":system,"target":"windows","bothPlatforms":true})).unwrap();
        let reply = to_value(query.check().unwrap()).unwrap();
        let levels = reply["quality"].as_array().unwrap();
        assert_eq!(levels.len(), 5, "{system}");
        assert_eq!(levels[4]["choices"]["resolution"], ultra);
        for level in levels {
            for (key, value) in level["choices"].as_object().unwrap() {
                let control = reply["controls"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|c| c["key"] == *key)
                    .unwrap();
                assert!(control["choices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|pair| pair[0] == *value));
            }
        }
    }
}
