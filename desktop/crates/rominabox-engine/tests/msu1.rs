use std::fs;
use std::io::Write;
use std::path::Path;

use rominabox_engine::content::{FileRole, GameFiles};
use rominabox_engine::game::Game;
use rominabox_engine::packaging::ExportTarget;
use rominabox_engine::projects::{
    open_project, save_project, ProjectOpenRequest, ProjectSaveRequest,
};
use rominabox_engine::traveling::{files_for, files_with};
use rominabox_scratch::Scratch;

#[cfg(target_os = "macos")]
mod export_fixture;

const TRACK: &[u8] = b"MSU1\0\0\0\0\x01\0\x02\0";

#[test]
fn keep_only_the_numbered_msu1_tracks_for_this_cartridge() {
    let dir = Scratch::dir("rominabox-msu1");
    let game = dir.join("Voyage v1.2.sfc");
    fs::write(&game, b"cartridge").unwrap();
    fs::write(game.with_extension("msu"), []).unwrap();
    for name in [
        "Voyage v1.2-15.pcm",
        "Voyage v1.2-2.pcm",
        "Voyage v1.2-02.pcm",
        "Voyage v1.2-65536.pcm",
        "Voyage v1.2-+3.pcm",
        "Voyage v1.2-extra-1.pcm",
        "Voyage v1-1.pcm",
        "Another-1.pcm",
    ] {
        fs::write(dir.join(name), TRACK).unwrap();
    }
    fs::write(dir.join("Voyage v1.2-3.pcm"), b"unrelated recording").unwrap();
    fs::write(dir.join("Voyage v1.2-4.pcm"), b"MSU1").unwrap();
    let expected = [
        "Voyage v1.2.sfc",
        "Voyage v1.2.msu",
        "Voyage v1.2-2.pcm",
        "Voyage v1.2-15.pcm",
    ];
    for path in [
        &game,
        &dir.join("Voyage v1.2-15.pcm"),
        &dir.join("Voyage v1.2.msu"),
    ] {
        let together = files_for(path, None).unwrap();
        assert_eq!(together.names(), expected);
        assert!(together.files[1..]
            .iter()
            .all(|f| f.role == FileRole::Companion { required: false }));
    }
    let choices = GameFiles {
        left_out: vec![expected[2].into()],
        ..Default::default()
    };
    assert_eq!(
        files_with(&game, Some("snes"), &choices).unwrap().names(),
        [expected[0], expected[1], expected[3]]
    );

    let other = game.with_extension("md");
    fs::write(&other, b"another cartridge").unwrap();
    assert_eq!(files_for(&other, None).unwrap().names(), ["Voyage v1.2.md"]);
}

#[test]
fn without_data_only_a_valid_track_zero_identifies_an_msu1_game() {
    let dir = Scratch::dir("rominabox-msu1-detect");
    let game = dir.join("Flight.smc");
    fs::write(&game, b"cartridge").unwrap();
    fs::write(dir.join("Flight-1.pcm"), TRACK).unwrap();
    fs::write(dir.join("Flight.msu1"), b"not a pack").unwrap();
    assert_eq!(
        files_for(&game, Some("snes")).unwrap().names(),
        ["Flight.smc"]
    );
    fs::write(dir.join("Flight-0.pcm"), TRACK).unwrap();
    assert_eq!(
        files_for(&game, Some("snes")).unwrap().names(),
        ["Flight.smc", "Flight-0.pcm", "Flight-1.pcm"]
    );
}

#[test]
fn keep_the_sdk_data_file_only_when_it_is_clear_which_game_it_belongs_to() {
    let dir = Scratch::dir("rominabox-msu1-sdk");
    let game = dir.join("Flight.sfc");
    fs::write(&game, b"cartridge").unwrap();
    fs::write(dir.join("msu1.rom"), b"data").unwrap();
    assert_eq!(
        files_for(&game, None).unwrap().names(),
        ["Flight.sfc", "msu1.rom"]
    );
    fs::write(dir.join("Different.smc"), b"another cartridge").unwrap();
    assert_eq!(files_for(&game, None).unwrap().names(), ["Flight.sfc"]);
}

