use super::*;
use rominabox_scratch::Scratch;

const LAYOUTS: [Layout; 2] = [Layout::Macos, Layout::Windows];
const SONIC: &str = "03f5379ee2aa7a47a3449acd";
const KNUCKLES: &str = "1b2c3d4e5f60718293a4b5c6";
const GOLD: &str = "cccccccccccccccccccccccc";

fn manifest(identity: &str, title: &str, system: &str, app: &Path) -> Game {
    Game {
        identity: identity.into(),
        title: title.into(),
        system: system.into(),
        console: if system == "megadrive" { "Mega Drive / Genesis" } else { "Game Boy Color" }.into(),
        content: format!("{title} (USA)"),
        app: app.to_string_lossy().into_owned(),
        made_with: "0.3.0".into(),
        player_files: vec!["volume.cfg".into()],
    }
}

/// A game's data folder in `library`, as its launcher leaves it, with a save
/// that says `save`, and its app at `app` when `present`.
fn installed(library: &Library, game: &Game, save: &str, present: bool) -> PathBuf {
    let data = library.data_dir(&game.identity);
    fs::create_dir_all(data.join("saves")).unwrap();
    game_data::write_manifest(&data, game).unwrap();
    fs::write(data.join(format!("saves/{}.srm", game.content)), save).unwrap();
    if present {
        let app = Path::new(&game.app);
        fs::create_dir_all(app.parent().unwrap()).unwrap();
        app_of(library.layout, &game.identity, app);
    }
    data
}

fn save(library: &Library, game: &Game) -> String {
    fs::read_to_string(library.data_dir(&game.identity).join(format!("saves/{}.srm", game.content))).unwrap()
}

/// On each platform's layout, we list the games whose sandbox has our prefix
/// and whose data folder has a manifest, by title, with the icon when there
/// is one and whether the app is still there. We leave out other apps'
/// sandboxes, a sandbox without a manifest, a name that is not an identity
/// and a file.
#[test]
fn the_games_with_a_manifest_in_a_sandbox_of_ours_are_listed() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-list");
        let library = Library::at(root.to_path_buf(), layout);
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("apps/Sonic 3.app"));
        let gold = manifest(GOLD, "Pokemon Gold", "gbc", &root.join("apps/Gold.app"));
        let sonic_data = installed(&library, &sonic, "rings", true);
        fs::write(sonic_data.join("game-icon.png"), b"png").unwrap();
        let gold_data = installed(&library, &gold, "badges", false);
        let sandboxes = library.sandboxes();
        fs::create_dir_all(library.sandbox(KNUCKLES)).unwrap();
        fs::create_dir_all(sandboxes.join("com.apple.TextEdit")).unwrap();
        fs::create_dir_all(sandboxes.join(layout.sandbox_name("NOT-AN-IDENTITY"))).unwrap();
        fs::write(sandboxes.join(layout.sandbox_name("abc")), b"a file").unwrap();

        let games = library.games();

        assert_eq!(
            games,
            [
                InstalledGame {
                    file_name: "Pokemon Gold data.zip".into(),
                    game: gold,
                    icon: None,
                    app_present: false,
                    editable: false,
                    running: false,
                    data: gold_data,
                },
                InstalledGame {
                    game: sonic,
                    icon: Some(sonic_data.join("game-icon.png")),
                    app_present: true,
                    editable: true,
                    running: false,
                    file_name: "Sonic 3 data.zip".into(),
                    data: sonic_data,
                },
            ],
            "{layout:?}"
        );
    }
}

