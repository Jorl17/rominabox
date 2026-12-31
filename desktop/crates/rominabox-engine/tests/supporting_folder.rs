//! Exercise the full export and inspect the shipped files without starting a player.
mod export_fixture;
mod support;
#[path = "support/android_pack.rs"]
mod android_pack;
#[path = "support/bc7_pack.rs"]
mod bc7_pack;
#[path = "support/native_patches.rs"]
mod native_patches;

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

fn disc_game(root: &std::path::Path) -> rominabox_engine::packaging::ExportRequest {
    let kit = windows_kit(root);
    fs::copy(
        kit.join("cores/genesis_plus_gx_libretro.dll"),
        kit.join("cores/pcee2_libretro.dll"),
    )
    .unwrap();
    fs::write(kit.join("licenses/pcee2.txt"), "Test licence").unwrap();
    let mut request = export_request_from(root, kit);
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
    request
}

#[test]
fn export_disc_with_a_pack_and_per_game_choices() {
    use rominabox_engine::enhancements::Setting;
    let root = workspace();
    let mut request = disc_game(&root);
    let cancel = AtomicBool::new(false);
    let game = &mut request.game;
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

#[test]
fn import_global_game_and_typed_settings_into_an_export() {
    use rominabox_engine::enhancements::{import, Setting};
    use rominabox_engine::projects::{
        open_project, save_project, ProjectOpenRequest, ProjectSaveRequest,
    };
    let root = workspace();
    let mut request = disc_game(&root);
    let selection = &mut request.game.enhancements;
    selection.choices.insert(Setting::Resolution, "2".into());
    selection.choices.insert(Setting::GameFixes, "true".into());

    let global = "\u{feff}; global preferences\r\n[EmuCore/GS]\r\nupscale_multiplier=3.0\r\n\
        accurate_blending_unit=4\r\nfilter=2\r\nTriFilter=-1\r\n\
        [EmuCore/CPU]\nFPU.Roundmode = 3\n[EmuCore]\nEnableGameFixes=false\n\
        [Folders]\nGameSettings=C:\\private\\games\n[Achievements]\nToken=private-token\n";
    let game = "[emucore/gs]\nUPSCALE_MULTIPLIER=4.0000\nFXAA=1\nfilter=1\n\
        [EmuCore/Speedhacks]\nEECycleRate=-2\n[EmuCore/Gamefixes]\nEETimingHack=YES";
    let preview =
        import::preview("ps2", ExportTarget::Windows, selection, &[global, game]).unwrap();
    let resolution = preview
        .applied
        .iter()
        .find(|c| c.control == Some(Setting::Resolution))
        .unwrap();
    assert_eq!(resolution.choice.as_deref(), Some("4"));
    assert!(resolution.overrides);
    assert!(!preview.skipped.is_empty());
    assert!(!serde_json::to_string(&preview).unwrap().contains("private"));
    selection.imported = Some(preview.imported);

    let edits = "upscale_multiplier=6\nUpScale_Multiplier=5\nEmuCore/GS/UserHacks=true\n\
        EmuCore/GS/UserHacks_HalfPixelOffset=3";
    let preview = import::preview("ps2", ExportTarget::Windows, selection, &[edits]).unwrap();
    assert!(preview.skipped.is_empty());
    let imported = preview.imported;
    selection.imported = Some(imported.clone());

    let archive_path = root.join("settings.rominabox");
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
    let restored = &request.game.enhancements;
    assert_eq!(restored.imported.as_ref(), Some(&imported));
    assert_eq!(restored.choices[&Setting::Resolution], "2");

    let export = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    unpack(&export.app_path, &root.join("unpacked"));
    let res = root.join("unpacked/Resources");
    let recipe = fs::read_to_string(res.join("Recipe/recipe.json")).unwrap();
    assert!(!recipe.contains("private"));
    let recipe: serde_json::Value = serde_json::from_str(&recipe).unwrap();
    assert_eq!(
        recipe["game"]["enhancements"]["imported"],
        serde_json::to_value(imported).unwrap()
    );
    let options = fs::read_to_string(res.join("core-options/PCEE2/PCEE2.opt")).unwrap();
    for (name, value) in [
        ("pcsx2_upscale_multiplier", "5"),
        ("pcsx2_blending_accuracy", "full"),
        ("pcsx2_texture_filtering", "bilinear_forced"),
        ("pcsx2_trilinear_filtering", "auto"),
        ("pcsx2_fxaa", "enabled"),
        ("pcsx2_ee_cycle_rate", "-2"),
    ] {
        let lines: Vec<_> = options.lines().filter(|l| l.starts_with(name)).collect();
        assert_eq!(lines, [format!("{name} = \"{value}\"")]);
    }
    let settings = fs::read_to_string(res.join("defaults/pcsx2/inis/PCSX2.ini")).unwrap();
    assert!(!settings.contains("private") && !settings.contains("upscale_multiplier"));
    for line in [
        "EnableGameFixes = false",
        "EETimingHack = true",
        "FPU.Roundmode = 3",
        "UserHacks = true",
        "UserHacks_HalfPixelOffset = 3",
    ] {
        assert!(settings.lines().any(|l| l == line), "{settings}");
    }
    assert_eq!(settings.matches("EnableGameFixes").count(), 1);
}

#[test]
fn the_wrong_core_release_cannot_supply_a_game_or_its_notice() {
    use rominabox_engine::cores::{Response, Transport, Version};
    use rominabox_engine::packaging::export_game_fetching;
    use std::io::Write;

    struct WrongRelease;
    impl Transport for WrongRelease {
        fn head(&self, url: &str) -> Result<Version, ()> {
            panic!("unexpected nightly check at {url}")
        }
        fn get(&self, url: &str) -> Result<Response, ()> {
            assert!(url.starts_with("https://github.com/Jorl17/pcee2-libretro/releases/download/pcee2-"), "{url}");
            assert!(url.ends_with("/pcee2-windows-x86_64.zip"), "{url}");
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for name in ["pcee2_libretro.dll", "pcee2.txt"] {
                writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                writer.write_all(b"wrong version").unwrap();
            }
            Ok(Response { body: writer.finish().unwrap().into_inner(), version: Version::default() })
        }
    }

    let root = workspace();
    let mut request = disc_game(&root);
    let cache = root.join("cache");
    request.core_cache = Some(cache.clone());
    let mut fetching = false;
    let err = export_game_fetching(&request, &AtomicBool::new(false), |event| {
        fetching |= event.cores.is_some();
    }, &WrongRelease).unwrap_err();
    assert!(fetching);
    assert!(err.message.contains("could not be verified"), "{err:?}");
    assert!(!cache.exists());
}

#[test]
#[ignore = "set ROMINABOX_TEST_CORE_ARCHIVES to the directory made by pack_pcee2.py"]
fn one_verified_download_supplies_the_windows_game_and_the_next_export() {
    use rominabox_engine::cores::{Response, Transport, Version};
    use rominabox_engine::packaging::export_game_fetching;
    use std::cell::Cell;
    use std::path::PathBuf;

    struct Mirror(Cell<u32>);
    impl Transport for Mirror {
        fn head(&self, url: &str) -> Result<Version, ()> {
            panic!("unexpected nightly check at {url}")
        }
        fn get(&self, url: &str) -> Result<Response, ()> {
            self.0.set(self.0.get() + 1);
            let dir = PathBuf::from(std::env::var_os("ROMINABOX_TEST_CORE_ARCHIVES").unwrap());
            let body = fs::read(dir.join(url.rsplit('/').next().unwrap())).unwrap();
            Ok(Response { body, version: Version::default() })
        }
    }

    let root = workspace();
    let mut request = disc_game(&root);
    let cache = root.join("cache");
    request.core_cache = Some(cache.clone());
    let transport = Mirror(Cell::new(0));
    let export = |request: &_| {
        export_game_fetching(request, &AtomicBool::new(false), |_| {}, &transport).unwrap()
    };
    let first = export(&request);
    let after = root.join("unpacked");
    unpack(&first.app_path, &after);
    let release = fs::read_dir(cache).unwrap().next().unwrap().unwrap().path();
    let notice = release.join("licenses/pcee2.txt");
    let resources = after.join("Resources");
    assert!(fs::read(resources.join("game-core.dll")).unwrap() == fs::read(release.join("cores/pcee2_libretro.dll")).unwrap());
    assert!(fs::read(resources.join("Legal/Licenses/pcee2.txt")).unwrap() == fs::read(&notice).unwrap());
    request.game.title = "Another copy".into();
    export(&request);
    assert_eq!(transport.0.get(), 1);
    fs::write(&notice, b"incomplete").unwrap();
    request.game.title = "Repaired".into();
    export(&request);
    assert_eq!(transport.0.get(), 2);
    assert!(fs::read(resources.join("Legal/Licenses/pcee2.txt")).unwrap() == fs::read(notice).unwrap());
}

mod bios {
    use super::*;
    use rominabox_engine::cores::{Response, Transport, Version};
    use rominabox_engine::packaging::export_game_fetching;
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::cell::Cell;

    struct Releases {
        image: Vec<u8>,
        calls: Cell<usize>,
        corrupt: bool,
    }

    impl Transport for Releases {
        fn head(&self, url: &str) -> Result<Version, ()> {
            panic!("unexpected HEAD {url}")
        }

        fn get(&self, url: &str) -> Result<Response, ()> {
            self.calls.set(self.calls.get() + 1);
            let body = if url
                .starts_with("https://api.github.com/repos/TamaribaEmu/OpenPS2BIOS/releases?")
            {
                let release = |v: &str, file: &str, prerelease: bool| {
                    json!({
                        "tag_name":format!("v{v}"), "draft":false, "prerelease":prerelease,
                        "assets":[{"name":file,"size":self.image.len(),"state":"uploaded",
                        "digest":format!("sha256:{:x}", Sha256::digest(&self.image))}]
                    })
                };
                serde_json::to_vec(&json!([
                    release("4.0", "OpenPS2BIOS-4.0.bin", true),
                    release("3.1", "OpenPS2BIOS-3.1.bin.sha256", false),
                    release("3.0", "other.bin", false),
                    release("2.0", "OpenPS2BIOS-2.0.bin", false),
                    release("1.0", "OpenPS2BIOS-1.0.bin", false)
                ]))
                .unwrap()
            } else {
                assert_eq!(url,"https://github.com/TamaribaEmu/OpenPS2BIOS/releases/download/v2.0/OpenPS2BIOS-2.0.bin");
                let mut bytes = self.image.clone();
                if self.corrupt {
                    bytes[1024] ^= 1;
                }
                bytes
            };
            Ok(Response {
                body,
                version: Version::default(),
            })
        }
    }

    #[test]
    fn prevent_a_dropped_bios_from_shipping_with_the_wrong_console() {
        use rominabox_engine::systems::{assess_firmware, find};
        let root = workspace();
        let ps2 = disc_game(&root);
        let wrong = assess_firmware(find("n64").unwrap(), &ps2.game.firmware);
        assert!(!wrong.can_continue);
        assert!(wrong.refusal().contains("My console.bin"));
        let gamecube = find("gamecube").unwrap();
        assert!(assess_firmware(gamecube, &[]).can_continue);
        let first = root.join("first.rom");
        let other = root.join("other.rom");
        let mut bytes = vec![0; 2 << 20];
        let header = b"(C) 1999-2001 Nintendo.  All rights reserved.(C) 1999 ArtX Inc.  All rights reserved.";
        bytes[..header.len()].copy_from_slice(header);
        fs::write(&first, &bytes).unwrap();
        fs::write(&other, &bytes).unwrap();
        assert!(!assess_firmware(gamecube, &[first, other]).can_continue);
    }

    #[test]
    fn separate_a_renamed_bios_from_a_game_and_keep_an_ordinary_bin() {
        use rominabox_engine::{builder::complete_game, content::split_drop};
        let root = workspace();
        let request = disc_game(&root);
        let bios = &request.game.firmware[0];
        let disc = &request.game.rom;
        let ordinary = root.join("Game.bin");
        fs::write(&ordinary, vec![0; 4194304]).unwrap();
        let drop = split_drop(&[ordinary.clone()]).unwrap();
        assert_eq!(drop.rom, Some(ordinary));
        assert!(drop.firmware.is_empty());
        let project = complete_game(json!({
            "rom":bios, "files":{"added":[disc,bios]}, "system":"ps2", "title":"Test", "online":false
        }).as_object().unwrap().clone()).unwrap().request;
        assert_eq!(&project.rom, disc);
        assert!(project.files.added.is_empty());
        assert_eq!(project.firmware, [bios.clone()]);
        let named = root.join("SCPH5501.BIN");
        fs::write(&named, b"example").unwrap();
        let drop = split_drop(&[named.clone(), disc.clone()]).unwrap();
        assert_eq!(drop.firmware, [named]);
        assert_eq!(drop.rom.as_ref(), Some(disc));
    }

    #[test]
    fn only_a_game_without_firmware_downloads_the_latest_release_with_a_bios() {
        let root = workspace();
        let mut request = disc_game(&root);
        let mut server = Releases {
            image: fs::read(&request.game.firmware[0]).unwrap(),
            calls: Cell::new(0),
            corrupt: false,
        };
        let cancel = AtomicBool::new(false);
        export_game_fetching(&request, &cancel, |_| {}, &server).unwrap();
        request.replace = true;
        request.game.firmware.clear();
        assert_eq!(server.calls.get(), 0);
        let made = export_game_fetching(&request, &cancel, |_| {}, &server).unwrap();
        assert_eq!(server.calls.get(), 2);
        let dest = root.join("automatic");
        unpack(&made.app_path, &dest);
        let res = dest.join("Resources");
        let name = "pcsx2/bios/OpenPS2BIOS-2.0.bin";
        assert_eq!(
            fs::read(res.join("firmware").join(name)).unwrap(),
            server.image
        );
        let read = |file: &str| {
            serde_json::from_slice::<serde_json::Value>(&fs::read(res.join(file)).unwrap()).unwrap()
        };
        assert_eq!(read("game.json")["firmware"], json!([name]));
        assert_eq!(read("Recipe/recipe.json")["game"]["firmware"], json!([]));
        assert!(
            fs::read_to_string(res.join("Legal/Licenses/data/openps2bios.txt"))
                .unwrap()
                .contains("MIT License")
        );
        server.corrupt = true;
        let err = export_game_fetching(&request, &cancel, |_| {}, &server).unwrap_err();
        assert!(err.message.contains("verified"), "{err:?}");
        assert_eq!(server.calls.get(), 4);
        assert!(made.app_path.exists());
    }
}

#[test]
fn engine_update_reuses_the_original_disc_and_texture_index() {
    use rominabox_engine::game_data::{write_manifest, Game};
    use rominabox_engine::game_library::{Layout, Library};

    let root = workspace();
    let mut request = disc_game(&root);
    let pack = root.join("HD/replacements");
    fs::create_dir_all(&pack).unwrap();
    let image = "aabbccdd-00001111.png";
    image::RgbaImage::new(8, 8).save(pack.join(image)).unwrap();
    request.game.enhancements.texture_pack = Some(pack);
    let export = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let data = request.output_dir.join(export.supporting_folder.unwrap());
    let before = root.join("before");
    unpack(&export.app_path, &before);
    let resources = before.join("Resources");
    let index = fs::read_to_string(resources.join("Content.index")).unwrap();
    let identity = index.split('\t').nth(1).unwrap();
    let library = Library::at(root.join("local"), Layout::Windows);
    let game_data = library.data_dir(identity);
    fs::create_dir_all(&game_data).unwrap();
    let system = request.game.system.clone();
    write_manifest(&game_data, &Game {
        identity: identity.into(),
        title: request.game.title.clone(),
        system,
        console: "PlayStation 2".into(),
        content: "Disc.iso".into(),
        app: export.app_path.to_string_lossy().into_owned(),
        made_with: "0.5.0".into(),
        player_files: Vec::new(),
    }).unwrap();

    // A runtime update must not discover new textures or give the folder a new identity.
    let textures = data.join("textures/SLUS-25012/replacements");
    let texture = textures.join(image);
    let extra = textures.join("aabbccdd-00002222.png");
    fs::copy(&texture, &extra).unwrap();
    #[cfg(target_os = "macos")]
    let accessed = {
        let times = fs::FileTimes::new().set_accessed(std::time::UNIX_EPOCH);
        fs::File::open(&texture).unwrap().set_times(times).unwrap();
        texture.metadata().unwrap().accessed().unwrap()
    };
    library.update_engine(identity, &request.runtime_kit).unwrap();
    #[cfg(target_os = "macos")]
    assert_eq!(texture.metadata().unwrap().accessed().unwrap(), accessed,
        "an engine update read a texture from the Data folder");
    let after = root.join("after");
    unpack(&export.app_path, &after);
    let updated = after.join("Resources");
    assert_eq!(fs::read_to_string(updated.join("Content.index")).unwrap(), index);
    assert!(!updated.join("content").exists());
    for name in ["game.json", "launch.plan", "Recipe/recipe.json", "core-options/PCEE2/PCEE2.opt"] {
        assert_eq!(fs::read(updated.join(name)).unwrap(), fs::read(resources.join(name)).unwrap(), "{name}");
    }
    assert!(extra.exists());
}
