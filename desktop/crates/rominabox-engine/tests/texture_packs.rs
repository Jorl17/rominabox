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

fn dreamcast(root: &Path) -> PathBuf {
    let image = root.join("game.gdi");
    fs::write(&image, b"3\n1 0 4 2352 first.bin 0\n2 450 0 2352 audio.raw 0\n3 45000 4 2352 \"disc data.bin\" 0\n").unwrap();
    fs::write(root.join("first.bin"), [1; 40]).unwrap();
    fs::write(root.join("audio.raw"), [2; 40]).unwrap();
    let mut sectors = [0; 128];
    sectors[..15].copy_from_slice(b"SEGA SEGAKATANA");
    sectors[64..74].copy_from_slice(b"T-1234 M  ");
    fs::write(root.join("disc data.bin"), sectors).unwrap();
    image
}

#[test]
fn flycast_rejects_replacements_identified_as_another_disc() {
    let root = Scratch::dir("dreamcast-other-disc");
    let game = dreamcast(&root);
    for pack in [root.join("MK-51035"), root.join("HD")] {
        let images = if pack.ends_with("HD") {
            pack.join("textures/T-9876_M")
        } else {
            pack.clone()
        };
        fs::create_dir_all(&images).unwrap();
        fs::write(images.join("12345678.png"), png()).unwrap();
        let error = TextureAdapter::Flycast.inspect(&game, &pack).unwrap_err();
        assert!(error.contains("T-1234_M"), "{error}");
    }
}

#[test]
fn textures_for_flycast_keep_product_punctuation_and_normalize_texture_hashes() {
    use rominabox_engine::content::textures::TextureLocation;
    let root = Scratch::dir("textures-dreamcast");
    let game = dreamcast(&root);
    let pack = root.join("HD");
    let nested = pack.join("textures/T-1234_M/Interface");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("00ABC123.PNG"), png()).unwrap();
    image::RgbImage::new(4, 4)
        .save(pack.join("44.jpeg"))
        .unwrap();
    fs::write(pack.join("screenshot.png"), png()).unwrap();
    fs::write(pack.join("ABCDEF01.dds"), dds()).unwrap();
    let drop = rominabox_engine::content::split_drop(&[game.clone(), pack.clone()]).unwrap();
    assert_eq!(drop.rom.as_ref(), Some(&game));
    assert_eq!(drop.texture_pack.as_ref(), Some(&pack));
    let adapter: TextureAdapter = serde_json::from_str("\"flycast\"").unwrap();
    assert_eq!(adapter.location(), TextureLocation::System);
    assert!(!adapter.keeps_zip());
    assert_eq!(TextureAdapter::Pcee2.location(), TextureLocation::Content);
    assert!(TextureAdapter::Pcee2.keeps_zip());
    let plan = adapter.inspect(&game, &pack).unwrap();
    assert_eq!(plan.count, 2);
    assert_eq!(plan.files.len(), 2);
    assert_eq!(
        plan.bytes,
        png().len() as u64 + fs::metadata(pack.join("44.jpeg")).unwrap().len()
    );
    assert_eq!(
        plan.files[0].relative,
        Path::new("dc/textures/T-1234_M/44.jpeg")
    );
    assert_eq!(
        plan.files[1].relative,
        Path::new("dc/textures/T-1234_M/abc123.png")
    );
    fs::write(pack.join("abc123.png"), png()).unwrap();
    assert!(adapter
        .inspect(&game, &pack)
        .unwrap_err()
        .contains("more than one"));
}

