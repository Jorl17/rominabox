//! Updates of a Mac game. The player in the stand-in kit is a program that
//! does nothing, and each core is a small library from `cc` in the core
//! cache. We use no network: we answer downloads from no server, and the
//! cache holds the newest core.

use super::export_fixture::{export_request, mac_library};
use super::{files, install, workspace};
use rominabox_engine::cores::{Response, Transport, Version};
use rominabox_engine::game_library::{CoreUpdate, Layout, Library};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

const CORE: &str = "genesis_plus_gx_libretro.dylib";
const LICENCE: &str = "genesis_plus_gx.txt";

/// A network with no server.
struct Offline;

impl Transport for Offline {
    fn get(&self, _url: &str) -> Result<Response, ()> {
        Err(())
    }

    fn head(&self, _url: &str) -> Result<Version, ()> {
        Err(())
    }
}

/// The builder's core cache for this Mac.
fn cache(root: &Path) -> PathBuf {
    root.join("core-cache").join(rominabox_engine::target::Target::host().unwrap().key())
}

/// Put in the cache a Mega Drive core whose code contains `mark`, linked
/// with `flags`, and the licence text `licence`.
fn cache_core(root: &Path, mark: &str, flags: &[&str], licence: &str) {
    let cache = cache(root);
    let source = format!("const char *mark = \"{mark}\";\nunsigned retro_api_version(void) {{ return 1; }}\n");
    mac_library(&cache.join("cores").join(CORE), &source, flags);
    fs::create_dir_all(cache.join("licenses")).unwrap();
    fs::write(cache.join("licenses").join(LICENCE), licence).unwrap();
}

/// A Mac game exported with the core in the cache, installed in a library
/// with a save, and its identity.
fn installed_game(root: &Path) -> (Library, PathBuf, String, PathBuf) {
    let mut request = export_request(root);
    fs::remove_file(request.runtime_kit.join("cores").join(CORE)).unwrap();
    cache_core(root, "the first core", &[], "the old licence");
    request.core_cache = Some(cache(root));
    let made =
        rominabox_engine::packaging::export_game_fetching(&request, &AtomicBool::new(false), |_| {}, &Offline).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(made.app_path.join("Contents/Resources/game.json")).unwrap()).unwrap();
    let identity = manifest["identity"].as_str().unwrap().to_string();
    let library = Library::at(root.join("data"), Layout::Macos);
    install(&library, &made.app_path, &identity, "rings");
    (library, made.app_path, identity, request.runtime_kit)
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
}

