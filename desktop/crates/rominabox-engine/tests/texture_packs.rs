//! Exercise the public texture adapter with small discs, archives and folders.

use rominabox_engine::content::{textures::TextureAdapter, FileRole, Staging};
use rominabox_scratch::Scratch;
use std::{
    fs::{self, File},
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn game(root: &Path) -> PathBuf {
    let path = root.join("Disc 1.iso");
    fs::write(&path, b"BOOT2 = cdrom0:\\SLUS_250.12;1").unwrap();
    path
}

fn png() -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(8, 8)
        .write_to(&mut buffer, image::ImageFormat::Png)
        .unwrap();
    buffer.into_inner()
}

fn dds() -> Vec<u8> {
    let mut bytes = vec![0u8; 136];
    bytes[..4].copy_from_slice(b"DDS ");
    for (offset, field) in [
        (4, 124u32),
        (8, 0x81007),
        (12, 4),
        (16, 4),
        (20, 8),
        (76, 32),
        (80, 4),
        (108, 0x1000),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&field.to_le_bytes());
    }
    bytes[84..88].copy_from_slice(b"DXT1");
    bytes
}

fn archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (i, (name, data)) in entries.iter().enumerate() {
        let method = if i % 2 == 0 {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn textures_keep_the_original_zip_and_use_the_disc_id() {
    let root = Scratch::dir("texture-pack");
    let pack = root.join("My HD pack.ZIP");
    archive(
        &pack,
        &[
            (
                "Wrapper/SLUS-25012/replacements/aabbccdd-00001111.png",
                &png(),
            ),
            ("replacements/ui/eeff-abc-r10001000-00000001.dds", &dds()),
            ("notes.txt", b"Keep the archive intact."),
        ],
    );
    let bytes = fs::read(&pack).unwrap();
    let adapter: TextureAdapter = serde_json::from_str("\"pcee2\"").unwrap();
    let plan = adapter.inspect(&game(&root), &pack).unwrap();
    assert_eq!(plan.count, 2);
    assert_eq!(plan.bytes, bytes.len() as u64);
    assert_eq!(plan.files.len(), 1);
    let file = &plan.files[0];
    assert_eq!(file.relative, Path::new("textures/SLUS-25012.zip"));
    assert_eq!(file.staging, Staging::Copy);
    assert_eq!(file.role, FileRole::Added);
    assert_eq!(file.source, pack);
    assert_eq!(fs::read(&pack).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}

#[test]
fn textures_select_only_replacements_inside_nested_folders() {
    let root = Scratch::dir("texture-pack");
    let pack = root.join("HD");
    let folder = pack.join("Textures/slus-25012/Replacements/Interface");
    fs::create_dir_all(&folder).unwrap();
    let name = "1-r64x128-00000222.PNG";
    fs::write(folder.join(name), png()).unwrap();
    fs::write(folder.join("preview.png"), png()).unwrap();
    fs::write(folder.join("1-r64x128-00000222-mip1.png"), png()).unwrap();
    fs::write(folder.join("Readme.txt"), b"ignored").unwrap();
    fs::write(folder.join("f-44-00000111.dds"), dds()).unwrap();
    let plan = TextureAdapter::Pcee2.inspect(&game(&root), &pack).unwrap();
    assert_eq!(plan.count, 2);
    assert_eq!(plan.files.len(), 2);
    assert_eq!(plan.bytes, (png().len() + dds().len()) as u64);
    let destination = Path::new("textures/SLUS-25012/replacements");
    assert_eq!(plan.files[0].relative, destination.join(name));
    assert_eq!(
        plan.files[1].relative,
        destination.join("f-44-00000111.dds")
    );
}

#[test]
fn textures_use_the_first_disc_of_a_playlist_and_keep_archives_separate() {
    let root = Scratch::dir("texture-pack");
    let playlist = root.join("game.m3u");
    game(&root);
    fs::write(root.join("Disc 2.iso"), b"SLUS_250.13").unwrap();
    fs::write(&playlist, b"Disc 1.iso\nDisc 2.iso\n").unwrap();
    let pack = root.join("HD");
    fs::create_dir(&pack).unwrap();
    archive(&pack.join("B.zip"), &[("3-00000023.dds", &dds())]);
    archive(&pack.join("A.zip"), &[("2-00000023.dds", &dds())]);
    let plan = TextureAdapter::Pcee2.inspect(&playlist, &pack).unwrap();
    assert_eq!(plan.count, 2);
    assert_eq!(plan.files.len(), 2);
    for (index, file) in plan.files.iter().enumerate() {
        assert_eq!(
            file.relative,
            PathBuf::from(format!("textures/SLUS-25012/replacements/pack-{index}.zip"))
        );
    }
    assert_eq!(plan.files[0].source, pack.join("A.zip"));
}

#[test]
fn textures_refuse_mismatched_game_identifiers_and_unknown_discs() {
    let root = Scratch::dir("texture-pack");
    let image = png();
    let disc = game(&root);
    let other = root.join("SLUS-25013.zip");
    archive(&other, &[("abc-00000023.png", &image)]);
    assert!(TextureAdapter::Pcee2
        .inspect(&disc, &other)
        .unwrap_err()
        .contains("SLUS-25012"));
    let pack = root.join("my pack.zip");
    archive(
        &pack,
        &[("slus-25013/replacements/abc-00000023.png", &image)],
    );
    assert!(TextureAdapter::Pcee2
        .inspect(&disc, &pack)
        .unwrap_err()
        .contains("SLUS-25012"));
    let wrong = root.join("SLUS-25013/replacements");
    fs::create_dir_all(&wrong).unwrap();
    fs::write(wrong.join("abc-00000023.png"), image).unwrap();
    assert!(TextureAdapter::Pcee2
        .inspect(&disc, &wrong)
        .unwrap_err()
        .contains("SLUS-25012"));
    fs::write(&disc, b"unidentified").unwrap();
    assert!(TextureAdapter::Pcee2
        .inspect(&disc, &pack)
        .unwrap_err()
        .contains("disc"));
}

#[test]
fn textures_refuse_invalid_archives_and_corrupt_or_duplicate_images() {
    let root = Scratch::dir("texture-pack");
    let disc = game(&root);
    let pack = root.join("pack.zip");
    let adapter = TextureAdapter::Pcee2;
    fs::write(&pack, b"plain text").unwrap();
    assert!(adapter.inspect(&disc, &pack).unwrap_err().contains("ZIP"));
    for (name, expected) in [
        ("preview.png", "No PlayStation 2"),
        ("1234-00000001.bmp", "No PlayStation 2"),
        ("1234-00000001.dds", "couldn't read"),
        ("1234-00000001.png", "couldn't read"),
        ("../1234-00000001.png", "unsafe"),
        ("C:/1234-00000001.png", "unsafe"),
    ] {
        archive(&pack, &[(name, b"invalid")]);
        let error = adapter.inspect(&disc, &pack).unwrap_err();
        assert!(error.contains(expected), "{name}: {error}");
    }
    archive(
        &pack,
        &[
            ("a/abc-00000023.png", &png()),
            ("b/ABC-00000023.dds", &dds()),
        ],
    );
    assert!(adapter
        .inspect(&disc, &pack)
        .unwrap_err()
        .contains("more than one"));
}

#[test]
fn textures_refuse_links_inside_archives() {
    let root = Scratch::dir("texture-pack");
    let pack = root.join("pack.zip");
    let mut zip = ZipWriter::new(File::create(&pack).unwrap());
    zip.add_symlink("source", "../outside", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert!(TextureAdapter::Pcee2
        .inspect(&game(&root), &pack)
        .unwrap_err()
        .contains("link"));
}

#[cfg(unix)]
#[test]
fn textures_refuse_links_out_of_a_folder() {
    let root = Scratch::dir("texture-pack");
    let folder = root.join("HD");
    fs::create_dir(&folder).unwrap();
    std::os::unix::fs::symlink(&root, folder.join("cycle")).unwrap();
    assert!(TextureAdapter::Pcee2
        .inspect(&game(&root), &folder)
        .unwrap_err()
        .contains("link"));
}

#[test]
fn textures_reject_an_incomplete_or_unsupported_dds_image() {
    let root = Scratch::dir("texture-pack");
    let disc = game(&root);
    let pack = root.join("pack.zip");
    let mut unsupported = dds();
    unsupported[84..88].copy_from_slice(b"BC5U");
    let mut dx10 = dds();
    dx10[84..88].copy_from_slice(b"DX10");
    for bytes in [&dds()[..130], &unsupported, &dx10] {
        archive(&pack, &[("abc-00000001.dds", bytes)]);
        let error = TextureAdapter::Pcee2.inspect(&disc, &pack).unwrap_err();
        assert!(error.contains("abc-00000001.dds"), "{error}");
    }
}