fn cartridge(root: &Path, title: &str, order: usize) -> PathBuf {
    let game = root.join(match order {
        1 => "game.z64",
        2 => "game.v64",
        _ => "game.n64",
    });
    let mut data = [b' '; 64];
    data[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
    data[32..32 + title.len()].copy_from_slice(title.as_bytes());
    for block in data.chunks_exact_mut(order) {
        block.reverse();
    }
    fs::write(&game, data).unwrap();
    game
}

#[test]
fn textures_for_gliden64_use_the_internal_title_in_all_three_cartridge_formats() {
    use rominabox_engine::content::textures::TextureLocation;
    let root = Scratch::dir("textures-n64");
    let pack = root.join("Rice");
    let nested = pack.join("UI");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("MY-GAME#12a4bcde#0#2_all.png"), png()).unwrap();
    fs::write(nested.join("my-game#12345678#2#0#$_cibyrgba.png"), png()).unwrap();
    fs::write(nested.join("OTHER#98765432#0#2_all.png"), png()).unwrap();
    fs::write(nested.join("MY-GAME#123#0#2_all.png"), png()).unwrap();
    fs::write(nested.join("MY-GAME_HIRESTEXTURES.htc"), b"unrelated").unwrap();
    let adapter: TextureAdapter = serde_json::from_str("\"glideN64\"").unwrap();
    assert_eq!(adapter.location(), TextureLocation::System);
    let destination = Path::new("Mupen64plus/hires_texture/MY-GAME");
    for order in [1, 2, 4] {
        let game = cartridge(&root, "MY:GAME", order);
        let plan = adapter.inspect(&game, &pack).unwrap();
        assert_eq!(plan.count, 2);
        assert_eq!(
            plan.files[0].relative,
            destination.join("MY-GAME#12345678#2#0#$_ciByRGBA.png")
        );
        assert_eq!(
            plan.files[1].relative,
            destination.join("MY-GAME#12A4BCDE#0#2_all.png")
        );
    }
}

#[test]
fn textures_for_gliden64_require_matching_colour_files_for_alpha_masks() {
    let root = Scratch::dir("textures-rice");
    let game = cartridge(&root, "GAME TITLE", 1);
    let pack = root.join("Rice");
    fs::create_dir(&pack).unwrap();
    fs::write(pack.join("GAME TITLE#11223344#2#0_a.png"), png()).unwrap();
    let adapter = TextureAdapter::GlideN64;
    assert!(adapter
        .inspect(&game, &pack)
        .unwrap_err()
        .contains("colour"));
    image::RgbImage::new(8, 8)
        .save(pack.join("GAME TITLE#11223344#2#0_rgb.bmp"))
        .unwrap();
    assert_eq!(adapter.inspect(&game, &pack).unwrap().files.len(), 2);
}

#[test]
fn unpack_archives_for_loose_cores_and_reject_nonportable_ids() {
    let root = Scratch::dir("textures-unpack");
    let zip = root.join("pack.zip");
    archive(&zip, &[("12345678.png", &png())]);
    let expanded = TextureAdapter::Flycast
        .inspect(&dreamcast(&root), &zip)
        .unwrap();
    assert_eq!(fs::read(&expanded.files[0].source).unwrap(), png());
    let unsafe_game = cartridge(&root, "..\\BAD", 1);
    assert!(TextureAdapter::GlideN64
        .inspect(&unsafe_game, &root)
        .unwrap_err()
        .contains("identify"));
    let game = cartridge(&root, "OTHER", 1);
    assert!(TextureAdapter::GlideN64
        .inspect(&game, &root)
        .unwrap_err()
        .contains("No matching"));
}

#[test]
fn separate_the_pack_before_lookup_in_either_order_or_on_its_own() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let game = game(&root);
    let pack = root.join("HD.zip");
    archive(
        &pack,
        &[("SLUS-25012/replacements/aabbccdd-00001111.png", &png())],
    );
    let manual = root.join("Manual.zip");
    archive(&manual, &[("1-2.png", &png()), ("notes.txt", b"Notes")]);
    let patch = root.join("Disc 1.ips");
    fs::write(&patch, b"PATCHEOF").unwrap();
    let waiting = split_drop(std::slice::from_ref(&pack)).unwrap();
    assert_eq!(
        serde_json::to_value(waiting).unwrap(),
        serde_json::json!({"rom":null, "texturePack":pack, "firmware":[], "added":[]})
    );
    for paths in [
        vec![game.clone(), pack.clone(), patch.clone(), manual.clone()],
        vec![pack.clone(), game.clone(), patch.clone(), manual.clone()],
        vec![game.clone(), patch.clone(), manual.clone(), pack.clone()],
    ] {
        let selection = split_drop(&paths).unwrap();
        assert_eq!(selection.rom.as_ref(), Some(&game));
        assert_eq!(selection.texture_pack.as_ref(), Some(&pack));
        assert_eq!(selection.added, [patch.clone(), manual.clone()]);
    }
    let unchanged = split_drop(&[patch.clone(), manual.clone()]).unwrap();
    assert_eq!(unchanged.rom, Some(patch));
    assert_eq!(unchanged.added, [manual]);
    assert!(unchanged.texture_pack.is_none());
}