/// On Windows, the folder of a sandbox in Packages has a lower-case name, and
/// we accept the prefix in any case, as in the uninstaller.
#[test]
fn a_windows_sandbox_is_found_whatever_the_case_of_its_prefix() {
    let root = Scratch::dir("rominabox-game-library-case");
    let library = Library::at(root.to_path_buf(), Layout::Windows);
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.exe"));
    let data = library.data_dir(SONIC);
    assert!(data.starts_with(root.join("Packages").join(format!("rominabox.game.{SONIC}"))), "{}", data.display());
    installed(&library, &sonic, "rings", false);
    fs::rename(library.sandbox(SONIC), root.join("Packages").join(format!("ROMinaBox.Game.{SONIC}"))).unwrap();
    assert_eq!(library.games().len(), 1);
}

/// We export the chosen games, or every game, to one zip, and refuse a game
/// that is not here.
#[test]
fn chosen_games_or_every_game_export_to_one_zip() {
    let root = Scratch::dir("rominabox-game-library-export");
    let library = Library::at(root.to_path_buf(), Layout::Macos);
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.app"));
    let gold = manifest(GOLD, "Pokemon Gold", "gbc", &root.join("Gold.app"));
    installed(&library, &sonic, "rings", true);
    installed(&library, &gold, "badges", true);

    let one = root.join("one.zip");
    assert_eq!(library.export(Some(&[SONIC.into()]), &one).unwrap(), [sonic.clone()]);
    assert_eq!(game_data::list(&one).unwrap(), [sonic.clone()]);
    let every = root.join("every.zip");
    assert_eq!(library.export(None, &every).unwrap(), [gold.clone(), sonic.clone()]);
    assert_eq!(game_data::list(&every).unwrap(), [gold, sonic]);

    let error = library.export(Some(&[KNUCKLES.into()]), &root.join("none.zip")).unwrap_err();
    assert_eq!(error, format!("There is no game {KNUCKLES} on this computer."));
    assert!(!root.join("none.zip").exists());
}

/// A backup of another game for the same console goes into the game we
/// choose after the check names its game, and its save takes this game's
/// name. A game that is not here is refused.
#[test]
fn one_backup_goes_into_the_game_chosen() {
    let root = Scratch::dir("rominabox-game-library-import");
    let library = Library::at(root.to_path_buf(), Layout::Macos);
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.app"));
    let knuckles = manifest(KNUCKLES, "Knuckles", "megadrive", &root.join("Knuckles.app"));
    installed(&library, &sonic, "rings", true);
    installed(&library, &knuckles, "emeralds", true);
    let zip = root.join("sonic.zip");
    library.export(Some(&[SONIC.into()]), &zip).unwrap();

    assert_eq!(library.open(&zip).unwrap(), [BackupGame { game: sonic.clone(), here: true }]);
    assert_eq!(library.check(&zip, 0, SONIC), Check::SameGame);
    assert_eq!(library.check(&zip, 0, KNUCKLES), Check::OtherGame(sonic));
    library.import(&zip, 0, KNUCKLES).unwrap();
    assert_eq!(save(&library, &knuckles), "rings");

    let absent = format!("There is no game {GOLD} on this computer.");
    assert_eq!(library.check(&zip, 0, GOLD), Check::Refused(absent.clone()));
    assert_eq!(library.import(&zip, 0, GOLD), Err(absent));
}

