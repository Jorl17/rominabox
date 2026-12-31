use super::*;
use crate::game_data::{write_manifest, Game};
use crate::game_library::{CoreUpdate, Layout, Library};
use crate::packaging::runtime_folder;
use crate::portable_executable::image_importing;
use crate::target::Target;
use rominabox_scratch::Scratch;
use std::cell::Cell;

thread_local! {
    pub(super) static DECODED: Cell<u64> = const { Cell::new(0) };
}

#[test]
fn core_updates_leave_the_disc_compressed() {
    let root = Scratch::dir("rominabox-core-frames");
    let library = Library::at(root.join("local"), Layout::Windows);
    let identity = "03f5379ee2aa7a47a3449acd";
    let program = root.join("Game.exe");
    let layout = root.join("layout");
    let resources = layout.join("Resources");
    let disc = vec![37; 1 << 20];
    fs::create_dir_all(resources.join("content")).unwrap();
    fs::write(resources.join("content/disc.iso"), &disc).unwrap();
    let system = "megadrive".to_owned();
    let core = crate::systems::find(&system).unwrap().preferred_core().unwrap();
    let manifest = serde_json::json!({
        "identity": identity,
        "system": system,
        "core": "game-core.dll",
        "coreSource": core.artifact_for(Target::WindowsX86_64).unwrap(),
    })
    .to_string();
    fs::write(resources.join("game.json"), &manifest).unwrap();
    let installed = resources.join("game-core.dll");
    fs::write(&installed, image_importing(&["KERNEL32.dll"])).unwrap();
    let launcher = layout.join("Game.exe");
    fs::write(&launcher, "MZ launcher").unwrap();
    pack(
        &layout,
        &launcher,
        &runtime_folder(identity),
        &program,
        &AtomicBool::new(false),
    )
    .unwrap();
    let frame = || {
        let mut game = open_pack(&program).unwrap();
        let entry = game
            .entries
            .iter()
            .find(|e| e.path == "Resources/content/disc.iso")
            .unwrap();
        let mut bytes = vec![0; entry.packed as usize];
        game.file.seek(SeekFrom::Start(entry.offset)).unwrap();
        game.file.read_exact(&mut bytes).unwrap();
        (bytes, entry.whole, entry.ends, entry.read_whole, game.artwork)
    };
    let before = frame();
    let revision = packed_runtime(&program).unwrap();
    let original = fs::read(&program).unwrap();
    let data = library.data_dir(identity);
    fs::create_dir_all(&data).unwrap();
    write_manifest(
        &data,
        &Game {
            identity: identity.into(),
            title: "Game".into(),
            system,
            console: "Mega Drive".into(),
            content: "disc.iso".into(),
            app: program.to_string_lossy().into_owned(),
            made_with: "0.6.0".into(),
            player_files: vec![],
        },
    )
    .unwrap();

    let update = || {
        DECODED.set(0);
        let result = library
            .change_core(identity, &root, &root, |_, _| {
                Ok(vec![(Target::WindowsX86_64, installed.clone())])
            })
            .unwrap();
        (result, DECODED.get())
    };
    let (current, checked) = update();
    assert_eq!(current, CoreUpdate::Current);
    assert_eq!(fs::read(&program).unwrap(), original);
    let replacement = image_importing(&["KERNEL32.dll", "USER32.dll"]);
    fs::write(&installed, &replacement).unwrap();
    let (changed, rewritten) = update();
    assert_eq!(changed, CoreUpdate::Updated);
    assert_eq!(before, frame());
    assert_ne!(packed_runtime(&program).unwrap(), revision);
    assert_eq!(update().0, CoreUpdate::Current);
    let unpacked = root.join("after");
    fs::create_dir(&unpacked).unwrap();
    unpack(&program, &unpacked).unwrap();
    assert_eq!(fs::read(unpacked.join("Resources/game-core.dll")).unwrap(), replacement);
    assert_eq!(fs::read(unpacked.join("Resources/content/disc.iso")).unwrap(), disc);
    assert_eq!(
        (checked, rewritten),
        (manifest.len() as u64, manifest.len() as u64),
        "only game.json should need decompression on either path"
    );
}
