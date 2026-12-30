use super::*;
use rominabox_scratch::Scratch;
use std::fs;

#[path = "../../../tests/chd_writer/mod.rs"]
mod chd_writer;

#[test]
fn review_combines_global_preferences_with_this_edition_and_edits() {
    let base = Scratch::dir("effective-pcsx2");
    fs::create_dir(base.join("inis")).unwrap();
    fs::create_dir(base.join("gamesettings")).unwrap();
    fs::write(base.join("disc.iso"), image()).unwrap();
    fs::write(
        base.join("inis/PCSX2.ini"),
        "[EmuCore/GS]\nupscale_multiplier=2\nLoadTextureReplacementsAsync=false",
    )
    .unwrap();
    fs::write(
        base.join("gamesettings").join(GAME),
        "[EmuCore/GS]\nupscale_multiplier=4",
    )
    .unwrap();
    let review = |edits| {
        let request: crate::enhancements::import::Request =
            serde_json::from_value(serde_json::json!({
                "system":"ps2", "target":"windows", "edits":edits,
                "source": {"kind":"installation","folder":*base,"rom":base.join("disc.iso")}
            }))
            .unwrap();
        serde_json::to_value(request.review().unwrap()).unwrap()
    };
    let result = review("");
    assert_eq!(result["origin"], "matched");
    assert_eq!(result["global"], true);
    let values = &result["imported"]["values"];
    assert_eq!(values["EmuCore/GS/upscale_multiplier"], "4");
    assert_eq!(values["EmuCore/GS/LoadTextureReplacementsAsync"], "false");
    assert_eq!(
        review("[EmuCore/GS]\nupscale_multiplier=6")["imported"]["values"]
            ["EmuCore/GS/upscale_multiplier"],
        "6"
    );
}

const GAME: &str = "SCES-12345_464C450E.ini";

fn entry(target: &mut [u8], name: &[u8], start: u32, length: u32, dir: bool) -> usize {
    let count = (33 + name.len()).next_multiple_of(2);
    target[0] = count as u8;
    target[2..6].copy_from_slice(&start.to_le_bytes());
    target[10..14].copy_from_slice(&length.to_le_bytes());
    target[25] = if dir { 2 } else { 0 };
    target[32] = name.len() as u8;
    target[33..33 + name.len()].copy_from_slice(name);
    count
}

// A decoy serial, a nested BOOT2 file and a short last sector. Its final
// three bytes and the padding after the file must not affect the checksum.
fn image() -> Vec<u8> {
    let mut iso = vec![0; 28 * 2048];
    iso[..11].copy_from_slice(b"SLUS_999.99");
    iso[16 * 2048..16 * 2048 + 7].copy_from_slice(b"\x01CD001\x01");
    entry(&mut iso[16 * 2048 + 156..], &[0], 20, 4096, true);
    let cnf = b"BOOT2 = cdrom0:\\BIN\\sces_123.45;2\r\nVMODE=PAL\r\n";
    entry(
        &mut iso[20 * 2048..],
        b"SYSTEM.CNF;1",
        23,
        cnf.len() as u32,
        false,
    );
    entry(&mut iso[21 * 2048..], b"BIN", 22, 2048, true);
    entry(&mut iso[22 * 2048..], b"SCES_123.45;1", 24, 2055, false);
    iso[23 * 2048..23 * 2048 + cnf.len()].copy_from_slice(cnf);
    iso[24 * 2048..24 * 2048 + 4].copy_from_slice(b"\x7fELF");
    iso[25 * 2048] = 0x71;
    iso[25 * 2048 + 4..26 * 2048].fill(0xff);
    iso
}

fn root() -> Scratch {
    let base = Scratch::dir("rominabox-pcsx2-files");
    fs::create_dir(base.join("inis")).unwrap();
    fs::create_dir(base.join("gamesettings")).unwrap();
    fs::write(
        base.join("inis/PCSX2.ini"),
        b"[EmuCore]\nEnableCheats=false",
    )
    .unwrap();
    fs::write(base.join("disc.iso"), image()).unwrap();
    base
}

fn lookup(base: &Path) -> Files {
    discover(&base.join("disc.iso"), Some(base), None, |_| None).unwrap()
}

