//! Predict the Windows layout while editing a game. At export we check
//! the actual staged files and enforce the limit again while packing.

use super::{
    enhancements, export_core, kit_file, shipped_cores, windows_pack, ContentLayout, ExportRequest,
    ExportTarget, Target,
};
use crate::content::{self, Staging};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use windows_pack::ProgramBudget;

/// Whether to offer installation settings for this export. Specify the
/// Windows kit when building both versions. Allow for any missing kit
/// and core without downloading them.
pub fn expected_folder(request: &ExportRequest) -> Result<bool, String> {
    let game = &request.game;
    if (game.target != ExportTarget::Windows && !game.both_platforms) || !game.rom.is_file() {
        return Ok(false);
    }
    if game.windows_content.layout == ContentLayout::Folder {
        return Ok(true);
    }
    if crate::systems::find(&game.system).is_none() {
        return Ok(false);
    }
    if game.target == ExportTarget::Windows {
        return estimate(request, windows_pack::PROGRAM_LIMIT);
    }
    let mut windows = request.clone();
    windows.game.target = ExportTarget::Windows;
    estimate(&windows, windows_pack::PROGRAM_LIMIT)
}

fn known_size(path: &Path, fallback: u64) -> u64 {
    fs::metadata(path)
        .ok()
        .filter(|info| info.is_file())
        .map_or(fallback, |info| info.len())
}