#[test]
fn recognise_unpacked_images_and_wrapped_archives_without_claiming_game_folders() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let loose = root.join("HD");
    fs::create_dir_all(loose.join("UI")).unwrap();
    fs::write(loose.join("UI/eeff-abc-r10001000-00000001.dds"), dds()).unwrap();
    let zipped = root.join("More");
    fs::create_dir(&zipped).unwrap();
    archive(&zipped.join("Part.zip"), &[("3-00000023.dds", &dds())]);
    for path in [&loose, &zipped] {
        let drop = split_drop(std::slice::from_ref(path)).unwrap();
        assert_eq!(drop.texture_pack.as_ref(), Some(path));
        assert!(drop.rom.is_none());
    }
    let drop = split_drop(&[loose.clone(), zipped.clone()]).unwrap();
    assert_eq!(drop.texture_pack, Some(loose));
    assert_eq!(drop.additional_texture_packs, vec![zipped]);
    game(&root);
    let folder = root.to_path_buf();
    let drop = split_drop(std::slice::from_ref(&folder)).unwrap();
    assert_eq!(drop.rom, Some(folder));
    assert!(drop.texture_pack.is_none());
}

#[test]
fn refuse_damaged_packs_before_game_lookup_or_adding_other_files() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let game = game(&root);
    let zip = root.join("Broken.zip");
    let mobile = root.join("Other.tar.zst");
    let folder = root.join("HD");
    let image = "replacements/aabbccdd-00001111.png";
    archive(&zip, &[(image, b"broken")]);
    fs::create_dir_all(folder.join("replacements")).unwrap();
    fs::write(folder.join(image), b"broken").unwrap();
    fs::write(&mobile, b"unrelated file").unwrap();
    for path in [zip, folder, mobile] {
        for paths in [
            vec![path.clone()],
            vec![game.clone(), path.clone()],
            vec![path.clone(), game.clone()],
        ] {
            let message = split_drop(&paths).unwrap_err();
            assert!(message.contains("texture"), "{message}");
        }
    }
}

#[test]
fn a_zipped_game_with_extra_images_is_still_a_game() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let zip = root.join("Game.zip");
    archive(
        &zip,
        &[("Game.nes", b"NES"), ("aabbccdd-00001111.png", &png())],
    );
    let drop = split_drop(std::slice::from_ref(&zip)).unwrap();
    assert_eq!(drop.rom, Some(zip));
    assert!(drop.texture_pack.is_none());
}

#[test]
fn ordinary_archives_and_unrecognized_images_remain_other_files() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let game = game(&root);
    let docs = root.join("HD Textures.zip");
    archive(
        &docs,
        &[("cover.png", &png()), ("aabbccdd-00001111.png", b"notes")],
    );
    let images = root.join("Images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("aabbccdd.png"), png()).unwrap();
    fs::write(images.join("MY-GAME#12a4bcde#0#2_cover.png"), png()).unwrap();
    let drop = split_drop(&[game.clone(), docs.clone(), images.clone()]).unwrap();
    assert_eq!(drop.rom, Some(game));
    assert_eq!(drop.added, [docs.clone(), images.clone()]);
    assert!(drop.texture_pack.is_none());

    // A real Rice suffix identifies a Nintendo 64 pack even before game lookup.
    fs::write(images.join("MY-GAME#12a4bcde#0#2_all.png"), png()).unwrap();
    let drop = split_drop(&[docs.clone(), images.clone()]).unwrap();
    assert_eq!(drop.rom, Some(docs));
    assert_eq!(drop.texture_pack, Some(images));
}

