//! Updates of a game on this computer, on games we export from a stand-in kit
//! and install in a library of our own.

mod export_fixture;
mod support;
#[cfg(target_os = "macos")]
#[path = "game_updates/macos.rs"]
mod macos;

#[cfg(windows)]
use export_fixture::windows_kit;
#[cfg(unix)]
use export_fixture::windows_kit_here as windows_kit;
use export_fixture::{export_request_from, unpack, workspace};
use rominabox_engine::game_data::{write_manifest, Game};
use rominabox_engine::game_library::{Layout, Library};
use rominabox_engine::packaging::ExportTarget;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Every file under `folder`, by its path under it, with its bytes.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(directory) = waiting.pop() {
        for entry in fs::read_dir(&directory).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                found.insert(path.strip_prefix(folder).unwrap().to_path_buf(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// The game at `app`, installed in `library` as its launcher records it on
/// its first launch, with a save that says `save`.
fn install(library: &Library, app: &Path, identity: &str, save: &str) {
    let data = library.data_dir(identity);
    fs::create_dir_all(data.join("saves")).unwrap();
    write_manifest(
        &data,
        &Game {
            identity: identity.into(),
            title: "Hotkey Isolation".into(),
            system: "megadrive".into(),
            console: "Mega Drive / Genesis".into(),
            content: "sonic".into(),
            app: app.to_string_lossy().into_owned(),
            made_with: "0.4.3".into(),
            player_files: Vec::new(),
        },
    )
    .unwrap();
    fs::write(data.join("saves/sonic.srm"), save).unwrap();
}

#[test]
fn game_codes_follow_the_cartridge_through_an_engine_update() {
    use rominabox_engine::{content::split_drop, enhancements::Query};
    use serde_json::{from_value, json, to_value};
    let root = workspace();
    let mut request = export_request_from(&root, windows_kit(&root));
    request.game.target = ExportTarget::Windows;
    let rom = root.join("Game.v1.md");
    fs::rename(&request.game.rom, &rom).unwrap();
    request.game.rom = rom.clone();
    let first = root.join("First.CHT");
    let second = root.join("Second.cht");
    fs::write(&first, "cheats = 2\ncheat0_desc = \"Skip\"\ncheat0_code = \"AAAA-BBBB\"\ncheat1_desc = \"Jump\"\ncheat1_code = \"CCCC-DDDD\"\ncheat1_enable = true\n").unwrap();
    fs::write(&second, "cheats = 1\ncheat0_code = \"EEEE-FFFF\"\ncheat0_handler = 0\n").unwrap();
    let drop = split_drop(&[first.clone(), rom.clone(), second.clone()]).unwrap();
    assert_eq!(drop.rom.as_ref(), Some(&rom));
    assert_eq!(drop.patch_files, [first.clone(), second.clone()]);
    let query = |system: &str| from_value::<Query>(json!({
        "system":system, "target":"windows", "bothPlatforms":true,
        "rom":rom, "patchFiles":drop.patch_files
    })).unwrap().check();
    assert!(query("dreamcast").is_err());
    let mut options = to_value(query("megadrive").unwrap()).unwrap();
    assert_eq!(options["patchFormat"], "cht");
    assert_eq!(options["patchFiles"][0]["enabled"], json!(["Jump"]));
    assert!(options.get("matchedPatches").is_none());
    options["patchFiles"][1]["enabled"] = json!(["EEEE-FFFF"]);
    request.game.enhancements = from_value(json!({"patchFiles": options["patchFiles"]})).unwrap();
    fs::write(&first, "cheats=1\ncheat0_handler=1\ncheat0_code=A\n").unwrap();
    assert!(query("megadrive").is_err());
    fs::remove_file(first).unwrap();
    fs::remove_file(second).unwrap();
    let made = rominabox_engine::packaging::export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let inspect = |folder: &str| {
        let path = root.join(folder);
        unpack(&made.app_path, &path);
        let resources = path.join("Resources");
        let text = fs::read_to_string(resources.join("defaults/codes/Genesis Plus GX/Game.cht")).unwrap();
        assert_eq!(text, "cheats = \"2\"\ncheat0_code = \"CCCC-DDDD\"\ncheat0_enable = \"true\"\ncheat1_code = \"EEEE-FFFF\"\ncheat1_enable = \"true\"\n");
        assert!(fs::read_to_string(resources.join("launch.plan")).unwrap().contains("apply_cheats_after_load = \"true\""));
        let recipe = fs::read_to_string(resources.join("Recipe/recipe.json")).unwrap();
        assert!(!recipe.contains("AAAA-BBBB"));
        from_value::<String>(serde_json::from_str::<serde_json::Value>(&recipe).unwrap()["identity"].clone()).unwrap()
    };
    let id = inspect("before");
    let library = Library::at(root.join("data"), Layout::Windows);
    install(&library, &made.app_path, &id, "rings");
    library.update_engine(&id, &request.runtime_kit).unwrap();
    assert_eq!(inspect("after"), id);
}

/// A Windows game contains its recipe. When we build it again from that
/// recipe with the same kit, we make the same game, file for file, with the
/// same identity, and its saves stay.
#[test]
fn a_windows_game_built_again_from_its_recipe_is_the_same_game() {
    let root = workspace();
    let mut request = export_request_from(&root, windows_kit(&root));
    request.game.target = ExportTarget::Windows;
    let made = rominabox_engine::packaging::export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let before = root.join("before");
    let runtime_before = unpack(&made.app_path, &before);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(before.join("Resources/game.json")).unwrap()).unwrap();
    let identity = manifest["identity"].as_str().unwrap().to_string();
    let recipe: serde_json::Value =
        serde_json::from_slice(&fs::read(before.join("Resources/Recipe/recipe.json")).unwrap()).unwrap();
    assert_eq!(recipe["game"]["rom"], "content/sonic.bin", "a recipe names files with \"/\" on every platform");
    let library = Library::at(root.join("data"), Layout::Windows);
    install(&library, &made.app_path, &identity, "rings");

    library.update_engine(&identity, &request.runtime_kit).unwrap();

    let after = root.join("after");
    let runtime_after = unpack(&made.app_path, &after);
    assert_eq!(runtime_after, runtime_before);
    let (old, new) = (files(&before), files(&after));
    let differing: Vec<_> = old
        .keys()
        .chain(new.keys())
        .filter(|path| old.get(*path) != new.get(*path))
        .collect();
    assert!(differing.is_empty(), "the game built again differs in {differing:?}");
    assert_eq!(fs::read_to_string(library.data_dir(&identity).join("saves/sonic.srm")).unwrap(), "rings");
}

/// With a newer engine in the kit, the game built again from its recipe has
/// the kit's new files, and the same content, settings, identity and saves.
#[test]
fn a_windows_game_built_again_with_a_newer_engine_has_the_kits_new_files() {
    let root = workspace();
    let mut request = export_request_from(&root, windows_kit(&root));
    request.game.target = ExportTarget::Windows;
    let made = rominabox_engine::packaging::export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let before = root.join("before");
    unpack(&made.app_path, &before);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(before.join("Resources/game.json")).unwrap()).unwrap();
    let identity = manifest["identity"].as_str().unwrap().to_string();
    let library = Library::at(root.join("data"), Layout::Windows);
    install(&library, &made.app_path, &identity, "rings");
    let profiles: Vec<PathBuf> = files(&request.runtime_kit)
        .into_keys()
        .filter(|path| path.file_name().is_some_and(|name| name == "pad.cfg"))
        .map(|path| request.runtime_kit.join(path))
        .collect();
    assert!(!profiles.is_empty(), "the kit has no controller profile");
    for profile in &profiles {
        fs::write(profile, "input_device = \"a newer engine\"
").unwrap();
    }

    library.update_engine(&identity, &request.runtime_kit).unwrap();

    let after = root.join("after");
    unpack(&made.app_path, &after);
    for driver in ["xinput", "dinput"] {
        let profile = after.join("Resources/autoconfig").join(driver).join("pad.cfg");
        assert_eq!(fs::read_to_string(&profile).unwrap(), "input_device = \"a newer engine\"
", "{driver}");
    }
    for kept in ["Resources/game.json", "Resources/content/sonic.bin", "Resources/game-core.dll", "Resources/Recipe/recipe.json"] {
        assert_eq!(fs::read(after.join(kept)).unwrap(), fs::read(before.join(kept)).unwrap(), "{kept}");
    }
    assert!(library.games().iter().any(|game| game.game.identity == identity && game.app_present));
    assert_eq!(fs::read_to_string(library.data_dir(&identity).join("saves/sonic.srm")).unwrap(), "rings");
}

#[test]
fn updating_and_removing_a_game_respects_its_installed_or_portable_files() {
    use rominabox_engine::packaging::ContentLayout;

    for installed in [false, true] {
        let root = workspace();
        let mut request = export_request_from(&root, windows_kit(&root));
        request.game.target = ExportTarget::Windows;
        request.game.windows_content.layout = ContentLayout::Folder;
        request.identity = Some("17d4fb2036f9918053e6e2ab".into());
        let made = rominabox_engine::packaging::export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
        let app = &made.app_path;
        let nearby = request.output_dir.join(made.supporting_folder.unwrap());
        let marker = fs::read_to_string(nearby.join(".rominabox")).unwrap();
        let parts: Vec<_> = marker.split('\t').collect();
        let identity = parts[1];
        let local = root.join("local");
        let library = Library::at(local.clone(), Layout::Windows);
        install(&library, app, identity, "rings");
        let settings = library.data_dir(identity).join("volume.cfg");
        fs::write(&settings, "0.5").unwrap();
        let parent = local.join("ROM-in-a-Box/Content").join(identity);
        fs::create_dir_all(&parent).unwrap();
        let choice = parent.join(format!("{}.choice", parts[2]));
        let foreign = parent.join("other-revision");
        fs::write(&foreign, "keep").unwrap();
        let data = if installed {
            let folder = parent.join(parts[2]);
            fs::rename(&nearby, &folder).unwrap();
            folder
        } else {
            fs::write(&choice, "declined").unwrap();
            nearby
        };
        let staging = root.join("unpacked");
        let runtime = local.join(unpack(app, &staging));
        let runtimes = runtime.parent().unwrap();
        fs::create_dir_all(runtimes).unwrap();
        fs::rename(staging, &runtime).unwrap();
        let other = runtimes.join(format!("{identity}-abcdef01")).join("Resources");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("game.json"), r#"{"identity":"1234567890abcdefabcdef12"}"#).unwrap();
        let before = files(&data);
        let original = fs::read(app).unwrap();
        let file = data.join("sonic.bin");
        fs::rename(&file, data.join("missing")).unwrap();
        assert!(library.update_engine(identity, &request.runtime_kit).is_err());
        assert_eq!(fs::read(app).unwrap(), original);
        fs::rename(data.join("missing"), &file).unwrap();
        library.update_engine(identity, &request.runtime_kit).unwrap();
        assert_eq!(files(&data), before);
        assert_eq!(fs::read_to_string(settings).unwrap(), "0.5");
        assert_eq!(fs::read_to_string(library.data_dir(identity).join("saves/sonic.srm")).unwrap(), "rings");
        if installed {
            fs::write(data.join("extra"), "unrelated").unwrap();
            assert!(library.uninstall(identity).is_err());
            assert!(app.is_file());
            assert_eq!(fs::read_to_string(data.join("extra")).unwrap(), "unrelated");
            fs::remove_file(data.join("extra")).unwrap();
        } else {
            assert_eq!(fs::read_to_string(&choice).unwrap(), "declined");
        }
        library.uninstall(identity).unwrap();
        assert!(!app.exists() && !choice.exists());
        assert!(!runtime.exists(), "left the extracted game at {}", runtime.display());
        assert!(other.join("game.json").is_file());
        assert_eq!(fs::read_to_string(foreign).unwrap(), "keep");
        if installed {
            assert!(!data.exists());
        } else {
            assert_eq!(files(&data), before);
        }
    }
}

#[test]
fn engine_update_reuses_external_content_without_reading_the_cartridge() {
    let root = workspace();
    let mut request = export_request_from(&root, windows_kit(&root));
    request.game.target = ExportTarget::Windows;
    request.game.windows_content.layout = rominabox_engine::packaging::ContentLayout::Folder;
    let made = rominabox_engine::packaging::export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let data = request.output_dir.join(made.supporting_folder.unwrap());
    let before = root.join("before");
    unpack(&made.app_path, &before);
    let index = fs::read_to_string(before.join("Resources/Content.index")).unwrap();
    let identity = index.split('\t').nth(1).unwrap();
    let library = Library::at(root.join("local"), Layout::Windows);
    install(&library, &made.app_path, identity, "rings");
    let rom = data.join("sonic.bin");
    #[cfg(target_os = "macos")]
    let accessed = {
        let times = fs::FileTimes::new().set_accessed(std::time::UNIX_EPOCH);
        fs::File::open(&rom).unwrap().set_times(times).unwrap();
        rom.metadata().unwrap().accessed().unwrap()
    };
    let profile = files(&request.runtime_kit).into_keys().find(|p| p.ends_with("pad.cfg")).unwrap();
    fs::write(request.runtime_kit.join(profile), "input_device = \"new engine\"\n").unwrap();
    library.update_engine(identity, &request.runtime_kit).unwrap();
    #[cfg(target_os = "macos")]
    assert_eq!(rom.metadata().unwrap().accessed().unwrap(), accessed,
        "an engine update read the external cartridge");
    let after = root.join("after");
    unpack(&made.app_path, &after);
    assert_eq!(fs::read_to_string(after.join("Resources/Content.index")).unwrap(), index);
    assert!(files(&after).values().any(|b| b == b"input_device = \"new engine\"\n"));
    assert_eq!(fs::read(&rom).unwrap(), b"RIBtest");
}

/// One cached Windows core serves both layouts. Unpack each result independently
/// and compare the files, including the game recipe and the external index.
#[test]
fn core_updates_share_a_source_across_both_windows_layouts() {
    use rominabox_engine::cores::{Response, Transport, Version};
    use rominabox_engine::game_library::{CoreUpdate, CoreUpdates};
    use rominabox_engine::packaging::{export_game, ContentLayout};
    use rominabox_engine::target::Target;
    use std::cell::Cell;

    struct Offline(Cell<usize>);
    impl Transport for Offline {
        fn head(&self, _: &str) -> Result<Version, ()> {
            self.0.set(self.0.get() + 1);
            Err(())
        }

        fn get(&self, _: &str) -> Result<Response, ()> {
            panic!("the core and licence are both cached")
        }
    }

    let root = workspace();
    let kit = windows_kit(&root);
    let library = Library::at(root.join("local"), Layout::Windows);
    let mirror = Offline(Cell::new(0));
    let caches = root.join("cache");
    let cache = caches.join(Target::host().unwrap().key());
    let windows = caches.join(Target::WindowsX86_64.key());
    let dll = "cores/genesis_plus_gx_libretro.dll";
    let notice = "licenses/genesis_plus_gx.txt";
    let mut newer = fs::read(kit.join(dll)).unwrap();
    newer.extend_from_slice(b"new test version");
    fs::create_dir_all(windows.join("cores")).unwrap();
    fs::create_dir_all(windows.join("licenses")).unwrap();
    fs::write(windows.join(dll), &newer).unwrap();
    fs::write(windows.join(notice), b"updated licence").unwrap();

    let mut batch = CoreUpdates::new(&kit, &cache);
    let mut checks = 0;
    for (n, folder) in [false, true].into_iter().enumerate() {
        let mut request = export_request_from(&root, kit.clone());
        request.game.target = ExportTarget::Windows;
        request.game.title = format!("Example {n}");
        let identity = format!("{:024x}", n + 1);
        request.identity = Some(identity.clone());
        if folder {
            request.game.windows_content.layout = ContentLayout::Folder;
        }
        let made = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(made.supporting_folder.is_some(), folder);
        let external = made.supporting_folder.map(|path| request.output_dir.join(path));
        let data = external.as_deref().map(files);
        install(&library, &made.app_path, &identity, "rings");
        let before = root.join(format!("old-{n}"));
        let after = root.join(format!("new-{n}"));
        let old_runtime = unpack(&made.app_path, &before);
        assert_eq!(batch.update(&library, &identity, &mirror), Ok(CoreUpdate::Updated));
        assert_ne!(unpack(&made.app_path, &after), old_runtime);
        let mut expected = files(&before);
        expected.insert("Resources/game-core.dll".into(), newer.clone());
        expected.insert("Resources/Legal/Licenses/genesis_plus_gx.txt".into(), b"updated licence".to_vec());
        let actual = files(&after);
        let differences: Vec<_> = expected.keys().chain(actual.keys())
            .filter(|path| expected.get(*path) != actual.get(*path))
            .map(|path| (path, expected.get(path).map(Vec::len), actual.get(path).map(Vec::len))).collect();
        assert!(differences.is_empty(), "unexpected files after update: {differences:?}");
        assert_eq!(batch.update(&library, &identity, &mirror), Ok(CoreUpdate::Current));
        if n == 0 {
            checks = mirror.0.get();
            assert!(checks > 0);
        }
        assert_eq!(mirror.0.get(), checks);
        assert_eq!(external.as_deref().map(files), data);
        assert_eq!(fs::read(library.data_dir(&identity).join("saves/sonic.srm")).unwrap(), b"rings");
    }
}
