//! Headless JSON-lines interface to the engine behind the desktop app.

use rominabox_engine::{
    builder, controls, cores, game::Game, menu, hotkeys::{self, Hotkeys}, metadata, packaging,
    projects, shaders, systems, themes, traveling,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InspectRequest {
    rom: PathBuf,
    /// The builder's lookup cache when absent.
    #[serde(default)]
    cache: Option<PathBuf>,
    #[serde(default = "builder::unstated::online")]
    online: bool,
    #[serde(default)]
    system: Option<String>,
    /// The files the author left out and added, a patch among them.
    #[serde(default)]
    files: rominabox_engine::content::GameFiles,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FreezeRequest {
    source: PathBuf,
    destination: PathBuf,
}

#[derive(Deserialize)]
struct ControlsRequest {
    system: String,
    #[serde(default)]
    profile: Option<String>,
}

fn main() {
    if let Err(error) = run() {
        println!("{}", json!({ "type": "error", "message": error }));
        std::process::exit(1);
    }
}

/// Print what we show in the builder's details step for `game`, before we
/// export or save it. That is the lookup, when there was one, the files that go
/// with the game, and for a console that takes a BIOS, the assessment of the
/// files given. We print no content line for a set of files we refuse in
/// export, and refuse it with its own error in the export or save that follows.
fn print_details(game: &Game, identified: Option<&metadata::Inspection>) {
    if let Some(found) = identified {
        println!("{}", json!({ "type": "identified", "identified": found }));
    }
    if let Ok(content) = traveling::files_with(&game.rom, Some(&game.system), &game.files) {
        println!("{}", json!({ "type": "content", "content": content }));
    }
    if let Some(system) = systems::find(&game.system).filter(|system| !system.firmware.is_empty()) {
        let assessment = systems::assess_firmware(system, &game.firmware);
        println!("{}", json!({ "type": "firmware", "firmware": assessment }));
    }
}

/// The commands of the builder's Game data section. In each request, `root`
/// may be the folder below which we look for games' sandboxes, laid out as on
/// this machine. Without it, we look in the home folder on a Mac and in
/// %LOCALAPPDATA% on Windows.
fn game_data(command: &str, input: &str) -> Result<Value, String> {
    use rominabox_engine::game_library::{Layout, Library};
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Request {
        root: Option<PathBuf>,
        zip: Option<PathBuf>,
        identity: Option<String>,
        identities: Option<Vec<String>>,
        #[serde(default)]
        which: usize,
    }
    let request: Request =
        serde_json::from_str(input).map_err(|error| format!("invalid {command} request: {error}"))?;
    let library = match request.root {
        Some(root) => Library::at(root, Layout::of_host().ok_or("Games do not run on this platform.")?),
        None => Library::here()?,
    };
    let zip = || request.zip.clone().ok_or(format!("a {command} request names its zip"));
    let identity = || request.identity.clone().ok_or(format!("a {command} request names the game's identity"));
    let value = |result| serde_json::to_value(result).map_err(|error| error.to_string());
    match command {
        "games" => value(json!({ "games": library.games() })),
        "game-data-export" => value(json!({ "games": library.export(request.identities.as_deref(), &zip()?)? })),
        "game-data-open" => value(json!({ "games": library.open(&zip()?)? })),
        "game-data-check" => value(json!(library.check(&zip()?, request.which, &identity()?))),
        "game-data-import" => {
            library.import(&zip()?, request.which, &identity()?)?;
            value(json!({ "imported": identity()? }))
        }
        "game-data-import-all" => value(json!(library.import_all(&zip()?)?)),
        "game-data-remove" => {
            library.remove(&identity()?)?;
            value(json!({ "removed": identity()? }))
        }
        "game-data-reset" => {
            library.reset(&identity()?)?;
            value(json!({ "reset": identity()? }))
        }
        "game-uninstall" => {
            library.uninstall(&identity()?)?;
            value(json!({ "uninstalled": identity()? }))
        }
        "game-play" => {
            library.play(&identity()?)?;
            value(json!({ "opened": identity()? }))
        }
        "game-update-core" => {
            let kit = builder::runtime_kit().ok_or("We found no runtime kit.")?;
            let places = builder::Places::of(builder::identifier());
            value(json!({ "core": builder::update_core(&library, &identity()?, &kit, &places)? }))
        }
        "game-update-engine" => {
            let kit = builder::runtime_kit().ok_or("We found no runtime kit.")?;
            library.update_engine(&identity()?, &kit)?;
            value(json!({ "updated": identity()? }))
        }
        _ => Err(format!("unknown command: {command}")),
    }
}

fn read_request() -> Result<String, String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("could not read stdin: {error}"))?;
    Ok(input)
}

