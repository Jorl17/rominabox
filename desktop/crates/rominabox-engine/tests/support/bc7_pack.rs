use super::{disc_game, export_game, workspace, AtomicBool};
use rominabox_engine::projects::{
    open_project, save_project, ProjectOpenRequest, ProjectSaveRequest,
};
use std::fs::{self, File};
use std::io::{Read, Write};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

// A non-square image with two adjacent blocks and a full chain down to 1x1.
fn dds() -> Vec<u8> {
    let mut bytes = vec![0; 148];
    bytes[..4].copy_from_slice(b"DDS ");
    for (i, n) in [
        (4, 124u32),
        (8, 0xa1007),
        (12, 4),
        (16, 8),
        (20, 32),
        (28, 4),
        (76, 32),
        (80, 4),
        (108, 0x401008),
        (128, 98),
        (132, 3),
        (140, 1),
    ] {
        bytes[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    bytes[84..88].copy_from_slice(b"DX10");
    let colors = [
        [248, 32, 0, 128],
        [0, 248, 32, 255],
        [0, 0, 248, 255],
        [0, 248, 32, 255],
        [248, 32, 0, 128],
    ];
    for color in colors {
        let data = color.repeat(16);
        let block = intel_tex_2::bc7::compress_blocks(
            &intel_tex_2::bc7::alpha_basic_settings(),
            &intel_tex_2::RgbaSurface {
                width: 4,
                height: 4,
                stride: 16,
                data: &data,
            },
        );
        bytes.extend(block);
    }
    bytes
}

fn verify(input: &[u8], output: &[u8]) {
    assert_eq!(&output[84..88], b"DXT5");
    assert_eq!(&output[..84], &input[..84]);
    assert_eq!(output.len(), 128 + 5 * 16);
    for (before, after) in input[148..]
        .chunks_exact(16)
        .zip(output[128..].chunks_exact(16))
    {
        let (mut original, mut converted) = ([0; 64], [0; 64]);
        bcdec_rs::bc7(before, &mut original, 16);
        bcdec_rs::bc3(after, &mut converted, 16);
        for (a, b) in original.into_iter().zip(converted) {
            assert!(a.abs_diff(b) <= 9, "{a} became {b}");
        }
    }
}

#[test]
fn bc7_zip_project_keeps_original_and_only_converts_requested_images_on_export() {
    let root = workspace();
    let mut request = disc_game(&root);
    let source = root.join("HD.zip");
    let mut zip = ZipWriter::new(File::create(&source).unwrap());
    let original = dds();
    let image = "replacements/abc-00001111.dds";
    zip.start_file(image, SimpleFileOptions::default()).unwrap();
    zip.write_all(&original).unwrap();
    zip.start_file("notes.txt", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"unchanged").unwrap();
    zip.finish().unwrap();
    let input = fs::read(&source).unwrap();
    request.game.enhancements.texture_pack = Some(source.clone());
    request.game.enhancements.convert_bc7 = true;
    let archive_path = root.join("project.rominabox");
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
    assert!(request.game.enhancements.convert_bc7);
    let cancel = AtomicBool::new(false);
    let err = export_game(&request, &cancel, |event| {
        if event.message.contains("Converting HD textures") {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
    export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let data = request
        .output_dir
        .join("Hotkey Isolation Data/textures/SLUS-25012.zip");
    let mut out = ZipArchive::new(File::open(data).unwrap()).unwrap();
    let mut encoded = Vec::new();
    out.by_name(image)
        .unwrap()
        .read_to_end(&mut encoded)
        .unwrap();
    verify(&original, &encoded);
    assert_eq!(
        std::io::read_to_string(out.by_name("notes.txt").unwrap()).unwrap(),
        "unchanged"
    );
    assert_eq!(fs::read(&source).unwrap(), input);
    assert_eq!(
        fs::read(
            request
                .game
                .enhancements
                .texture_pack
                .unwrap()
                .join("textures/SLUS-25012.zip")
        )
        .unwrap(),
        input
    );
}

#[cfg(target_os = "macos")]
#[test]
fn bc7_gamecube_export_requires_opt_in_and_keeps_mipmaps() {
    let root = workspace();
    let kit = super::export_fixture::fixture_kit(&root);
    fs::copy(
        kit.join("cores/genesis_plus_gx_libretro.dylib"),
        kit.join("cores/dolphin_libretro.dylib"),
    )
    .unwrap();
    fs::write(kit.join("licenses/dolphin.txt"), "Test licence").unwrap();
    let mut request = super::export_request_from(&root, kit);
    request.game.system = "gamecube".into();
    request.game.target = super::ExportTarget::Macos;
    request.game.intel_macs = false;
    request.game.rom = root.join("disc.gcm");
    let mut disc = [0; 32];
    disc[..6].copy_from_slice(b"GAMP01");
    disc[28..].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    fs::write(&request.game.rom, disc).unwrap();
    let pack = root.join("HD");
    fs::create_dir(&pack).unwrap();
    let name = "tex1_8x4_m_1234567890abcdef_14.dds";
    let original = dds();
    fs::write(pack.join(name), &original).unwrap();
    request.game.enhancements.texture_pack = Some(pack.clone());
    for convert in [false, true] {
        request.game.enhancements.convert_bc7 = convert;
        request.replace = convert;
        let result = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
        let data = fs::read(
            result
                .app_path
                .join("Contents/Resources/content/textures/GAMP01")
                .join(name),
        )
        .unwrap();
        if convert {
            verify(&original, &data)
        } else {
            assert_eq!(original, data)
        }
    }
    let secondary = root.join("Interface.zip");
    let mut zip = ZipWriter::new(File::create(&secondary).unwrap());
    let other = "tex1_8x4_m_abcdef0123456789_14.dds";
    zip.start_file(format!("GAMP01/{other}"), SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&original).unwrap();
    zip.finish().unwrap();
    let drop = rominabox_engine::content::split_drop(&[
        secondary.clone(),
        request.game.rom.clone(),
        pack.clone(),
    ])
    .unwrap();
    assert_eq!(drop.texture_pack, Some(secondary.clone()));
    assert_eq!(drop.additional_texture_packs, [pack.clone()]);
    request.game.enhancements.additional_texture_packs.push(
        rominabox_engine::enhancements::PackChoice {
            path: secondary,
            convert_bc7: false,
        },
    );
    let result = export_game(&request, &AtomicBool::new(false), |_| {}).unwrap();
    let directory = result
        .app_path
        .join("Contents/Resources/content/textures/GAMP01");
    verify(&original, &fs::read(directory.join(name)).unwrap());
    assert_eq!(original, fs::read(directory.join(other)).unwrap());
    assert_eq!(fs::read(pack.join(name)).unwrap(), original);
}