/// A bulk backup goes into each game with the same identity here. We report
/// the games that are not here, and refuse one whose data is for another
/// console than the game with its identity here.
#[test]
fn a_bulk_backup_goes_into_every_game_it_contains_that_is_here() {
    let root = Scratch::dir("rominabox-game-library-bulk");
    let elsewhere = Library::at(root.join("elsewhere"), Layout::Macos);
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.app"));
    let knuckles = manifest(KNUCKLES, "Knuckles", "megadrive", &root.join("Knuckles.app"));
    let gold = manifest(GOLD, "Pokemon Gold", "gbc", &root.join("Gold.app"));
    installed(&elsewhere, &sonic, "rings", false);
    installed(&elsewhere, &knuckles, "emeralds", false);
    installed(&elsewhere, &gold, "badges", false);
    let zip = root.join("every.zip");
    elsewhere.export(None, &zip).unwrap();

    let library = Library::at(root.join("here"), Layout::Windows);
    installed(&library, &sonic, "no rings", false);
    let mut gold_here = gold.clone();
    gold_here.system = "megadrive".into();
    gold_here.console = "Mega Drive / Genesis".into();
    installed(&library, &gold_here, "no badges", false);

    let opened = library.open(&zip).unwrap();
    let here: Vec<(&str, bool)> = opened.iter().map(|game| (game.game.identity.as_str(), game.here)).collect();
    assert_eq!(here, [(KNUCKLES, false), (GOLD, true), (SONIC, true)]);

    let report = library.import_all(&zip).unwrap();

    assert_eq!(report.imported, [sonic.clone()]);
    assert_eq!(report.not_here, [knuckles]);
    assert_eq!(report.refused.len(), 1, "{report:?}");
    assert_eq!(report.refused[0].game, gold);
    assert!(report.refused[0].reason.contains("Game Boy Color"), "{}", report.refused[0].reason);
    assert_eq!(save(&library, &sonic), "rings");
    assert_eq!(save(&library, &gold_here), "no badges");
}

/// We remove the sandbox of a game whose app is gone, and on Windows its
/// unpacked copy, and leave every other game alone.
#[test]
fn a_game_whose_app_is_gone_is_removed() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-remove");
        let library = Library::at(root.to_path_buf(), layout);
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.app"));
        let gold = manifest(GOLD, "Pokemon Gold", "gbc", &root.join("Gold.app"));
        installed(&library, &sonic, "rings", false);
        installed(&library, &gold, "badges", false);
        let unpacked = root.join(runtime_folder(SONIC));
        fs::create_dir_all(&unpacked).unwrap();

        library.remove(SONIC).unwrap();

        assert!(!library.sandbox(SONIC).exists(), "{layout:?}");
        assert_eq!(unpacked.exists(), layout == Layout::Macos, "{layout:?}");
        assert_eq!(library.games().len(), 1, "{layout:?}");
        assert_eq!(save(&library, &gold), "badges");
    }
}

/// We refuse to remove a game whose app is still there, a game that is not
/// here, and a game whose sandbox is a link, which we never follow.
#[test]
fn a_game_is_removed_only_when_its_app_is_gone() {
    let root = Scratch::dir("rominabox-game-library-keep");
    let library = Library::at(root.to_path_buf(), Layout::Macos);
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Sonic 3.app"));
    installed(&library, &sonic, "rings", true);

    let error = library.remove(SONIC).unwrap_err();
    assert_eq!(error, format!(
            "\u{201c}Sonic 3\u{201d} is still installed at {}. We only remove the data of games whose app is gone.",
            sonic.app
        ));
    assert_eq!(save(&library, &sonic), "rings");
    assert_eq!(library.remove("../../x").unwrap_err(), "There is no game ../../x on this computer.");

    #[cfg(unix)]
    {
        let gold = manifest(GOLD, "Pokemon Gold", "gbc", &root.join("Gold.app"));
        let real = Library::at(root.join("real"), Layout::Macos);
        installed(&real, &gold, "badges", false);
        fs::create_dir_all(library.sandboxes()).unwrap();
        std::os::unix::fs::symlink(real.sandbox(GOLD), library.sandbox(GOLD)).unwrap();
        let error = library.remove(GOLD).unwrap_err();
        // The manifest behind a link must never enter the library in the first place.
        assert_eq!(error, format!("There is no game {GOLD} on this computer."));
        assert!(library.games().iter().all(|entry| entry.game.identity != GOLD));
        assert!(library.sandbox(GOLD).is_symlink());
        assert_eq!(save(&real, &gold), "badges");
    }
}

