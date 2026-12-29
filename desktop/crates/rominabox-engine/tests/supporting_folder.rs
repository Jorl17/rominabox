//! Exercise the full export and inspect the shipped files without starting a player.
mod export_fixture;
mod support;

use export_fixture::{export_request_from, unpack, workspace};
#[cfg(unix)]
use export_fixture::windows_kit_here as windows_kit;
#[cfg(windows)]
use export_fixture::windows_kit;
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
    let before = root.join("embedded");
    unpack(&embedded.app_path, &before);
    assert_eq!(fs::read(before.join("Resources/content/sonic.bin")).unwrap(), b"RIBtest");
    assert!(!before.join("Resources/Content.index").exists());

    request.game.windows_content.layout = ContentLayout::Folder;
    request.replace = true;
    let external = export_game(&request, &cancelled, |_| {}).unwrap();
    let data = request.output_dir.join("Hotkey Isolation Data");
    assert_eq!(fs::read(data.join("sonic.bin")).unwrap(), b"RIBtest");
    assert_eq!(embedded.content_bytes, external.content_bytes);
    let renamed = request.output_dir.join("New Name.exe");
    fs::rename(&external.app_path, &renamed).unwrap();
    let after = root.join("external");
    unpack(&renamed, &after);
    assert!(!after.join("Resources/content").exists());
    for name in ["Resources/launch.plan", "Resources/game-core.dll", "Runtime/retroarch.exe"] {
        assert_eq!(fs::read(before.join(name)).unwrap(), fs::read(after.join(name)).unwrap());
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
    assert!(export_game(&request, &cancelled, |_| {}).is_err(), "never reuse a changed Data folder");
    assert_eq!(fs::read(data.join("sonic.bin")).unwrap(), b"changed");
}
