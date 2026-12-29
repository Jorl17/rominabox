//! Exercise the full export and inspect the shipped files without starting a player.
mod export_fixture;
mod support;

#[cfg(windows)]
use export_fixture::windows_kit;
#[cfg(unix)]
use export_fixture::windows_kit_here as windows_kit;
use export_fixture::{export_request_from, unpack, workspace};
use rominabox_engine::packaging::{export_game, ContentLayout, ExportTarget, Installation};
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn the_same_cartridge_can_travel_inside_the_program_or_beside_it() {
    let root = workspace();
    let mut request = export_request_from(&root, windows_kit(&root));
    request.game.target = ExportTarget::Windows;
    let cancelled = AtomicBool::new(false);
    let embedded = export_game(&request, &cancelled, |_| {}).unwrap();
    assert!(embedded.supporting_folder.is_none());
    let before = root.join("embedded");
    unpack(&embedded.app_path, &before);
    assert_eq!(
        fs::read(before.join("Resources/content/sonic.bin")).unwrap(),
        b"RIBtest"
    );
    assert!(!before.join("Resources/Content.index").exists());

    request.game.windows_content.layout = ContentLayout::Folder;
    request.replace = true;
    let external = export_game(&request, &cancelled, |_| {}).unwrap();
    assert_eq!(
        external.supporting_folder.as_deref(),
        Some("Hotkey Isolation Data")
    );
    let data = request.output_dir.join("Hotkey Isolation Data");
    assert_eq!(fs::read(data.join("sonic.bin")).unwrap(), b"RIBtest");
    assert_eq!(embedded.content_bytes, external.content_bytes);
    let renamed = request.output_dir.join("New Name.exe");
    fs::rename(&external.app_path, &renamed).unwrap();
    let after = root.join("external");
    unpack(&renamed, &after);
    assert!(!after.join("Resources/content").exists());
    for name in [
        "Resources/launch.plan",
        "Resources/game-core.dll",
        "Runtime/retroarch.exe",
    ] {
        assert_eq!(
            fs::read(before.join(name)).unwrap(),
            fs::read(after.join(name)).unwrap()
        );
    }
    let marker = fs::read_to_string(data.join(".rominabox")).unwrap();
    let index = fs::read_to_string(after.join("Resources/Content.index")).unwrap();
    assert!(index.starts_with(&format!("{marker}\t7\tprompt\tHotkey Isolation Data\n")));
    assert!(index.ends_with("\tsonic.bin\n"));

    request.game.windows_content.installation = Installation::Off;
    let off = export_game(&request, &cancelled, |_| {}).unwrap();
    let unpacked = root.join("off");
    unpack(&off.app_path, &unpacked);
    let off_index = fs::read_to_string(unpacked.join("Resources/Content.index")).unwrap();
    assert_eq!(off_index, index.replace("\tprompt\t", "\toff\t"));

    fs::write(data.join("sonic.bin"), b"changed").unwrap();
    assert!(
        export_game(&request, &cancelled, |_| {}).is_err(),
        "never reuse a changed Data folder"
    );
    assert_eq!(fs::read(data.join("sonic.bin")).unwrap(), b"changed");
}