/// While a game runs, we refuse to import into it or remove it, and list it
/// as running. In this test, the running game is a copy of the system's
/// sleep inside a Mac app.
#[cfg(target_os = "macos")]
#[test]
fn a_running_game_is_neither_imported_into_nor_removed() {
    let root = Scratch::dir("rominabox-game-library-running");
    let library = Library::at(root.to_path_buf(), Layout::Macos);
    let app = root.join("Sonic 3.app");
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
    installed(&library, &sonic, "rings", true);
    let zip = root.join("sonic.zip");
    library.export(None, &zip).unwrap();
    let program = app.join("Contents/MacOS/sleep");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::copy("/bin/sleep", &program).unwrap();
    let mut child = std::process::Command::new(&program).arg("30").spawn().unwrap();

    let games = library.games();
    let check = library.check(&zip, 0, SONIC);
    let imported = library.import(&zip, 0, SONIC);
    let removed = library.remove(SONIC);
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(games[0].running);
    let refusal = "\u{201c}Sonic 3\u{201d} is open. Quit it, then try again.".to_string();
    assert_eq!(check, Check::Refused(refusal.clone()));
    assert_eq!(imported, Err(refusal.clone()));
    assert_eq!(removed, Err(refusal));
    assert!(!library.games()[0].running);
}

/// The same on Windows, where the running game is a copy of Windows' own
/// ping, pinging the loopback address. We neither reset nor uninstall it
/// either.
#[cfg(windows)]
#[test]
fn a_running_windows_game_is_neither_imported_into_nor_reset_nor_uninstalled() {
    let root = Scratch::dir("rominabox-game-library-running");
    let library = Library::at(root.to_path_buf(), Layout::Windows);
    let program = root.join("Sonic 3.exe");
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &program);
    installed(&library, &sonic, "rings", false);
    let zip = root.join("sonic.zip");
    library.export(None, &zip).unwrap();
    let system = std::env::var("SystemRoot").expect("Windows names its folder");
    fs::copy(Path::new(&system).join("System32/PING.EXE"), &program).unwrap();
    let mut child = std::process::Command::new(&program)
        .args(["-n", "30", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();

    let games = library.games();
    let imported = library.import(&zip, 0, SONIC);
    let reset = library.reset(SONIC);
    let uninstalled = library.uninstall(SONIC);
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(games[0].running);
    let open = Err("\u{201c}Sonic 3\u{201d} is open. Quit it, then try again.".to_string());
    assert_eq!(imported, open);
    assert_eq!(reset, open);
    assert_eq!(uninstalled, open);
    assert_eq!(save(&library, &sonic), "rings");
    assert!(program.is_file());
}

/// An app of the game `identity` at `app`, as we make one for `layout`: on a
/// Mac a bundle with its identifier in its Info.plist, and on Windows one
/// program with the game's runtime folder in its packed index.
fn app_of(layout: Layout, identity: &str, app: &Path) {
    stand_in_app(layout, identity, app).unwrap();
}

/// The path of a game's app for `layout`.
fn app_path(root: &Path, layout: Layout, title: &str) -> PathBuf {
    root.join(match layout {
        Layout::Macos => format!("{title}.app"),
        Layout::Windows => format!("{title}.exe"),
    })
}

/// When we export a game again with another identity to the same place, the
/// data of the old identity still names that app. The app is not the app of
/// the old identity any more, so we list only the new identity as installed.
#[test]
fn an_app_that_now_belongs_to_another_game_is_not_installed_for_the_old_one() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-replaced");
        let library = Library::at(root.to_path_buf(), layout);
        let app = app_path(&root, layout, "Sonic Advance");
        installed(&library, &manifest(SONIC, "Sonic Advance", "gba", &app), "old rings", false);
        installed(&library, &manifest(KNUCKLES, "Sonic Advance", "gba", &app), "rings", false);
        app_of(layout, KNUCKLES, &app);

        let listed: Vec<(String, bool)> =
            library.games().into_iter().map(|game| (game.game.identity, game.app_present)).collect();

        assert!(listed.contains(&(KNUCKLES.to_string(), true)), "{layout:?}: {listed:?}");
        assert!(listed.contains(&(SONIC.to_string(), false)), "{layout:?}: {listed:?}");
    }
}