#[test]
fn prefer_the_boot_serial_and_elf_checksum_over_legacy_or_other_revisions() {
    let base = root();
    let folder = base.join("gamesettings");
    fs::write(folder.join("SCES-12345_AAAAAAAA.ini"), "different build").unwrap();
    fs::write(folder.join("SLUS-99999_464C450E.ini"), "different game").unwrap();
    let missing = lookup(&base);
    assert_eq!(missing.origin, GameOrigin::NotFound);
    assert!(missing.global.is_some());
    assert!(missing.game.is_none());
    fs::write(folder.join("464C450E.ini"), "legacy").unwrap();
    assert_eq!(lookup(&base).origin, GameOrigin::Legacy);
    fs::write(folder.join(GAME), "current").unwrap();
    let files = lookup(&base);
    assert_eq!(files.origin, GameOrigin::Matched);
    assert_eq!(files.game.as_deref(), Some("current"));
    assert_eq!(
        files.global.as_deref(),
        Some("[EmuCore]\nEnableCheats=false")
    );
}

#[test]
fn selected_portable_root_and_custom_game_folder() {
    let base = root();
    let bin = base.join("program");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("portable.txt"), " ..\r\n").unwrap();
    fs::write(
        base.join("inis/PCSX2.ini"),
        "[Folders]\nGameSettings=My Games",
    )
    .unwrap();
    fs::create_dir(base.join("My Games")).unwrap();
    fs::write(base.join("My Games").join(GAME), "custom").unwrap();
    let files = discover(&base.join("disc.iso"), Some(&bin), None, |text| {
        assert_eq!(text, "[Folders]\nGameSettings=My Games");
        Some("My Games".into())
    })
    .unwrap();
    assert_eq!(files.game.as_deref(), Some("custom"));
}

#[test]
fn a_selected_file_needs_neither_a_disc_nor_an_installation() {
    let base = root();
    let invalid = base.join("invalid");
    fs::write(base.join("portable.txt"), [0xff]).unwrap();
    let manual = base.join("Manual.ini");
    fs::write(&manual, "manual").unwrap();
    let files = discover(&invalid, Some(&base), Some(&manual), |_| panic!()).unwrap();
    assert_eq!(files.origin, GameOrigin::Selected);
    assert!(files.global.is_none());
    assert_eq!(files.game.as_deref(), Some("manual"));
    fs::File::create(&manual)
        .unwrap()
        .set_len(INI_LIMIT + 1)
        .unwrap();
    let error = discover(&invalid, Some(&base), Some(&manual), |_| panic!())
        .err()
        .unwrap();
    assert_eq!(error, UNREADABLE);
}

#[test]
fn unknown_disc_keeps_global_settings_without_guessing_by_name() {
    let base = root();
    fs::write(base.join("gamesettings").join(GAME), "game").unwrap();
    fs::write(base.join("disc.iso"), b"BOOT2 = cdrom0:\\SCES_123.45;1").unwrap();
    let files = lookup(&base);
    assert_eq!(files.origin, GameOrigin::UnknownDisc);
    assert!(files.global.is_some());
    assert!(files.game.is_none());
}

#[test]
fn identify_the_same_boot_file_in_cd_frames_and_chd() {
    let base = root();
    let iso = image();
    let mut cd = vec![0; 28 * 2352];
    for (sector, frame) in iso.chunks_exact(2048).zip(cd.chunks_exact_mut(2352)) {
        frame[24..24 + 2048].copy_from_slice(sector);
    }
    fs::write(base.join("track.bin"), &cd).unwrap();
    fs::write(
        base.join("disc.cue"),
        "FILE \"track.bin\" BINARY\n TRACK 01 MODE2/2352\n INDEX 01 00:00:00\n",
    )
    .unwrap();
    fs::write(base.join("disc.m3u"), "disc.cue\n").unwrap();
    chd_writer::write_cd(
        &base.join("disc.chd"),
        &[chd_writer::CdTrack {
            kind: "MODE2_RAW",
            bytes: &cd,
            pregap: 0,
        }],
    );
    for name in ["disc.iso", "disc.cue", "disc.m3u", "disc.chd"] {
        assert_eq!(
            disc::identify(&base.join(name)),
            Some(("SCES-12345".into(), 0x464c450e)),
            "{name}"
        );
    }
}