#[test]
fn export_disc_with_a_pack_and_per_game_choices() {
    use rominabox_engine::enhancements::Setting;
    let root = workspace();
    let kit = windows_kit(&root);
    fs::copy(
        kit.join("cores/genesis_plus_gx_libretro.dll"),
        kit.join("cores/pcee2_libretro.dll"),
    )
    .unwrap();
    fs::write(kit.join("licenses/pcee2.txt"), "Test licence").unwrap();
    let mut request = export_request_from(&root, kit);
    let cancel = AtomicBool::new(false);
    let game = &mut request.game;
    game.target = ExportTarget::Windows;
    game.system = "ps2".to_string();
    game.rom = root.join("Disc.iso");
    fs::write(&game.rom, b"BOOT2 = cdrom0:\\SLUS_250.12;1").unwrap();
    game.windows_content.layout = ContentLayout::Folder;
    let bios = root.join("My console.bin");
    let mut bytes = vec![0u8; 4194304];
    bytes[..14].copy_from_slice(b"0100AC20000101");
    bytes[256..261].copy_from_slice(b"RESET");
    bytes[268] = 16;
    bytes[272..278].copy_from_slice(b"ROMVER");
    bytes[284] = 14;
    bytes[16..30].copy_from_slice(b"0100AC20000101");
    fs::write(&bios, bytes).unwrap();
    game.firmware.push(bios);
    let pack = root.join("HD/replacements");
    fs::create_dir_all(&pack).unwrap();
    image::RgbaImage::new(8, 8)
        .save(pack.join("aabbccdd-00001111.png"))
        .unwrap();
    let query: rominabox_engine::enhancements::Query = serde_json::from_value(serde_json::json!({
        "system":"ps2", "target":"windows", "bothPlatforms":true, "intelMacs":true,
        "pack":{"rom":game.rom,"path":pack},
    }))
    .unwrap();
    let choices = serde_json::to_value(query.check().unwrap()).unwrap();
    assert_eq!(choices["textures"]["images"], 1);
    assert_eq!(choices["textures"]["acceptsZip"], true);
    assert_eq!(choices["intelMacsAvailable"], false);
    assert!(choices["controls"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["key"] == "resolution" && c["choices"][5][0] == "6"));
    game.enhancements.texture_pack = Some(pack);
    game.enhancements
        .choices
        .insert(Setting::Resolution, "6".into());
    game.enhancements
        .choices
        .insert(Setting::CycleRate, "-1".into());
    game.enhancements
        .choices
        .insert(Setting::Precache, "true".into());
    use rominabox_engine::projects::{
        open_project, save_project, ProjectOpenRequest, ProjectSaveRequest,
    };
    let archive_path = root.join("disc.ribproject");
    save_project(&ProjectSaveRequest {
        archive_path: archive_path.clone(),
        settings: request.game.clone(),
    })
    .unwrap();
    request.game = open_project(&ProjectOpenRequest {
        archive_path,
        extraction_dir: root.join("reopened"),
    })
    .unwrap()
    .settings;
    assert!(request
        .game
        .enhancements
        .texture_pack
        .as_ref()
        .unwrap()
        .starts_with(root.join("reopened")));
    let result = export_game(&request, &cancel, |_| {}).unwrap();
    let after = root.join("unpacked");
    unpack(&result.app_path, &after);
    let res = after.join("Resources");
    assert!(res.join("firmware/pcsx2/bios/My console.bin").exists());
    let recipe = fs::read_to_string(res.join("Recipe/recipe.json")).unwrap();
    assert!(!recipe.contains(root.to_str().unwrap()));
    assert!(recipe.contains("content/textures"));
    let options = fs::read_to_string(res.join("core-options/PCEE2/PCEE2.opt")).unwrap();
    for line in [
        "pcsx2_renderer = \"opengl\"",
        "pcsx2_texture_replacements = \"content\"",
        "pcsx2_upscale_multiplier = \"6\"",
        "pcsx2_ee_cycle_rate = \"-1\"",
    ] {
        assert!(options.lines().any(|s| s == line), "{options}");
    }
    let settings = fs::read_to_string(res.join("defaults/pcsx2/inis/PCSX2.ini")).unwrap();
    assert!(settings.contains("PrecacheTextureReplacements = true"));
    let data = request.output_dir.join("Hotkey Isolation Data");
    assert!(data
        .join("textures/SLUS-25012/replacements/aabbccdd-00001111.png")
        .exists());
    let plan = fs::read_to_string(res.join("launch.plan")).unwrap();
    assert!(plan.contains("video_driver = \"glcore\""));
    request.replace = true;
    request
        .game
        .enhancements
        .choices
        .insert(Setting::Resolution, "999".into());
    assert!(export_game(&request, &cancel, |_| {})
        .unwrap_err()
        .to_string()
        .contains("Internal Resolution"));
}