fn run() -> Result<(), String> {
    let command = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "--help".to_string());
    if command == "--help" || command == "-h" {
        println!("ROM-in-a-Box native authoring CLI\n\nUsage: rominabox-cli <inspect|content|systems|controls|stage-controls|preview|export|firmware|enhancements|expected-folder|split-drop|import-settings|recommended-filters|hotkey-defaults|hotkeys-check|project-save|project-open|volume-markup|design-screens|shaders|shaders-check|designs|defaults|places|cores|schemas|games|game-data-export|game-data-open|game-data-check|game-data-import|game-data-import-all|game-data-remove|game-data-reset|game-uninstall|game-play|game-update-core|game-update-engine|freeze-macos-executable>\n       rominabox-cli export GAME [FOLDER]\n\nA command that takes a request reads one JSON object from stdin through EOF. Progress and results are JSON Lines on stdout.\ncontent names every file export will copy for a dropped path.\nexport makes the game that dropping GAME into the builder makes, in FOLDER or the builder's; a request on stdin can say more, and whatever it leaves out is the builder's. Before it starts it prints what the builder's details step shows: the lookup, the files that travel with the game and the BIOS assessment.\nproject-save completes its game as export does.\nexport and project-save accept includeAchievements (default true); player authentication is per game.\nexpected-folder estimates whether a Windows export needs a Data folder.\nsplit-drop separates HD texture packs, firmware and patch files from the game.\nimport-settings previews the compatible values from a file, an installation or typed edits.\nenhancements lists the options for this game and checks an optional HD texture pack.\nshaders prints the catalog. shaders-check reads a selection on stdin. recommended-filters: the filters we recommend for a game.\ndesigns lists the menu designs, palettes and sound packs. defaults prints the settings a request leaves out, places the folders and platform it leaves to the builder.\npreview draws the builder's menu preview; hotkey-defaults prints the hotkeys a game for a console starts with; hotkeys-check checks hotkeys as export does.\ncores fetches the download list for one target into cache.\ngames lists the games on this computer; the game-data commands export their data to a zip, read a zip, check and import one backup into one game, import a bulk backup into every game it contains, remove the data of a game whose app is gone, and reset a game's data; game-uninstall deletes a game's app and its data; game-play opens a game; game-update-core brings a game's core to the newest nightly; game-update-engine builds a game again from its recipe with this kit.\nfreeze-macos-executable is a developer-only macOS runtime-kit preparation command.");
        return Ok(());
    }
    if command == "schemas" {
        let targets = rominabox_engine::target::Target::ALL.map(|target| target.key()).join(" | ");
        let custom_shader = json!({ "name?": "what the game's list calls it; without one, the file's name without its shader extension", "path": "path" });
        let hotkey_ids = format!(
            "<{}>",
            rominabox_engine::hotkeys::Hotkey::all().map(|hotkey| hotkey.id()).collect::<Vec<_>>().join("|")
        );
        // A game's fields, as the declaration of a game names them: rom, and
        // every setting a request may leave out.
        let game = serde_json::to_value(rominabox_engine::game::Game::new(
            "",
            "",
            "",
            rominabox_engine::packaging::ExportTarget::Macos,
        ))
        .map_err(|error| error.to_string())?;
        let game_request = |more: &[&str]| -> Vec<String> {
            let settings = game.as_object().into_iter().flatten().map(|(field, _)| field.as_str());
            std::iter::once("rom".to_string())
                .chain(settings.filter(|field| *field != "rom").chain(more.iter().copied()).map(|field| format!("{field}?")))
                .collect()
        };
        println!(
            "{}",
            json!({
                "inspect": { "request": ["rom", "cache?", "online?", "system?"], "cache": "where lookups are cached; defaults to the builder's", "result": "Inspection" },
                "content": { "request": ["rom", "system?"], "result": { "entry": "the game file collect ran on", "files": ["relative names, entry first, then whatever rides with it"] } },
                "systems": { "request": ["runtimeKit?"], "result": "System declarations and optional available system IDs" },
                "controls": { "request": ["system", "profile?"], "result": "Controller profile, console labels, stable IDs and default keys; variants lists the profiles the console offers, whose id an export names as controls.profile" },
                "preview": { "request": ["outputDir", "theme?", "palette?", "background?", "tintBackground?", "design?", "assets?", "renderer?", "width?", "height?", "rendered?"], "omitted": "the builder's Menu step preview: theme's design (else the builder's) from the runtime kit, the builder's palette, the kit's controller artwork, the builder's renderer, 960 by 600", "design": "a design's folder, for one the kit does not carry", "rendered": "a folder of pictures rendered before, each under its name. We take the picture from there when the folder contains it", "result": { "imagePath": "path", "name": "the picture's name among pictures rendered before, a digest of the composed menu and the size" } },
                "export": { "request": game_request(&["outputDir", "replace", "runtimeKit", "core", "coreCache", "accountsFolder", "online", "metadataCache"]), "arguments": "export GAME [FOLDER] is the request {rom: GAME, outputDir: FOLDER} and reads nothing from stdin", "omitted": "what a request leaves out is what dropping rom into the builder gives: without title or system the game is identified as inspect does, which fills in the title, system and icon it leaves out (one that names both is not looked up); each setting the builder's default (the defaults command); outputDir ROM-in-a-Box in Downloads; target this machine; runtimeKit the one beside this command, else this checkout's; coreCache the builder's. What a request states wins, null included", "online": "defaults true, and the lookup may download catalogues and covers; false uses only what metadataCache already holds. A test that looks a game up passes false", "metadataCache": "where lookups are cached; defaults to the builder's", "coreCache": "directory of downloaded cores; each needed core is downloaded or updated there first, and a progress event carrying cores {kind: fetching, downloading, updating} or {kind: failed, missing} says so; null takes the core from runtimeKit alone", "accountsFolder": "the folder, by name, in the per-user application data that a game with achievements shares QUICK SIGN IN's accounts in; defaults to the one ROMINABOX_ACCOUNTS_FOLDER names, else the one every game shares", "controls": { "profile": "optional controller variant ID", "bindings": { "<control-id>": ["label?", "key?", "pad?", "mouse?"] }, "pad": "the pad position the control is read from, one of controls.json padPositions, a stick's directions among them; a direction moves with its opposite, and a position another offered pad's control keeps cannot be taken" }, "hotkeys": { (hotkey_ids.clone()): ["key:<RetroArch key name>", "pad:<pad button position or home>[+<pad input>...]"], "omitted": "a hotkey left out gets the hotkey-defaults command's for the game's console; menu keeps a key, confirm and back a binding, and the others may be left with none; an input is held by one hotkey, or by both menu and back; a hotkey that acts while the game plays (menu, quick-save, quick-load, previous-slot, next-slot) holds none of the game's keys" }, "shaders": { "bundled": ["catalog id"], "custom": [custom_shader.clone()], "initial": "bundled id or absent for unfiltered" }, "includeAchievements": "defaults true; effective only with showMenu; packages authenticated Casual support, not account data or downloaded rules", "everyPadIsPlayerOne": "defaults true; every connected pad plays as player 1 and drives the menu, and rumble goes to the pad that last pressed a button; false makes each pad its own player, for a game with a player 2", "intelMacs": "defaults false, and true on an Intel Mac; a macos game also runs on Intel Macs: its player, core and launcher carry x86_64 code beside arm64, the core for macos-x86_64 fetched into a folder of that name beside coreCache. Refused when the runtime kit's player has no x86_64 code", "menuEntries": "option entry ids; omit for resolved defaults; an explicit list must agree with includeAchievements", "replace": "replace an app already at the destination; without it such an export does nothing and prints {type: exists, appPath}", "bothPlatforms": "defaults false; the game for Mac and for Windows, each from its platform's kit, in one <title>.zip holding Mac/<title>.app and Windows/<title>; intelMacs is the Mac game's", "events": ["identified", "content", "firmware", "progress", "result", "exists", "error"], "identified": "the lookup, as inspect prints it; absent for a request that names title and system", "content": "the files that travel with the game, as content prints them", "firmware": "for a console that takes a BIOS, the assessment firmware prints for the files given" },
                "firmware": { "request": ["system", "files?"], "result": "FirmwareAssessment" },
                "enhancements": { "request": ["system", "target", "intelMacs?", "bothPlatforms?", "rom?", "pack? {rom,path}", "patchFiles?"], "result": ["controls", "quality", "intelMacsAvailable", "textures", "settingsImport", "gamePatches?", "defaultPatches?", "patchControls?", "matchedPatches?", "patchFiles?"] },
                "expected-folder": { "request": ["export request"], "result": "boolean" },
                "split-drop": { "request": ["paths"], "result": ["rom","added","texturePack","additionalTexturePacks","patchFiles","firmware"] },
                "import-settings": { "request": ["system","target","selection?","source?","rom?","edits?","scope? (picture, compatibility or textures)"], "result": ["imported","applied","skipped","global","origin","patchFiles?"] },
                "recommended-filters": { "request": ["system", "catalogName?"], "result": { "filters": "the ids in the shader catalog of the filters we recommend for a game of system: the ones for PAL games when catalogName, the No-Intro name of the game, contains only PAL countries" } },
                "hotkey-defaults": { "request": ["system"], "result": { "hotkeys": "every hotkey's bindings in a game for system: the keys of the defaults command, and for quick-save, quick-load, previous-slot and next-slot the shoulder buttons that no pad of the console uses" } },
                "hotkeys-check": { "request": { "hotkeys?": { (hotkey_ids.clone()): ["binding"] }, "system?": "the game's console, whose keys and pad buttons a hotkey that acts while it plays may not hold", "controls?": "as export takes them" }, "result": { "hotkeys": "every hotkey's bindings, for a hotkey left out those of hotkey-defaults for system, or without system the defaults command's" }, "refused": { "type": "error", "message": "the sentence export refuses with", "refusal": { "kind": "noBinding | noKey | twice | shared | gameInput | controls", "hotkey?": "id", "binding?": "binding", "other?": "id", "control?": "the game's control whose key or pad button it is", "message?": "why the game's inputs could not be read" } } },
                "places": { "request": [], "result": { "outputDir": "where export writes a game", "target": "the platform export makes games for", "runtimeKit": "the kit beside this command, else this checkout's", "coreCache": "the builder's downloaded cores for this machine", "metadataCache": "the builder's lookup cache" } },
                "cores": { "request": ["cache", "target"], "target": targets, "result": "per-core present, installed, unreachable or notRecorded" },
                "project-save": { "request": ["archivePath", "settings"], "settings": game_request(&["online", "metadataCache"]), "omitted": "the game is completed as export completes it", "events": ["identified", "content", "firmware", "result", "error"], "result": "ProjectArchiveResult" },
                "shaders": { "request": [], "result": "Catalog presets an author can bundle" },
                "designs": { "request": [], "result": "The menu designs (theme ids), palettes and sound packs an export can name" },
                "defaults": { "request": [], "result": "The builder's settings, which a request leaves out" },
                "shaders-check": { "request": { "bundled": ["catalog id"], "custom": [custom_shader.clone()], "initial": "optional id" }, "result": "Resolved shaders, and warnings for the author's filters a Windows game may not load, or an error" },
                "project-open": { "request": ["archivePath", "extractionDir"], "result": "OpenProject" },
                "volume-markup": { "request": ["design"], "result": { "markup": "the volume control, in the design's slider, with an arrow either side" } },
                "games": { "request": ["root?"], "root": "the folder below which games' sandboxes are, laid out as on this machine; defaults to the home folder on a Mac and %LOCALAPPDATA% on Windows", "result": { "games": "each game's manifest fields, icon, appPresent, running and data folder, by title" } },
                "game-data-export": { "request": ["zip", "identities?", "root?"], "omitted": "without identities, every game", "result": { "games": "the games exported" } },
                "game-data-open": { "request": ["zip", "root?"], "result": { "games": "the games in the zip, in its order, each with here: whether it is on this computer" } },
                "game-data-check": { "request": ["zip", "identity", "which?", "root?"], "which": "the game's index in the zip, 0 by default", "result": { "kind": "sameGame | otherGame | refused", "detail?": "the backup's game, or why we refuse" } },
                "game-data-import": { "request": ["zip", "identity", "which?", "root?"], "result": { "imported": "identity" } },
                "game-data-import-all": { "request": ["zip", "root?"], "result": { "imported": ["game"], "notHere": ["game"], "refused": [{ "game": "game", "reason": "sentence" }] } },
                "game-data-remove": { "request": ["identity", "root?"], "result": { "removed": "identity" }, "refused": "while the game's app is there or the game is running" },
                "game-data-reset": { "request": ["identity", "root?"], "result": { "reset": "identity" }, "removes": "the game's saves, states, memory cards, controls and settings; the game stays installed", "refused": "while the game is running" },
                "game-uninstall": { "request": ["identity", "root?"], "result": { "uninstalled": "identity" }, "removes": "the game's app and everything stored for it", "refused": "while the game is running, when its app is gone, or when the app in its manifest is not this game's" },
                "game-play": { "request": ["identity", "root?"], "result": { "opened": "identity" }, "opens": "the game's app, as a double click does", "refused": "when its app is gone, or when the app in its manifest is not this game's" },
                "game-update-core": { "request": ["identity", "root?"], "result": { "core": "updated | current" }, "changes": "the game's core, to the newest nightly, and its licence text; the game's data stays", "refused": "while the game is running, when its app is gone or is not this game's, when the game was made with another core, or when Windows cannot load the new core" },
                "game-update-engine": { "request": ["identity", "root?"], "result": { "updated": "identity" }, "changes": "the whole game, built again from its recipe with this kit, with the core and identity it had; the game's data stays", "refused": "while the game is running, when its app is gone or is not this game's, or when the game has no recipe" },
                "design-screens": { "request": ["design"], "result": { "screens": "the design's screens as the menu resolves them, Native's merged with its own, in design.json's words" } }
            })
        );
        return Ok(());
    }
    if command == "designs" {
        println!("{}", json!({ "type": "result", "result": themes::registry()? }));
        return Ok(());
    }
    if command == "defaults" {
        println!("{}", json!({ "type": "result", "result": builder::defaults() }));
        return Ok(());
    }
    if command == "shaders" {
        println!(
            "{}",
            json!({ "type": "result", "result": { "presets": shaders::catalog()? } })
        );
        return Ok(());
    }
    if command == "places" {
        let places = builder::Places::of(builder::identifier());
        let target = packaging::ExportTarget::of_host();
        let core_cache = target
            .map(|platform| places.core_cache(platform.target()))
            .transpose()?;
        println!(
            "{}",
            json!({ "type": "result", "result": {
                "outputDir": builder::destination()?,
                "target": target,
                "runtimeKit": builder::runtime_kit(),
                "coreCache": core_cache,
                "metadataCache": places.metadata_cache()?,
            }})
        );
        return Ok(());
    }
    // For each command that takes a request, we read the request here, in
    // its own arm. For a command with no request we never read stdin.
    match command.as_str() {
        "systems" => {
            let input = read_request()?;
            // We can export every console, because we download a core
            // for each export, so there is nothing to check in a kit.
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Request {}
            let Request {} = serde_json::from_str(&input)
                .map_err(|e| format!("invalid systems request: {e}"))?;
            println!(
                "{}",
                json!({"type":"result", "result":{"systems":systems::registry()}})
            );
            Ok(())
        }
        "controls" => {
            let input = read_request()?;
            let request: ControlsRequest = serde_json::from_str(&input)
                .map_err(|error| format!("invalid controls request: {error}"))?;
            let profile = controls::validate_for_system(
                &request.system,
                &controls::Controls {
                    profile: request.profile,
                    ..Default::default()
                },
            )?;
            let variants: Vec<Value> = controls::variants_for_system(&request.system)?
                .into_iter()
                .map(|variant| json!({"id": variant.id, "name": variant.name}))
                .collect();
            let mut result = serde_json::to_value(profile).map_err(|error| error.to_string())?;
            result["variants"] = json!(variants);
            println!("{}", json!({"type":"result", "result":result}));
            Ok(())
        }
        "content" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                rom: PathBuf,
                system: Option<String>,
                #[serde(default)]
                files: rominabox_engine::content::GameFiles,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid content request: {error}"))?;
            let result = rominabox_engine::traveling::files_with(
                &request.rom,
                request.system.as_deref(),
                &request.files,
            )?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "inspect" => {
            let input = read_request()?;
            let request: InspectRequest = serde_json::from_str(&input)
                .map_err(|error| format!("invalid inspect request: {error}"))?;
            let cache = match request.cache {
                Some(cache) => cache,
                None => builder::Places::of(builder::identifier()).metadata_cache()?,
            };
            let result = metadata::inspect_game_with_files(
                &request.rom,
                &cache,
                request.online,
                request.system.as_deref(),
                &request.files,
            )
            .map_err(|error| error.to_string())?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "cores" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                cache: PathBuf,
                target: rominabox_engine::target::Target,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid cores request: {error}"))?;
            let report =
                cores::install_target(&request.cache, request.target, &cores::UreqTransport);
            println!("{}", json!({ "type": "result", "result": report }));
            Ok(())
        }
        "firmware" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                system: String,
                #[serde(default)]
                files: Vec<PathBuf>,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid firmware request: {error}"))?;
            let system = systems::find(&request.system)
                .ok_or_else(|| format!("no console is named {}", request.system))?;
            let result = systems::assess_firmware(system, &request.files);
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "expected-folder" => {
            let request: packaging::ExportRequest =
                serde_json::from_str(&read_request()?).map_err(|e| e.to_string())?;
            println!("{}", json!({ "type": "result", "result": packaging::expected_folder(&request)? }));
            Ok(())
        }
        "split-drop" => {
            #[derive(Deserialize)]
            struct Drop { paths: Vec<PathBuf> }
            let request: Drop = serde_json::from_str(&read_request()?).map_err(|e| e.to_string())?;
            let result = rominabox_engine::content::split_drop(&request.paths)?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "import-settings" => {
            let request: rominabox_engine::enhancements::import::Request =
                serde_json::from_str(&read_request()?).map_err(|e| e.to_string())?;
            println!("{}", json!({ "type": "result", "result": request.review()? }));
            Ok(())
        }
        "enhancements" => {
            let request: rominabox_engine::enhancements::Query = serde_json::from_str(&read_request()?)
                .map_err(|error| format!("invalid enhancements request: {error}"))?;
            println!("{}", json!({ "type": "result", "result": request.check()? }));
            Ok(())
        }
        "recommended-filters" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                system: String,
                catalog_name: Option<String>,
            }
            let request: Request = serde_json::from_str(&read_request()?)
                .map_err(|error| format!("invalid recommended-filters request: {error}"))?;
            let system = systems::find(&request.system)
                .ok_or_else(|| format!("no console is named {}", request.system))?;
            let filters = system.recommended_filters(request.catalog_name.as_deref());
            println!("{}", json!({ "type": "result", "result": { "filters": filters } }));
            Ok(())
        }
        "hotkey-defaults" => {
            #[derive(Deserialize)]
            struct Request {
                system: String,
            }
            let request: Request = serde_json::from_str(&read_request()?)
                .map_err(|error| format!("invalid hotkey-defaults request: {error}"))?;
            let defaults = hotkeys::defaults_for(&request.system)?;
            println!("{}", json!({ "type": "result", "result": { "hotkeys": defaults } }));
            Ok(())
        }
        "hotkeys-check" => {
            let mut input: Map<String, Value> = serde_json::from_str(&read_request()?)
                .map_err(|error| format!("invalid hotkeys request: {error}"))?;
            hotkeys::complete(&mut input)?;
            #[derive(Deserialize)]
            struct Request {
                #[serde(default = "rominabox_engine::builder::unstated::hotkeys")]
                hotkeys: Hotkeys,
                /// The game's console. A hotkey that works during play may not
                /// use the keys of this console.
                system: Option<String>,
                #[serde(default)]
                controls: controls::Controls,
            }
            let request: Request = serde_json::from_value(Value::Object(input))
                .map_err(|error| format!("invalid hotkeys request: {error}"))?;
            let checked = match &request.system {
                Some(system) => request.hotkeys.check_for(system, &request.controls),
                None => request.hotkeys.check(),
            };
            match checked {
                Ok(()) => println!(
                    "{}",
                    json!({ "type": "result", "result": { "hotkeys": request.hotkeys } })
                ),
                Err(refusal) => {
                    println!(
                        "{}",
                        json!({ "type": "error", "message": refusal.to_string(), "refusal": refusal })
                    );
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        "export" => {
            // `export GAME [FOLDER]` is like dropping GAME into the builder.
            // When someone names the game on the command line, it is the whole
            // request, and we do not read stdin.
            let arguments: Vec<String> = std::env::args().skip(2).collect();
            let request = match arguments.as_slice() {
                [] => {
                    let input = read_request()?;
                    serde_json::from_str(&input)
                        .map_err(|error| format!("invalid export request: {error}"))?
                }
                [game, folder @ ..] if folder.len() <= 1 => {
                    let mut request = serde_json::Map::new();
                    request.insert("rom".into(), json!(game));
                    if let Some(folder) = folder.first() {
                        request.insert("outputDir".into(), json!(folder));
                    }
                    request
                }
                _ => return Err("export takes a game and, optionally, the folder to write it to".into()),
            };
            let completed = builder::complete_export(request)?;
            print_details(&completed.request.game, completed.identified.as_ref());
            let cancelled = AtomicBool::new(false);
            let report = |event| println!("{}", json!({ "type": "progress", "progress": event }));
            let result = builder::export(
                &completed.request,
                builder::runtime_kit().as_deref(),
                &builder::Places::of(builder::identifier()),
                &cancelled,
                report,
            );
            match result {
                Ok(result) => println!("{}", json!({ "type": "result", "result": result })),
                // This is not a failure. We did nothing, and with `replace` in
                // the request we go ahead.
                Err(error) if error.stage == packaging::ErrorStage::Exists => {
                    println!(
                        "{}",
                        json!({ "type": "exists", "appPath": error.path, "message": error.sentence() })
                    );
                    std::process::exit(1);
                }
                Err(error) => {
                    println!(
                        "{}",
                        json!({ "type": "error", "message": error.to_string(), "error": error, "sentence": error.sentence() })
                    );
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        "project-save" => {
            let input = read_request()?;
            // We complete the game as in `export`, so for a request with
            // only its file we save what we save for it in the builder.
            let mut request: Map<String, Value> = serde_json::from_str(&input)
                .map_err(|error| format!("invalid project save request: {error}"))?;
            let Some(Value::Object(settings)) = request.remove("settings") else {
                return Err("a project-save request names its game as settings".into());
            };
            let completed = builder::complete_game(settings)?;
            print_details(&completed.request, completed.identified.as_ref());
            request.insert(
                "settings".into(),
                serde_json::to_value(&completed.request).map_err(|error| error.to_string())?,
            );
            let request: projects::ProjectSaveRequest = serde_json::from_value(Value::Object(request))
                .map_err(|error| format!("invalid project save request: {error}"))?;
            let result = projects::save_project(&request)?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "project-open" => {
            let input = read_request()?;
            let request: projects::ProjectOpenRequest = serde_json::from_str(&input)
                .map_err(|error| format!("invalid project open request: {error}"))?;
            let result = projects::open_project(&request)?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "scene-geometry" => {
            let input = read_request()?;
            // The position of everything in the controller scene, for every
            // renderer, so that we place it the same way in all of them.
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                system: String,
                #[serde(default)]
                profile: Option<String>,
                /// The design in whose frame we draw it.
                design: PathBuf,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid scene-geometry request: {error}"))?;
            let mut options = controls::Controls::default();
            options.profile = request.profile.clone();
            let profile = controls::validate_for_system(&request.system, &options)?;
            let metrics = menu::scene_metrics(&request.design)?;
            let layout = rominabox_engine::scene_layout::layout(&profile, metrics);
            println!("{}", json!({ "type": "result", "result": layout }));
            Ok(())
        }
        "stage-theme" | "stage-controls" => {
            let input = read_request()?;
            // We write the menu of an export on demand, with the one composer
            // for the export, the builder's preview and both of these commands.
            // When we need the menu elsewhere, such as in a screenshot harness
            // or a design check, we make it here and never assemble another, so
            // the menu is the same in every renderer.
            //
            // For stage-theme `source` is the design. For stage-controls
            // `source` is the controller artwork and `design` is the design,
            // and we write the controls defaults beside the menu as in an
            // export, so the menu has the game's controls.
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Request {
                source: PathBuf,
                #[serde(default)]
                design: Option<PathBuf>,
                #[serde(default)]
                artwork: Option<PathBuf>,
                destination: PathBuf,
                #[serde(default)]
                palette: Option<String>,
                #[serde(default)]
                background: Option<PathBuf>,
                /// Whether we draw the background picture in the screen's colour.
                #[serde(default)]
                tint_background: bool,
                #[serde(default)]
                system: Option<String>,
                #[serde(default)]
                controls: controls::Controls,
                /// Options entries to stage, or the design's defaults when absent.
                #[serde(default)]
                menu_entries: Option<Vec<String>>,
                /// The achievements screen, which we stage as in an export that includes it.
                #[serde(default)]
                include_achievements: bool,
                /// Bundled shaders. With any of them we add the Filters screen.
                #[serde(default)]
                shaders: shaders::ShaderSelection,
                /// How many discs the game has. With more than one we add the disc list.
                #[serde(default)]
                discs: Option<usize>,
                /// The author's default for playing on in the background, which
                /// the player can change in Options.
                #[serde(default)]
                keep_playing_in_background: bool,
                /// Fast forward, its speed and whether it works while held,
                /// as set in the request for a game.
                #[serde(default = "rominabox_engine::builder::unstated::fast_forward")]
                fast_forward: bool,
                #[serde(default = "rominabox_engine::builder::unstated::fast_forward_speed")]
                fast_forward_speed: f32,
                #[serde(default = "rominabox_engine::builder::unstated::fast_forward_hold")]
                fast_forward_hold: bool,
                /// VIDEO in the menu, unless the request lists its entries.
                #[serde(default = "rominabox_engine::builder::unstated::video")]
                video: bool,
                /// The light and contrast at the start of a game with VIDEO.
                #[serde(default = "rominabox_engine::builder::unstated::brightness")]
                brightness: f32,
                #[serde(default = "rominabox_engine::builder::unstated::contrast")]
                contrast: f32,
                /// The hotkeys. For one left out, we use the builder's.
                #[serde(default = "rominabox_engine::builder::unstated::hotkeys")]
                hotkeys: rominabox_engine::hotkeys::Hotkeys,
                /// The components we list on the ABOUT screen, as in an export for the game.
                #[serde(default)]
                licences: Vec<rominabox_engine::licences::Row>,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid {command} request: {error}"))?;
            let (design, artwork) = if command == "stage-theme" {
                let artwork = request
                    .artwork
                    .unwrap_or_else(|| rominabox_engine::repo::at("desktop/assets/controllers"));
                (request.design.unwrap_or(request.source), artwork)
            } else {
                // The artwork directory is a design directory when the two
                // are the same place.
                (
                    request.design.unwrap_or_else(|| request.source.clone()),
                    request.artwork.unwrap_or(request.source),
                )
            };
            let defaults = menu::MenuRequest::new(design, artwork);
            let system = request.system.clone().unwrap_or(defaults.system.clone());
            let game_controls = request.controls.clone();
            let menu_entries = request.menu_entries.clone();
            menu::compose_menu(&menu::MenuRequest {
                palette: request.palette.unwrap_or(defaults.palette.clone()),
                background: request.background,
                tint_background: request.tint_background,
                system: system.clone(),
                controls: request.controls,
                hotkeys: request.hotkeys,
                menu_entries: menu_entries.clone(),
                include_achievements: request.include_achievements,
                shaders: request.shaders,
                // We take a catalog preset's files from the kit of this command,
                // as we take them in an export from the kit we make it from.
                shader_library: builder::runtime_kit()
                    .map(|kit| shaders::kit_library(&kit))
                    .unwrap_or_default(),
                logo: builder::runtime_kit().map(|kit| rominabox_engine::packaging::kit_logo(&kit)),
                discs: request.discs.unwrap_or(defaults.discs),
                settings: rominabox_engine::player_settings::Defaults {
                    keep_playing_in_background: request.keep_playing_in_background,
                    fast_forward: request.fast_forward,
                    fast_forward_speed: request.fast_forward_speed,
                    fast_forward_hold: request.fast_forward_hold,
                    video: request
                        .video
                        .then_some(rominabox_engine::player_settings::Video {
                            brightness: request.brightness,
                            contrast: request.contrast,
                        })
                        .and_then(|video| video.in_menu(menu_entries.as_deref())),
                },
                licences: request.licences,
                ..defaults
            })?
            .write(&request.destination)?;
            if command == "stage-controls" {
                controls::write_defaults_config(
                    &system,
                    &game_controls,
                    &request.destination.join(controls::DEFAULTS_FILE),
                )?;
            }
            println!(
                "{}",
                json!({ "type": "result", "result": {
                    "stylesheet": request.destination.join(menu::STYLESHEET),
                    "document": request.destination.join(menu::DOCUMENT),
                }})
            );
            Ok(())
        }
        "preview" => {
            let input = read_request()?;
            let request: Map<String, Value> = serde_json::from_str(&input)
                .map_err(|error| format!("invalid preview request: {error}"))?;
            let request = builder::complete_preview(request, &builder::resource)?;
            let preview = menu::render_preview(&request)?;
            println!(
                "{}",
                json!({ "type": "result", "result": { "imagePath": preview.path, "name": preview.name } })
            );
            Ok(())
        }
        "design-screens" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            struct Request {
                design: PathBuf,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid design-screens request: {error}"))?;
            let screens: Vec<_> = menu::declared_screens(&request.design)?
                .iter()
                .map(|screen| {
                    json!({
                        "id": screen.id,
                        "role": screen.role.map(|role| role.name()),
                        "panel": screen.panel,
                        "button": screen.button,
                        "place": (screen.place == menu::ScreenPlace::Options).then_some("options"),
                        "option": screen.option_label.as_ref().map(|label| json!({ "label": label, "default": screen.option_default })),
                        "images": screen.images,
                    })
                })
                .collect();
            println!("{}", json!({ "type": "result", "result": { "screens": screens } }));
            Ok(())
        }
        "volume-markup" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            struct Request {
                design: PathBuf,
            }
            let request: Request = serde_json::from_str(&input)
                .map_err(|error| format!("invalid volume-markup request: {error}"))?;
            let words = menu::Manifest::load(&request.design)?.words;
            let markup = menu::volume_control_markup(&request.design, &words)?;
            println!(
                "{}",
                json!({ "type": "result", "result": { "markup": markup } })
            );
            Ok(())
        }
        // We render a preview from the same GLSL as in the exported game, and
        // not from a description of it.
        "shader-sources" => {
            let listed: Vec<_> = shaders::sources()?
                .into_iter()
                .map(|(entry, glsl)| {
                    json!({
                        "id": entry.id,
                        "name": entry.name,
                        "detail": entry.detail,
                        "glsl": glsl,
                    })
                })
                .collect();
            println!(
                "{}",
                json!({ "type": "result", "result": { "shaders": listed } })
            );
            Ok(())
        }
        // The shaders as in the builder: the warnings on the Menu step, and
        // with `platforms`, the pop-up on Create app.
        "shaders-check" => {
            let input = read_request()?;
            #[derive(Deserialize)]
            struct Request {
                #[serde(flatten)]
                selection: shaders::ShaderSelection,
                #[serde(default)]
                platforms: Vec<packaging::ExportTarget>,
            }
            let Request { selection, platforms } = serde_json::from_str(&input)
                .map_err(|error| format!("invalid shader selection: {error}"))?;
            let resolved = shaders::resolve(&selection)?;
            let library = builder::runtime_kit()
                .map(|kit| shaders::kit_library(&kit))
                .unwrap_or_default();
            let warnings = shaders::shader_warnings(&selection, &library)?;
            let notice = shaders::notice(&selection, &platforms, &library)?;
            let presets: Vec<_> = resolved
                .iter()
                .map(|item| {
                    json!({
                        "id": item.id,
                        "name": item.name,
                        "detail": item.detail,
                        "preset": item.relative_preset,
                    })
                })
                .collect();
            println!(
                "{}",
                json!({ "type": "result", "result": { "shaders": presets, "warnings": warnings, "notice": notice } })
            );
            Ok(())
        }
        "games" | "game-data-export" | "game-data-open" | "game-data-check" | "game-data-import"
        | "game-data-import-all" | "game-data-remove" | "game-data-reset" | "game-uninstall" | "game-play" | "game-update-core" | "game-update-engine" => {
            let result = game_data(&command, &read_request()?)?;
            println!("{}", json!({ "type": "result", "result": result }));
            Ok(())
        }
        "freeze-macos-executable" => {
            let input = read_request()?;
            let request: FreezeRequest = serde_json::from_str(&input)
                .map_err(|error| format!("invalid freeze request: {error}"))?;
            let installed_bytes =
                packaging::freeze_macos_executable(&request.source, &request.destination)
                    .map_err(|error| error.to_string())?;
            println!(
                "{}",
                json!({ "type": "result", "result": { "path": request.destination, "installedBytes": installed_bytes } })
            );
            Ok(())
        }
        _ => Err(format!("unknown command: {command}")),
    }
}