fn estimate(request: &ExportRequest, limit: u64) -> Result<bool, String> {
    const TARGET: Target = Target::WindowsX86_64;
    let game = &request.game;
    let kit = &request.runtime_kit;
    let kit_size = |role: &str, fallback| {
        if kit.as_os_str().is_empty() {
            fallback
        } else {
            known_size(&kit.join(kit_file(TARGET, role)), fallback)
        }
    };
    let mut budget = ProgramBudget::new(kit_size("launcher", 2 << 20));
    budget.reserve(kit_size("player", 24 << 20), 32);
    let core = export_core(request, &[TARGET]).map_err(|error| error.sentence())?;
    const MISSING_CORE: u64 = 64 << 20;
    let core_size =
        if request.core.is_some() || !kit.as_os_str().is_empty() || request.core_cache.is_some() {
            shipped_cores(request, core.as_ref(), &[TARGET])
                .first()
                .map(|(_, file)| known_size(file, MISSING_CORE))
        } else {
            None
        };
    budget.reserve(core_size.unwrap_or(MISSING_CORE), 32);
    // Allow for the menu, generated icons, notices, config and recipe
    // without rendering the design or preparing any artwork.
    budget.reserve(16 << 20, 0);
    if crate::systems::find(&game.system)
        .and_then(|s| s.automatic_firmware(&game.firmware))
        .is_some()
    {
        budget.reserve(super::firmware::MAX_BYTES, 64);
    }
    for path in game
        .firmware
        .iter()
        .chain(game.shaders.custom.iter().map(|s| &s.path))
    {
        budget.reserve(known_size(path, 0), path.as_os_str().len());
    }

    for file in &game.enhancements.patch_files {
        // The selected commands appear both on disk and in the update recipe.
        budget.reserve_files((file.text.len() as u64).saturating_mul(2), 2, 128);
    }
    let merge = !game.enhancements.additional_texture_packs.is_empty();
    for (pack, convert) in game.enhancements.packs() {
        let adapter = crate::enhancements::for_game(&game.system, TARGET)?
            .textures
            .ok_or("This game doesn't support HD textures.")?;
        let mut reserve = |file: &Path, name_bytes: usize| -> Result<(), String> {
            if let Some((bytes, count)) = adapter.archive_size(file, merge, convert)? {
                budget.reserve_files(bytes, count, 256);
            } else {
                budget.reserve(known_size(file, 0), name_bytes);
            }
            Ok(())
        };
        if pack.is_dir() {
            for (name, path) in windows_pack::files(pack, pack)
                .map_err(|_| "We couldn't check the size of the HD textures.")?
            {
                reserve(&path, name.len() + 64)?;
            }
        } else if adapter.converts(pack) {
            let plan = adapter.inspect(&game.rom, pack)?;
            budget.reserve_files(plan.bytes, plan.count, 256);
        } else {
            reserve(pack, 96)?;
        }
    }

    let (content, patches) = content::collect_for_size(&game.rom, &game.system, &game.files)?;
    for patch in &patches {
        budget.reserve(known_size(patch, 0), patch.as_os_str().len());
    }
    if patches.is_empty() {
        if let Some(core) = &core {
            let profile = crate::enhancements::profile(core.core, TARGET);
            if enhancements::conversion(request, &profile, &content, || Ok(budget.staged()))
                .map_err(|error| error.sentence())?
                .is_some()
            {
                return Ok(false);
            }
        }
    }
    for file in &content.files {
        let name_bytes = file.relative.as_os_str().len() + "Resources/content/".len();
        if game.files.decompress
            && !patches.is_empty()
            && file
                .source
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("chd"))
        {
            if let Ok(disc) = crate::chd_disc::read(&file.source, "preview") {
                budget.reserve(disc.bytes(), name_bytes);
                continue;
            }
        }
        match &file.staging {
            Staging::Bytes(bytes) => budget.reserve(bytes.len() as u64, name_bytes),
            Staging::Copy => budget
                .file(&file.source, name_bytes)
                .map_err(|e| e.sentence())?,
            Staging::Unpacked(disc) => budget.reserve(disc.disc.bytes(), name_bytes),
            Staging::Patched(_) => budget.reserve(known_size(&file.source, 0), name_bytes),
        }
    }
    budget
        .fits(limit, &AtomicBool::new(false))
        .map(|fits| !fits)
        .map_err(|error| error.sentence())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rominabox_scratch::Scratch;
    use serde_json::json;

    #[test]
    fn count_the_kit_and_texture_pack_and_sample_raw_game_files() {
        let root = Scratch::dir("rominabox-layout-preview");
        let mut request: ExportRequest = serde_json::from_value(json!({
            "title": "Sample",
            "system": "ps2",
            "target": "windows",
            "rom": root.join("Disc.chd"),
            "outputDir": root.join("out"),
            "runtimeKit": root.join("kit"),
            "core": root.join("sample.dll"),
        }))
        .unwrap();
        for role in ["player", "launcher"] {
            let path = request
                .runtime_kit
                .join(kit_file(Target::WindowsX86_64, role));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"kit").unwrap();
        }
        fs::write(request.core.as_ref().unwrap(), b"core").unwrap();
        // Keep the 64 MiB sampling threshold and reduce only the available space.
        const LIMIT: u64 = 76 << 20;
        fs::File::create(&request.game.rom)
            .unwrap()
            .set_len(64 << 20)
            .unwrap();
        assert!(estimate(&request, LIMIT).unwrap());
        let iso = root.join("Disc.iso");
        fs::rename(&request.game.rom, &iso).unwrap();
        request.game.rom = iso;
        assert!(!estimate(&request, LIMIT).unwrap());
        let pack = root.join("textures.zip");
        fs::File::create(&pack).unwrap().set_len(32 << 20).unwrap();
        request.game.enhancements.texture_pack = Some(pack);
        assert!(estimate(&request, LIMIT).unwrap());
        let loose = root.join("textures");
        fs::create_dir_all(loose.join("replacements")).unwrap();
        fs::rename(
            request.game.enhancements.texture_pack.as_ref().unwrap(),
            loose.join("replacements/image.dds"),
        )
        .unwrap();
        request.game.enhancements.texture_pack = Some(loose);
        assert!(estimate(&request, LIMIT).unwrap());
        request.game.enhancements.texture_pack = None;
        let patch = root.join("Other.ips");
        fs::File::create(&patch).unwrap().set_len(32 << 20).unwrap();
        assert!(!estimate(&request, LIMIT).unwrap());
        request.game.files.added.push(patch);
        assert!(estimate(&request, LIMIT).unwrap());
        request.game.files.added.clear();
        request.runtime_kit.clear();
        assert!(estimate(&request, LIMIT).unwrap());
    }
}
