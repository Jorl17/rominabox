use super::{disc_game, export_game, workspace, AtomicBool};
use rominabox_engine::{
    content::{split_drop, textures::TextureAdapter},
    projects::{open_project, save_project, ProjectOpenRequest, ProjectSaveRequest},
};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

const ID: &str = "123abc-00001111";
const OUTPUT: &str = "textures/SLUS-25012/replacements/123abc-00001111.dds";

fn archive(path: &Path, name: &str, width: u32) {
    // One ASTC block of solid orange at half opacity.
    let mut image = b"\xabKTX 11\xbb\r\n\x1a\n".to_vec();
    image.extend(
        [
            0x04030201, 0, 1, 0, 0x93b4, 0x1908, width, 4, 0, 0, 1, 1, 0, 16,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes),
    );
    image.extend([
        0xfc, 0xfd, 255, 255, 255, 255, 255, 255, 255, 255, 128, 128, 0, 0, 128, 128,
    ]);
    let mut tar = tar::Builder::new(Vec::new());
    let mut h = tar::Header::new_gnu();
    h.set_size(image.len() as u64);
    h.set_mode(0o644);
    tar.append_data(&mut h, format!("replacements/{name}.ktx"), &image[..])
        .unwrap();
    let data = tar.into_inner().unwrap();
    fs::write(path, zstd::encode_all(&data[..], 1).unwrap()).unwrap();
}

fn check_output(content: &Path) {
    let path = content.join(OUTPUT);
    let bytes = fs::read(&path).unwrap();
    assert_eq!(bytes.len(), 144);
    assert_eq!(&bytes[84..88], b"DXT5");
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    assert_eq!(fs::read_dir(content.join("textures")).unwrap().count(), 1);
}

#[test]
fn android_pack_survives_project_roundtrip_and_exports_as_bc3() {
    let root = workspace();
    let mut request = disc_game(&root);
    let source = root.join("Mobile.TAR.ZST");
    archive(&source, ID, 4);
    let pack = TextureAdapter::Pcee2
        .inspect(&request.game.rom, &source)
        .unwrap();
    assert_eq!((pack.bytes, pack.count), (144, 1));
    for paths in [
        [source.clone(), request.game.rom.clone()],
        [request.game.rom.clone(), source.clone()],
    ] {
        let selection = split_drop(&paths).unwrap();
        assert_eq!(selection.rom.as_ref(), Some(&request.game.rom));
        assert_eq!(selection.texture_pack.as_ref(), Some(&source));
        assert!(selection.added.is_empty());
    }
    request.game.enhancements.texture_pack = Some(source.clone());
    let archive_path = root.join("project.rominabox");
    save_project(&ProjectSaveRequest {
        archive_path: archive_path.clone(),
        settings: request.game.clone(),
    })
    .unwrap();
    let input = fs::read(&source).unwrap();
    fs::remove_file(source).unwrap();
    request.game = open_project(&ProjectOpenRequest {
        archive_path,
        extraction_dir: root.join("opened"),
    })
    .unwrap()
    .settings;
    assert_eq!(
        fs::read(request.game.enhancements.texture_pack.as_ref().unwrap()).unwrap(),
        input
    );
    let cancelled = AtomicBool::new(false);
    let err = export_game(&request, &cancelled, |progress| {
        if progress.message.contains("Converting HD textures") {
            cancelled.store(true, Ordering::Relaxed);
        }
    })
    .unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
    let data = request.output_dir.join("Hotkey Isolation Data");
    assert!(!data.exists());
    export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    check_output(&data);
    assert!(!data.join("texture-pack").exists());
    assert!(!data.join("source.tar.zst").exists());
}

#[test]
fn android_pack_drop_checks_content_and_game_id() {
    let root = workspace();
    let source = root.join("SLUS-25013.tar.zst");
    let rom = root.join("Disc.iso");
    fs::write(&rom, b"BOOT2 = cdrom0:\\SLUS_250.12;1").unwrap();
    fs::write(&source, b"unrelated").unwrap();
    assert!(split_drop(std::slice::from_ref(&source))
        .unwrap_err()
        .contains("HD textures"));
    archive(&source, ID, 4);
    let err = TextureAdapter::Pcee2.inspect(&rom, &source).unwrap_err();
    assert!(err.contains("SLUS-25012"), "{err}");
}

#[cfg(target_os = "macos")]
#[test]
fn android_pack_in_a_mac_bundle() {
    let root = workspace();
    let mut request = disc_game(&root);
    request.game.target = rominabox_engine::packaging::ExportTarget::Macos;
    request.game.intel_macs = false;
    let mac = root.join("mac");
    fs::create_dir(&mac).unwrap();
    request.runtime_kit = super::export_fixture::fixture_kit(&mac);
    fs::copy(
        request
            .runtime_kit
            .join("cores/genesis_plus_gx_libretro.dylib"),
        request.runtime_kit.join("cores/pcee2_libretro.dylib"),
    )
    .unwrap();
    fs::write(
        request.runtime_kit.join("licenses/pcee2.txt"),
        "Test licence",
    )
    .unwrap();
    let source = root.join("HD.tar.zst");
    archive(&source, ID, 4);
    request.game.enhancements.texture_pack = Some(source);
    let result = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    check_output(&result.app_path.join("Contents/Resources/content"));
}

#[test]
fn combine_two_android_packs_with_a_later_zip_after_reopening_the_project() {
    use rominabox_engine::enhancements::PackChoice;
    use std::io::{Cursor, Write};
    let root = workspace();
    let mut request = disc_game(&root);
    let first = root.join("one.tar.zst");
    let second = root.join("two.tar.zst");
    archive(&first, ID, 4);
    archive(&second, "ff00aa-00001111", 4);
    let path = root.join("icons.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    let mut png = Cursor::new(Vec::new());
    image::RgbaImage::new(4, 4)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    zip.start_file(
        format!("replacements/{ID}.png"),
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(png.get_ref()).unwrap();
    zip.finish().unwrap();
    let settings = &mut request.game.enhancements;
    settings.texture_pack = Some(first);
    settings.additional_texture_packs = vec![
        PackChoice {
            path: second,
            convert_bc7: false,
        },
        PackChoice {
            path,
            convert_bc7: false,
        },
    ];
    let archive_path = root.join("merged.rominabox");
    save_project(&ProjectSaveRequest {
        archive_path: archive_path.clone(),
        settings: request.game.clone(),
    })
    .unwrap();
    request.game = open_project(&ProjectOpenRequest {
        archive_path,
        extraction_dir: root.join("opened"),
    })
    .unwrap()
    .settings;
    assert_eq!(request.game.enhancements.packs().count(), 3);
    let data = request.output_dir.join("Hotkey Isolation Data");
    export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!data.join(OUTPUT).exists());
    assert_eq!(
        fs::read(data.join(OUTPUT).with_extension("png")).unwrap(),
        *png.get_ref()
    );
    let other = fs::read(data.join(OUTPUT).with_file_name("ff00aa-00001111.dds")).unwrap();
    assert_eq!(&other[84..88], b"DXT5");
    request.game.enhancements.additional_texture_packs.reverse();
    std::mem::swap(
        &mut request.game.enhancements.additional_texture_packs[0].path,
        request.game.enhancements.texture_pack.as_mut().unwrap(),
    );
    request.output_dir = root.join("reversed");
    let data = request.output_dir.join("Hotkey Isolation Data");
    export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(data.join(OUTPUT).exists());
    assert!(!data.join(OUTPUT).with_extension("png").exists());
}