/// A reset removes a game's saves and settings, and the game stays listed,
/// with its manifest, so that it starts as new.
#[test]
fn a_reset_removes_a_games_data_and_keeps_the_game() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-reset");
        let library = Library::at(root.to_path_buf(), layout);
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app_path(&root, layout, "Sonic 3"));
        let data = installed(&library, &sonic, "rings", false);
        fs::write(data.join("volume.cfg"), "audio_volume = \"0.0\"").unwrap();

        library.reset(SONIC).unwrap();

        assert!(!data.join(format!("saves/{}.srm", sonic.content)).exists(), "{layout:?}");
        assert!(!data.join("volume.cfg").exists(), "{layout:?}");
        assert_eq!(library.games().len(), 1, "{layout:?}");
    }
}

/// An uninstall deletes the game's app, then its sandbox and data, and on
/// Windows its unpacked copy, as for a game whose app is gone.
#[test]
fn an_uninstall_deletes_the_games_app_and_everything_stored_for_it() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-uninstall");
        let library = Library::at(root.to_path_buf(), layout);
        let app = app_path(&root, layout, "Sonic 3");
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
        installed(&library, &sonic, "rings", false);
        app_of(layout, SONIC, &app);
        let unpacked = root.join(runtime_folder(SONIC));
        fs::create_dir_all(&unpacked).unwrap();

        library.uninstall(SONIC).unwrap();

        assert!(!app.exists(), "{layout:?}: the app is still there");
        assert!(!library.sandbox(SONIC).exists(), "{layout:?}");
        assert_eq!(unpacked.exists(), layout == Layout::Macos, "{layout:?}");
        assert!(library.games().is_empty(), "{layout:?}");
    }
}

/// Play opens the game's own app, also while the game is open, and nothing
/// else: not another game's app, not another file, and not an app that is
/// gone.
#[test]
fn play_opens_only_the_games_own_app() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-play");
        let library = Library::at(root.to_path_buf(), layout);
        let app = app_path(&root, layout, "Sonic 3");
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
        installed(&library, &sonic, "rings", false);
        app_of(layout, SONIC, &app);
        assert_eq!(library.app_to_play(SONIC), Ok(app.clone()), "{layout:?}");

        let other = root.join("Knuckles.app-or-exe");
        app_of(layout, KNUCKLES, &other);
        let pointed = manifest(SONIC, "Sonic 3", "megadrive", &other);
        game_data::write_manifest(&library.data_dir(SONIC), &pointed).unwrap();
        assert_eq!(
            library.app_to_play(SONIC),
            Err(format!("{} is not the app of \u{201c}Sonic 3\u{201d}, so we did not open it.", pointed.app)),
            "{layout:?}"
        );

        let gone = manifest(SONIC, "Sonic 3", "megadrive", &root.join("Gone.exe"));
        game_data::write_manifest(&library.data_dir(SONIC), &gone).unwrap();
        assert!(library.app_to_play(SONIC).is_err(), "{layout:?}");
    }
}

/// A game can write its own manifest, which contains the path to its app.
/// We delete nothing at that path unless it is this game's app: not another
/// file, and not another game's app.
#[test]
fn an_uninstall_deletes_only_the_games_own_app() {
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-game-library-uninstall-other");
        let library = Library::at(root.to_path_buf(), layout);
        let app = app_path(&root, layout, "Sonic 3");
        let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
        installed(&library, &sonic, "rings", false);

        app_of(layout, KNUCKLES, &app);
        let error = library.uninstall(SONIC).unwrap_err();
        assert_eq!(
            error,
            format!("\u{201c}Sonic 3\u{201d} is not installed at {} any more. Remove its data instead.", sonic.app)
        );
        assert!(app.exists(), "{layout:?}: another game's app was deleted");
        assert_eq!(save(&library, &sonic), "rings");

        let other = root.join("notes.txt");
        fs::write(&other, "keep me").unwrap();
        let pointed = manifest(SONIC, "Sonic 3", "megadrive", &other);
        game_data::write_manifest(&library.data_dir(SONIC), &pointed).unwrap();
        assert!(library.uninstall(SONIC).is_err(), "{layout:?}");
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep me");
        assert_eq!(save(&library, &sonic), "rings");
    }
}