/// What `codesign` says of the app, which is empty when its signature holds.
fn signature_problems(app: &Path) -> String {
    let output = Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(app).output().unwrap();
    if output.status.success() {
        String::new()
    } else {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

fn left_work(app: &Path) -> Vec<String> {
    fs::read_dir(app.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".rominabox-update-"))
        .collect()
}

/// A Mac game built again from its recipe with the same kit is the same app,
/// file for file, and its saves stay.
#[test]
fn a_mac_game_built_again_from_its_recipe_is_the_same_game() {
    let root = workspace();
    let (library, app, identity, kit) = installed_game(&root);
    let before = files(&app);

    library.update_engine(&identity, &kit).unwrap();

    let after = files(&app);
    let differing: Vec<_> =
        before.keys().chain(after.keys()).filter(|path| before.get(*path) != after.get(*path)).collect();
    assert!(differing.is_empty(), "the game built again differs in {differing:?}");
    assert_eq!(signature_problems(&app), "");
    assert_eq!(fs::read_to_string(library.data_dir(&identity).join("saves/sonic.srm")).unwrap(), "rings");
    assert_eq!(left_work(&app), Vec::<String>::new());
}

/// We put a newer core into a Mac game, with its licence text, and sign the
/// app again, so that macOS still accepts it. Its identity and saves stay.
/// With the same core, we change nothing.
#[test]
fn a_newer_core_goes_into_a_mac_game_and_its_saves_stay() {
    let root = workspace();
    let (library, app, identity, kit) = installed_game(&root);
    let core = app.join("Contents/Resources/game-core.dylib");
    assert!(contains(&fs::read(&core).unwrap(), "the first core"));
    cache_core(&root, "the newest core", &[], "the new licence");

    assert_eq!(library.update_core(&identity, &kit, &cache(&root), &Offline), Ok(CoreUpdate::Updated));

    assert!(contains(&fs::read(&core).unwrap(), "the newest core"));
    assert_eq!(
        fs::read_to_string(app.join("Contents/Resources/Legal/Licenses").join(LICENCE)).unwrap(),
        "the new licence"
    );
    assert_eq!(signature_problems(&app), "");
    assert!(library.games().iter().any(|game| game.game.identity == identity && game.app_present));
    assert_eq!(fs::read_to_string(library.data_dir(&identity).join("saves/sonic.srm")).unwrap(), "rings");

    let before = files(&app);
    assert_eq!(library.update_core(&identity, &kit, &cache(&root), &Offline), Ok(CoreUpdate::Current));
    assert!(files(&app) == before, "the same core changed the game");
    assert_eq!(left_work(&app), Vec::<String>::new());
}

/// We refuse a core that needs a library the game does not contain, and the
/// game stays as it was.
#[test]
fn a_core_that_needs_a_missing_library_is_refused_and_the_game_stays() {
    let root = workspace();
    let (library, app, identity, kit) = installed_game(&root);
    let before = files(&app);
    let extra = root.join("extra/libextra.dylib");
    mac_library(&extra, "void extra(void) {}\n", &[]);
    let folder = format!("-L{}", extra.parent().unwrap().display());
    cache_core(&root, "a core with a library", &[&folder, "-lextra"], "the new licence");

    let refused = library.update_core(&identity, &kit, &cache(&root), &Offline);

    assert!(
        refused.as_ref().is_err_and(|message| message.contains("libextra.dylib, which this game does not include")),
        "{refused:?}"
    );
    assert!(files(&app) == before, "a refused core changed the game");
    assert_eq!(left_work(&app), Vec::<String>::new());
}

#[cfg(target_arch = "aarch64")]
#[test]
fn the_cli_uses_the_developer_core_source_for_the_builder_cache() {
    let root = workspace();
    let cache = cache(&root);
    let output = Command::new(env!("CARGO_BIN_EXE_rominabox-cli"))
        .arg("places")
        .env("ROMINABOX_CORE_SOURCE", &cache)
        .env("ROMINABOX_OFFLINE", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let places: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(places["result"]["coreCache"], serde_json::json!(cache));
}

#[cfg(target_arch = "aarch64")]
#[test]
fn a_local_build_needs_the_core_and_its_notices_on_export_and_update() {
    use rominabox_engine::packaging::export_game_fetching;

    struct NoNetwork;
    impl Transport for NoNetwork {
        fn head(&self, url: &str) -> Result<Version, ()> {
            panic!("unexpected update check at {url}")
        }
        fn get(&self, url: &str) -> Result<Response, ()> {
            panic!("unexpected download from {url}")
        }
    }

    let root = workspace();
    let mut request = export_request(&root);
    let cache = cache(&root);
    request.core_cache = Some(cache.clone());
    request.game.system = "ps2".into();
    request.game.rom = root.join("Disc.iso");
    fs::write(&request.game.rom, b"BOOT2 = cdrom0:\\SLUS_250.12;1").unwrap();
    let bios = root.join("Console.bin");
    let mut bytes = vec![0; 4 << 20];
    bytes[256..261].copy_from_slice(b"RESET");
    bytes[268] = 16;
    bytes[272..278].copy_from_slice(b"ROMVER");
    bytes[284] = 14;
    bytes[16..30].copy_from_slice(b"0100AC20000101");
    fs::write(&bios, bytes).unwrap();
    request.game.firmware.push(bios);
    let export = || export_game_fetching(&request, &AtomicBool::new(false), |_| {}, &NoNetwork);
    struct Unavailable;
    impl Transport for Unavailable {
        fn head(&self, url: &str) -> Result<Version, ()> {
            panic!("unexpected update check at {url}")
        }
        fn get(&self, url: &str) -> Result<Response, ()> {
            assert!(url.starts_with("https://github.com/Jorl17/pcee2-libretro/releases/download/pcee2-"), "{url}");
            assert!(url.ends_with("/pcee2-macos-arm64.zip"));
            Err(())
        }
    }
    let missing = export_game_fetching(&request, &AtomicBool::new(false), |_| {}, &Unavailable).unwrap_err().message;
    assert!(missing.contains("could not be downloaded"), "{missing}");

    let binary = cache.join("cores/pcee2_libretro.dylib");
    let licence = cache.join("licenses/pcee2.txt");
    mac_library(&binary, "unsigned retro_api_version(void) { return 1; }", &[]);
    fs::write(request.runtime_kit.join("licenses/pcee2.txt"), "unrelated text").unwrap();
    let missing = export().unwrap_err().message;
    assert!(missing.contains("pcee2.txt"), "{missing}");
    fs::create_dir_all(licence.parent().unwrap()).unwrap();
    fs::write(&licence, "first build").unwrap();
    let app = export().unwrap().app_path;
    let resources = app.join("Contents/Resources");
    let notice = resources.join("Legal/Licenses/pcee2.txt");
    assert_eq!(fs::read_to_string(&notice).unwrap(), "first build");

    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(resources.join("game.json")).unwrap()).unwrap();
    let identity = manifest["identity"].as_str().unwrap();
    let library = Library::at(root.join("data"), Layout::Macos);
    install(&library, &app, identity, "saved");
    let update = || library.update_core(identity, &request.runtime_kit, &cache, &NoNetwork);
    assert_eq!(update(), Ok(CoreUpdate::Current));
    mac_library(&binary, "unsigned retro_api_version(void) { return 2; }", &[]);
    fs::write(&licence, "").unwrap();
    let before = files(&app);
    let refused = update().unwrap_err();
    assert!(refused.contains("pcee2.txt"), "{refused}");
    assert!(files(&app) == before);
    fs::write(&licence, "second build").unwrap();
    assert_eq!(update(), Ok(CoreUpdate::Updated));
    assert_eq!(fs::read_to_string(&notice).unwrap(), "second build");
    assert_eq!(signature_problems(&app), "");
    let installed = fs::read(resources.join("game-core.dylib")).unwrap();
    fs::remove_file(&binary).unwrap();
    library.update_engine(identity, &request.runtime_kit).unwrap();
    assert_eq!(fs::read(resources.join("game-core.dylib")).unwrap(), installed);
    assert_eq!(fs::read_to_string(&notice).unwrap(), "second build");
}

#[test]
fn core_updates_check_each_source_once_before_copying_apps() {
    use std::cell::RefCell;
    struct Mirror {
        parent: PathBuf,
        checks: RefCell<Vec<String>>,
        staged: RefCell<Vec<String>>,
    }
    impl Transport for Mirror {
        fn head(&self, url: &str) -> Result<Version, ()> {
            self.checks.borrow_mut().push(url.to_owned());
            for folder in left_work(&self.parent) {
                for file in fs::read_dir(self.parent.parent().unwrap().join(folder)).unwrap().flatten() {
                    if file.path().extension().is_some_and(|ext| ext == "app") {
                        self.staged.borrow_mut().push(file.file_name().to_string_lossy().into_owned());
                    }
                }
            }
            Err(())
        }

        fn get(&self, _url: &str) -> Result<Response, ()> { Err(()) }
    }

    let root = workspace();
    let (library, app, identity, kit) = installed_game(&root);
    let mirror = Mirror { parent: app.clone(), checks: Default::default(), staged: Default::default() };
    let mut batch = rominabox_engine::game_library::CoreUpdates::new(&kit, &cache(&root));
    // Export both games with the exact same library. Recompiling the fixture
    // under another path produces a different Mach-O install name.
    let mut other = super::export_request_from(&root, kit.clone());
    other.game.title = "Another game".into();
    let other_identity = "1b2c3d4e5f60718293a4b5c6";
    other.identity = Some(other_identity.into());
    other.core_cache = Some(cache(&root));
    let made = rominabox_engine::packaging::export_game_fetching(
        &other, &AtomicBool::new(false), |_| {}, &Offline,
    ).unwrap();
    install(&library, &made.app_path, other_identity, "second save");
    assert_eq!(batch.update(&library, &identity, &mirror), Ok(CoreUpdate::Current));
    let first = mirror.checks.borrow().len();
    assert!(first > 0);
    assert_eq!(batch.update(&library, other_identity, &mirror), Ok(CoreUpdate::Current));
    assert_eq!((mirror.staged.borrow().len(), mirror.checks.borrow().len()), (0, first),
        "no .app staging before comparison, and one lookup per source in the batch");
    assert!(left_work(&app).is_empty());
    assert_eq!(library.update_core(&identity, &kit, &cache(&root), &mirror), Ok(CoreUpdate::Current));
    assert_eq!(mirror.checks.borrow().len(), first * 2, "a new operation checks again");
}
