use rominabox_engine::packaging::{expected_folder, ContentLayout, ExportRequest, ExportTarget};
use rominabox_scratch::Scratch;
use serde_json::json;
use std::fs;

#[test]
fn expected_folder_follows_the_windows_layout_without_preparing_an_export() {
    let root = Scratch::dir("rominabox-preview");
    let mut request: ExportRequest = serde_json::from_value(json!({
        "title": "Example",
        "system": "gb",
        "target": "windows",
        "rom": root.join("Game.gb"),
        "outputDir": root.join("out"),
        "coreCache": root.join("cache"),
        "runtimeKit": root.join("kit"),
    }))
    .unwrap();
    request.game.windows_content.layout = ContentLayout::Folder;
    assert!(!expected_folder(&request).unwrap());
    fs::write(&request.game.rom, b"sample").unwrap();
    assert!(expected_folder(&request).unwrap());
    request.game.target = ExportTarget::Macos;
    assert!(!expected_folder(&request).unwrap());
    request.game.both_platforms = true;
    assert!(expected_folder(&request).unwrap());
    request.game.windows_content.layout = ContentLayout::Automatic;
    assert!(!expected_folder(&request).unwrap());
    assert_eq!(fs::read_dir(&*root).unwrap().count(), 1);
    assert_eq!(fs::read(&request.game.rom).unwrap(), b"sample");
}