#[test]
fn the_cli_combines_a_drop_with_chosen_options_and_checks_the_disc() {
    use rominabox_engine::builder::{complete_export, complete_game};
    use rominabox_engine::enhancements::Setting;
    use serde_json::json;
    let root = Scratch::dir("texture-drop");
    let game = game(&root);
    let pack = root.join("HD.zip");
    let manual = root.join("Manual.zip");
    archive(&pack, &[("abc-00000023.png", &png())]);
    archive(&manual, &[("contents.txt", b"Notes")]);
    let request = |first: &Path, added: &[PathBuf]| {
        json!({
            "rom": first, "system":"ps2", "title":"Test", "target":"windows",
            "files":{"added":added, "leftOut":["fix.ips"]},
            "enhancements":{"choices":{"resolution":"6"}}, "online":false,
            "runtimeKit":root.join("kit"), "outputDir":root.join("out"), "coreCache":null
        })
        .as_object()
        .unwrap()
        .clone()
    };
    let project = complete_game(request(&pack, &[game.clone(), manual.clone()]))
        .unwrap()
        .request;
    let export = complete_export(request(&game, &[manual.clone(), pack.clone()]))
        .unwrap()
        .request
        .game;
    for selected in [project, export] {
        assert_eq!(selected.rom, game);
        assert_eq!(selected.files.added, [manual.clone()]);
        assert_eq!(selected.files.left_out, ["fix.ips"]);
        assert_eq!(selected.enhancements.texture_pack.as_ref(), Some(&pack));
        assert_eq!(selected.enhancements.choices[&Setting::Resolution], "6");
    }
    let missing = complete_game(request(&pack, &[])).err().unwrap();
    assert!(missing.contains("Choose the game"), "{missing}");
    let other = root.join("SLUS-25013.zip");
    fs::copy(&pack, &other).unwrap();
    let mismatch = complete_game(request(&game, &[other])).err().unwrap();
    assert!(mismatch.contains("SLUS-25012"), "{mismatch}");
}

#[test]
fn a_readme_in_a_folder_of_textures_is_not_a_mega_drive_game() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let pack = root.join("HD");
    fs::create_dir(&pack).unwrap();
    fs::write(pack.join("README.md"), "# Installation").unwrap();
    fs::write(pack.join("aabbccdd-00001111.png"), png()).unwrap();
    let drop = split_drop(std::slice::from_ref(&pack)).unwrap();
    assert_eq!(drop.texture_pack, Some(pack));
    assert!(drop.rom.is_none());
}

#[test]
fn when_the_pack_comes_first_the_game_can_follow_an_extra_file() {
    use rominabox_engine::content::split_drop;
    let root = Scratch::dir("texture-drop");
    let game = game(&root);
    let pack = root.join("HD.zip");
    archive(&pack, &[("abc-00000023.png", &png())]);
    let manual = root.join("Manual.zip");
    archive(&manual, &[("notes.txt", b"Notes")]);
    let drop = split_drop(&[pack.clone(), manual.clone(), game.clone()]).unwrap();
    assert_eq!(drop.rom, Some(game));
    assert_eq!(drop.added, [manual]);
    assert_eq!(drop.texture_pack, Some(pack));
}

#[test]
fn offer_loose_dreamcast_packs_for_single_and_combined_exports() {
    use rominabox_engine::enhancements::Query;
    use serde_json::{from_value, json, to_value};
    let root = Scratch::dir("dreamcast-options");
    let game = dreamcast(&root);
    let pack = root.join("HD");
    fs::create_dir(&pack).unwrap();
    fs::write(pack.join("0123abcd.png"), png()).unwrap();
    for (target, intel, both) in [
        ("macos", false, false),
        ("macos", true, false),
        ("windows", false, false),
        ("macos", false, true),
        ("windows", true, true),
    ] {
        let q: Query = from_value(json!({
            "system":"dreamcast", "target":target, "intelMacs":intel, "bothPlatforms":both,
            "pack":{"rom": game, "path":pack},
        }))
        .unwrap();
        let result = to_value(q.check().unwrap()).unwrap();
        assert_eq!(
            result["textures"],
            json!({"acceptsZip":true,"accepts7z":true,"images":1})
        );
        assert!(result["controls"].as_array().unwrap().iter().any(|c| {
            c["key"] == "precache" && c["group"] == "textures" && c["default"] == "disabled"
        }));
    }
}