#[test]
fn patch_choices_match_the_disc_revision_and_write_only_the_selection() {
    use crate::enhancements::{for_game, Query, Selection};
    use crate::target::Target;
    use serde_json::{from_value, json, to_value};
    let root = Scratch::dir("disc-patches");
    let rom = root.join("game.iso");
    let mut disc = image();
    for offset in [22 * 2048 + 33, 23 * 2048 + 20] {
        let serial = &mut disc[offset..offset + 11];
        assert!(serial.eq_ignore_ascii_case(b"SCES_123.45"));
        serial.copy_from_slice(b"SCES_533.72");
    }
    disc[24 * 2048 + 4..24 * 2048 + 8].copy_from_slice(&(0x464C450Eu32 ^ 0xCA9AA903).to_le_bytes());
    fs::write(&rom, &disc).unwrap();
    let query: Query =
        from_value(json!({"system":"ps2","rom":rom,"target":"windows","bothPlatforms":true}))
            .unwrap();
    let options = to_value(query.check().unwrap()).unwrap();
    assert_eq!(
        options["gamePatches"],
        json!({"edition":"SCES-53372_CA9AA903","groups":["1080i Mode","480p Mode"]})
    );
    let choose = |name| -> Selection {
        from_value(json!({"gamePatches":{"edition":"SCES-53372_CA9AA903","groups":[name]}}))
            .unwrap()
    };
    let p = for_game("ps2", Target::WindowsX86_64).unwrap();
    let selected = choose("480p Mode");
    assert_eq!(
        p.apply_to_game(&selected, &rom).unwrap().game_settings,
        Some((
            "SCES-53372_CA9AA903.ini".into(),
            "[Patches]\nEnable = 480p Mode\n".into()
        ))
    );
    let request: crate::enhancements::import::Request = from_value(json!({
        "system":"ps2", "target":"windows", "rom":rom, "selection":selected,
        "edits":"[Patches]\nDisable = 480p Mode\nEnable = 1080i Mode\nEnable = Unknown"
    }))
    .unwrap();
    let review = to_value(request.review().unwrap()).unwrap();
    assert_eq!(review["applied"].as_array().unwrap().len(), 2);
    assert_eq!(review["skipped"].as_array().unwrap().len(), 1);
    let mut overridden = selected.clone();
    overridden.imported = Some(from_value(review["imported"].clone()).unwrap());
    assert_eq!(
        p.apply_to_game(&overridden, &rom)
            .unwrap()
            .game_settings
            .unwrap()
            .1,
        "[Patches]\nEnable = 1080i Mode\n"
    );
    assert!(p.apply_to_game(&choose("Unlisted"), &rom).is_err());
    assert!(p
        .apply_to_game(&choose("480p Mode\n[Folders]"), &rom)
        .is_err());
    fs::write(&rom, image()).unwrap();
    assert!(p.apply_to_game(&selected, &rom).is_err());
    assert!(p.apply_to_game(&overridden, &rom).is_err());
}

#[test]
fn imported_rendering_takes_priority_before_checking_for_conflicts() {
    use crate::enhancements::{for_game, import::preview, Selection, Setting};
    use crate::packaging::ExportTarget::Windows;
    use crate::target::Target;
    let profile = for_game("ps2", Target::WindowsX86_64).unwrap();
    let mut settings = Selection::default();
    settings.choices.insert(Setting::Resolution, "3".into());
    let review = preview("ps2", Windows, &settings, &["[EmuCore/GS]\nRenderer=13"]).unwrap();
    settings.imported = Some(review.imported);
    assert!(profile.apply(&settings).is_err());
    let review = preview(
        "ps2",
        Windows,
        &settings,
        &["[EmuCore/GS]\nupscale_multiplier=1"],
    )
    .unwrap();
    settings.imported = Some(review.imported);
    let options = profile.apply(&settings).unwrap().options;
    assert!(options
        .iter()
        .any(|o| o.key == "pcsx2_renderer" && o.value == "software"));
    settings.texture_pack = Some("Textures".into());
    assert!(profile.apply(&settings).is_err());
}