/// A Windows game for the console `system`, packed as an export packs it, at
/// `app`, with `core` as its core and the old text of its core's licence.
fn packed_windows_game(root: &Path, identity: &str, system: &str, app: &Path, core: &[u8]) {
    let preferred = crate::systems::find(system).unwrap().preferred_core().unwrap();
    let laid_out = root.join(format!("laid-out-{identity}"));
    let resources = laid_out.join("Resources");
    fs::create_dir_all(resources.join("Legal/Licenses")).unwrap();
    fs::write(
        resources.join("game.json"),
        serde_json::json!({
            "identity": identity,
            "system": system,
            "core": "game-core.dll",
            "coreSource": preferred.artifact_for(crate::target::Target::WindowsX86_64).unwrap(),
        })
        .to_string(),
    )
    .unwrap();
    fs::write(resources.join("game-core.dll"), core).unwrap();
    fs::write(resources.join("Legal/Licenses").join(&preferred.license_file), "the old licence").unwrap();
    let launcher = laid_out.join(app.file_name().unwrap());
    fs::write(&launcher, b"MZ the launcher").unwrap();
    crate::packaging::pack_windows_game(
        &laid_out,
        &launcher,
        &runtime_folder(identity),
        app,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
}

/// The file `path` of the Windows game at `app`.
fn packed_file(root: &Path, app: &Path, path: &str) -> Vec<u8> {
    let into = root.join(format!("read-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir_all(&into).unwrap();
    crate::packaging::unpack_windows_game(app, &into).unwrap();
    fs::read(into.join(path)).unwrap()
}

/// We put a newer core into an installed Windows game, with its licence
/// text, and keep everything else: the rest of the game, its identity and
/// its saves. With the same core, we change nothing.
#[test]
fn a_newer_core_goes_into_a_windows_game_and_its_saves_stay() {
    let root = Scratch::dir("rominabox-game-library-core-update");
    let library = Library::at(root.join("data"), Layout::Windows);
    let app = root.join("Sonic 3.exe");
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
    installed(&library, &sonic, "rings", false);
    let old_core = crate::portable_executable::image_importing(&["KERNEL32.dll"]);
    packed_windows_game(&root, SONIC, "megadrive", &app, &old_core);
    let kit = root.join("kit");
    let cache = root.join("cache");
    let licence = &crate::systems::find("megadrive").unwrap().preferred_core().unwrap().license_file;
    fs::create_dir_all(cache.join("licenses")).unwrap();
    fs::write(cache.join("licenses").join(licence), "the new licence").unwrap();
    let newest = root.join("newest.dll");
    fs::write(&newest, crate::portable_executable::image_importing(&["KERNEL32.dll", "USER32.dll"])).unwrap();
    let newest_core = |_: &_, _: &[_]| Ok(vec![(crate::target::Target::WindowsX86_64, newest.clone())]);

    let updated = library.change_core(SONIC, &kit, &cache, newest_core);

    assert_eq!(updated, Ok(CoreUpdate::Updated));
    assert_eq!(packed_file(&root, &app, "Resources/game-core.dll"), fs::read(&newest).unwrap());
    assert_eq!(packed_file(&root, &app, &format!("Resources/Legal/Licenses/{licence}")), b"the new licence");
    assert_eq!(packed_file(&root, &app, "Sonic 3.exe"), b"MZ the launcher");
    assert!(library.layout.is_app_of(&app, SONIC), "the game keeps its identity");
    assert_eq!(save(&library, &sonic), "rings");

    let before = fs::read(&app).unwrap();
    assert_eq!(library.change_core(SONIC, &kit, &cache, newest_core), Ok(CoreUpdate::Current));
    assert_eq!(fs::read(&app).unwrap(), before, "the same core changed the game");
    let left: Vec<_> = fs::read_dir(&root).unwrap().filter_map(|entry| entry.ok()).map(|entry| entry.file_name()).collect();
    assert!(!left.iter().any(|name| name.to_string_lossy().starts_with(".rominabox-update-")), "{left:?}");
}

/// We refuse a core that needs a library Windows does not have, and the game
/// stays as it was.
#[test]
fn a_core_windows_cannot_load_is_refused_and_the_game_stays() {
    let root = Scratch::dir("rominabox-game-library-core-refused");
    let library = Library::at(root.join("data"), Layout::Windows);
    let app = root.join("Sonic 3.exe");
    let sonic = manifest(SONIC, "Sonic 3", "megadrive", &app);
    installed(&library, &sonic, "rings", false);
    packed_windows_game(&root, SONIC, "megadrive", &app, &crate::portable_executable::image_importing(&["KERNEL32.dll"]));
    let before = fs::read(&app).unwrap();
    let newest = root.join("newest.dll");
    fs::write(&newest, crate::portable_executable::image_importing(&["KERNEL32.dll", "SDL2.dll"])).unwrap();

    let refused = library.change_core(SONIC, &root, &root, |_, _| Ok(vec![(crate::target::Target::WindowsX86_64, newest.clone())]));

    assert!(refused.as_ref().is_err_and(|message| message.contains("which Windows does not include")), "{refused:?}");
    assert_eq!(fs::read(&app).unwrap(), before);
    assert_eq!(save(&library, &sonic), "rings");
}

#[test]
fn edit_installed_game_and_restore_its_settings_from_a_backup() {
    use crate::enhancements::Setting;
    for layout in LAYOUTS {
        let root = Scratch::dir("rominabox-edit-options");
        let library = Library::at(root.to_path_buf(), layout);
        let game = manifest(SONIC, "Test game", "ps2", &app_path(&root, layout, "Game"));
        let data = installed(&library, &game, "before", true);
        let file = data.join("config/PCEE2/PCEE2.opt");
        let original = data.join("applied/config/PCEE2/PCEE2.opt");
        for path in [&file, &original] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                path,
                "# keep this\nunrelated = \"A\"\npcsx2_upscale_multiplier = \"6\"\n",
            )
            .unwrap();
        }
        let ini = data.join("config/ROM-in-a-Box/ini.cfg");
        for path in [&ini, &data.join("applied/config/ROM-in-a-Box/ini.cfg")] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "EmuCore/EnableGameFixes = \"true\"\n").unwrap();
        }
        let doc = library.game_settings(SONIC).unwrap();
        assert_eq!(doc.choices[&Setting::GameFixes], "true");
        assert_eq!(doc.choices[&Setting::Resolution], "6");
        let mut choices = doc.choices.clone();
        choices.insert(Setting::Resolution, "3".into());
        choices.insert(Setting::GameFixes, "false".into());
        library
            .save_game_settings(SONIC, &doc.revision, choices)
            .unwrap();
        assert!(library
            .save_game_settings(SONIC, &doc.revision, doc.choices)
            .is_err());
        let next = library.game_settings(SONIC).unwrap();
        assert_eq!(next.choices[&Setting::Resolution], "3");
        assert_eq!(next.choices[&Setting::GameFixes], "false");
        let request = data.join("edit.ribsettings");
        let token = "0123456789abcdef0123456789abcdef";
        fs::write(&request, format!("1\n{token}\n")).unwrap();
        let session = library.editor_session(&request).unwrap();
        let activity = session.hold_window().unwrap();
        assert!(session.hold_window().is_err());
        let observer = fs::File::open(data.join("edit-active")).unwrap();
        assert!(matches!(
            observer.try_lock_shared(),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(activity);
        observer.try_lock_shared().unwrap();
        drop(observer);
        assert_eq!(session.game.game.identity, SONIC);
        assert!(library
            .reply_to_editor(KNUCKLES, token, &session.settings.revision, None)
            .is_err());
        library
            .reply_to_editor(
                SONIC,
                token,
                &session.settings.revision,
                Some(session.settings.defaults),
            )
            .unwrap();
        let reply = fs::read_to_string(data.join("edit-reply.cfg")).unwrap();
        assert!(reply.contains("pcsx2_upscale_multiplier = \"6\""));
        assert!(!reply.contains("unrelated"));
        assert!(reply.contains("EmuCore/EnableGameFixes = \"true\""));
        fs::remove_file(&request).unwrap();
        assert!(library
            .reply_to_editor(SONIC, token, &session.settings.revision, None)
            .is_err());
        assert_eq!(
            library.game_settings(SONIC).unwrap().choices[&Setting::Resolution],
            "3"
        );
        assert_eq!(next.defaults[&Setting::Resolution], "6");
        assert!(fs::read_to_string(&file)
            .unwrap()
            .starts_with("# keep this\nunrelated = \"A\"\n"));
        let zip = root.join("backup.zip");
        library.export(None, &zip).unwrap();
        library
            .save_game_settings(SONIC, &next.revision, next.defaults)
            .unwrap();
        assert_eq!(
            library.game_settings(SONIC).unwrap().choices[&Setting::Resolution],
            "6"
        );
        library.import_all(&zip).unwrap();
        let restored = library.game_settings(SONIC).unwrap();
        assert_eq!(restored.choices[&Setting::Resolution], "3");
        assert_eq!(save(&library, &game), "before");
        let mut invalid = restored.choices;
        invalid.insert(Setting::Resolution, "42".into());
        assert!(library
            .save_game_settings(SONIC, &restored.revision, invalid)
            .is_err());
        assert_eq!(
            library.game_settings(SONIC).unwrap().revision,
            restored.revision
        );
    }
}

/// Use another process so an unexpected exit cannot run Rust destructors.
#[test]
fn closing_the_editor_process_releases_only_its_game() {
    const CHILD: &str = "RIB_TEST_EDITOR_ROOT";
    if let Some(dir) = std::env::var_os(CHILD) {
        let library = Library::at(PathBuf::from(dir), Layout::of_host().unwrap());
        let session = library
            .editor_session(&library.data_dir(SONIC).join("edit.ribsettings"))
            .unwrap();
        let _window = session.hold_window().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(30));
        return;
    }
    let Some(layout) = Layout::of_host() else {
        return;
    };
    let root = Scratch::dir("rominabox-editor-exit");
    let library = Library::at(root.to_path_buf(), layout);
    let game = manifest(SONIC, "Test", "ps2", &app_path(&root, layout, "Test"));
    let data = installed(&library, &game, "saved", true);
    let token = "1234567890abcdef1234567890abcdef";
    fs::write(data.join("edit.ribsettings"), format!("1\n{token}\n")).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .env(CHILD, root.as_os_str())
        .args([
            "--exact",
            "game_library::tests::closing_the_editor_process_releases_only_its_game",
        ])
        .spawn()
        .unwrap();
    let marker = data.join("edit-active");
    for _ in 0..500 {
        if marker.exists() || child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let observer = fs::File::open(&marker);
    let locked = observer
        .as_ref()
        .is_ok_and(|f| matches!(f.try_lock_shared(), Err(fs::TryLockError::WouldBlock)));
    let _ = child.kill();
    let result = child.wait().unwrap();
    assert!(
        locked && !result.success(),
        "the editor was active before termination"
    );
    observer.unwrap().try_lock_shared().unwrap();
    assert!(!data.join("edit-reply.cfg").exists());
    assert_eq!(save(&library, &game), "saved");
}