#[test]
fn gamecube_selects_the_right_region_for_a_folder_drop() {
    use rominabox_engine::content::textures::TextureLocation;
    let root = Scratch::dir("dolphin-pack");
    let pack = root.join("Textures");
    let name = "tex1_64x64_m_1234567890abcdef_14.png";
    let mut disc = [0; 32];
    disc[..6].copy_from_slice(b"GAMP01");
    disc[28..].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    let game = root.join("title.gcm");
    fs::write(&game, disc).unwrap();
    let adapter = TextureAdapter::Dolphin;
    assert_eq!(adapter.location(), TextureLocation::Saves);
    assert!(!adapter.keeps_zip());
    for id in ["GAME01", "GAM", "GAMP01"] {
        let sub = pack.join(id).join("GUI");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(name), png()).unwrap();
        if id == "GAME01" {
            assert!(adapter.inspect(&game, &pack).is_err());
            continue;
        }
        let plan = adapter.inspect(&game, &pack).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].source, sub.join(name));
        assert_eq!(
            plan.files[0].relative,
            Path::new("User/Load/Textures/GAMP01").join(name)
        );
    }
    let rvz = root.join("title.rvz");
    let mut header = vec![0; 0x58];
    header[..4].copy_from_slice(b"RVZ\x01");
    header.extend_from_slice(&disc);
    fs::write(&rvz, header).unwrap();
    let rice = root.join("Rice");
    fs::create_dir(&rice).unwrap();
    fs::write(rice.join("TITLE#12a4bcde#0#2_all.png"), png()).unwrap();
    let cart = cartridge(&root, "TITLE", 1);
    for (system, game, folder) in [
        ("gamecube", game, &pack),
        ("gamecube", rvz, &pack),
        ("n64", cart, &rice),
    ] {
        for order in [
            [game.clone(), folder.clone()],
            [folder.clone(), game.clone()],
        ] {
            let drop = rominabox_engine::content::split_drop(&order).unwrap();
            assert_eq!(drop.texture_pack.as_ref(), Some(folder));
            assert_eq!(drop.rom.as_ref(), Some(&game));
        }
        for target in ["windows", "macos"] {
            let query: rominabox_engine::enhancements::Query =
                serde_json::from_value(serde_json::json!({
                    "system":system,"target":target,"pack":{"rom":game,"path":folder}
                }))
                .unwrap();
            let checked = serde_json::to_value(query.check().unwrap()).unwrap();
            assert_eq!(checked["textures"]["images"], 1);
        }
    }
    fs::write(pack.join("GAMP01/GUI").join(name), b"incomplete").unwrap();
    assert!(adapter.inspect(&root.join("title.gcm"), &pack).is_err());
}

#[test]
fn seven_zip_images_go_to_the_game_and_unsafe_names_are_rejected() {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
    let root = Scratch::dir("seven-zip");
    let disc = game(&root);
    let path = root.join("replacements.7z");
    let write = |name: &str| {
        let mut archive = ArchiveWriter::create(&path).unwrap();
        archive
            .push_archive_entry(ArchiveEntry::new_file(name), Some(Cursor::new(png())))
            .unwrap();
        archive.finish().unwrap();
    };
    write("SLUS-25012/replacements/aabbccdd-00001111.png");
    let drop = rominabox_engine::content::split_drop(&[path.clone(), disc.clone()]).unwrap();
    assert_eq!(drop.texture_pack.as_ref(), Some(&path));
    let plan = TextureAdapter::Pcee2.inspect(&disc, &path).unwrap();
    let staged = plan.files[0].source.clone();
    assert_eq!(fs::read(&staged).unwrap(), png());
    assert_eq!(
        plan.files[0].relative,
        Path::new("textures/SLUS-25012/replacements/aabbccdd-00001111.png")
    );
    std::mem::drop(plan);
    assert!(!staged.exists());
    write("../aabbccdd-00001111.png");
    assert!(TextureAdapter::Pcee2
        .inspect(&disc, &path)
        .unwrap_err()
        .contains("Unsafe"));
}