#[test]
fn keep_packed_audio_when_the_data_file_is_loose() {
    let dir = Scratch::dir("rominabox-msu1-mixed");
    let game = dir.join("Flight.smc");
    fs::write(&game, b"cartridge").unwrap();
    write_pack(&game.with_extension("msu1"), false);
    assert_eq!(files_for(&game, None).unwrap().names(), ["Flight.smc"]);
    fs::write(game.with_extension("msu"), []).unwrap();
    assert_eq!(
        files_for(&game, None).unwrap().names(),
        ["Flight.smc", "Flight.msu", "Flight.msu1"]
    );
}

fn write_pack(path: &Path, with_data: bool) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    if with_data {
        zip.start_file("Music.msu", zip::write::SimpleFileOptions::default())
            .unwrap();
    }
    zip.start_file("Music-1.pcm", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(TRACK).unwrap();
    zip.finish().unwrap();
}

#[test]
fn save_a_pack_and_loose_overrides_with_the_project_and_export_them_beside_the_cartridge() {
    let root = Scratch::dir("rominabox-msu1-project");
    let rom = root.join("Flight.sfc");
    fs::write(&rom, b"cartridge").unwrap();
    write_pack(&root.join("Flight.msu1"), true);
    fs::write(root.join("Flight-1.pcm"), TRACK).unwrap();
    fs::write(root.join("Flight-2.pcm"), TRACK).unwrap();
    let mut settings = Game::new(rom, "Flight", "snes", ExportTarget::Macos);
    settings.files.left_out = vec!["Flight-2.pcm".into()];
    settings.show_menu = false;
    settings.theme = "native".into();
    settings.include_achievements = false;
    settings.splash = false;
    let archive_path = root.join("Flight.rominabox");
    save_project(&ProjectSaveRequest {
        archive_path: archive_path.clone(),
        settings,
    })
    .unwrap();
    let opened = open_project(&ProjectOpenRequest {
        archive_path,
        extraction_dir: root.join("opened"),
    })
    .unwrap();
    let contents = |folder: &Path| {
        for name in ["Flight.sfc", "Flight.msu1", "Flight-1.pcm"] {
            assert_eq!(
                fs::read(folder.join(name)).unwrap(),
                fs::read(root.join(name)).unwrap(),
                "{name}"
            );
        }
        assert!(!folder.join("Flight-2.pcm").exists());
    };
    contents(opened.settings.rom.parent().unwrap());

    #[cfg(target_os = "macos")]
    {
        let mut request = export_fixture::export_request(&root);
        request.game = opened.settings;
        fs::write(
            request.runtime_kit.join("cores/snes9x_libretro.dylib"),
            b"core",
        )
        .unwrap();
        fs::write(request.runtime_kit.join("licenses/snes9x.txt"), b"licence").unwrap();
        let exported =
            rominabox_engine::packaging::export_game(&request, &false.into(), |_| {}).unwrap();
        contents(&exported.app_path.join("Contents/Resources/content"));
    }
}

#[cfg(unix)]
#[test]
fn never_follow_an_audio_track_outside_the_folder() {
    let dir = Scratch::dir("rominabox-msu1-link");
    let elsewhere = Scratch::dir("rominabox-msu1-outside");
    let game = dir.join("Flight.sfc");
    fs::write(&game, b"cartridge").unwrap();
    fs::write(game.with_extension("msu"), []).unwrap();
    fs::write(elsewhere.join("private"), TRACK).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("private"), dir.join("Flight-1.pcm")).unwrap();
    assert_eq!(
        files_for(&game, None).unwrap().names(),
        ["Flight.sfc", "Flight.msu"]
    );
}
