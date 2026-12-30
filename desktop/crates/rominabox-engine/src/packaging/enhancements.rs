//! Apply a validated selection before writing the launch plan or measuring
//! a package. Keep supplemental files separate from patches and playlists.
use super::{
    app_files, check_cancelled, emit, windows_pack, ContentLayout, ErrorStage, ExportError,
    ExportProgress, ExportRequest, ExportStage, ExportTarget,
};
use crate::content::{conversion::Conversion, ContentSet};
use crate::enhancements::Profile;
use crate::launch_contract::shipped;
use crate::systems::Core;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn invalid(message: impl Into<String>) -> ExportError {
    ExportError::new(ErrorStage::Validate, message.into())
}

pub(super) fn configure(
    request: &ExportRequest,
    core: &Core,
    profile: &Profile,
    resources: &Path,
) -> Result<(), ExportError> {
    let applied = profile.apply_to_game(&request.game.enhancements, &request.game.rom).map_err(invalid)?;
    let mut configured = core.clone();
    for option in applied.options {
        configured.pixels.retain(|p| p.key != option.key);
        configured.pixels.push(option);
    }
    app_files::stage_pixel_options(&configured, &resources.join(shipped!(CoreOptions).0))?;
    if let Some((filename, settings)) = applied.game_settings {
        let dir = resources.join(shipped!(Pcee2GameSettings).0);
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join(filename), settings))
            .map_err(|error| ExportError::io(ErrorStage::Configure, &dir, error))?;
    }
    if !applied.ini.is_empty() {
        let dir = resources.join(shipped!(Pcee2Settings).0);
        fs::create_dir_all(&dir)
            .and_then(|_| fs::write(dir.join("PCSX2.ini"), applied.ini))
            .map_err(|error| ExportError::io(ErrorStage::Configure, &dir, error))?;
    }
    Ok(())
}

/// Stage a pack inside the game content, then record its new location in
/// the recipe so a later runtime update needs no original files.
pub(super) fn textures(
    request: &ExportRequest,
    profile: &Profile,
    content: &ContentSet,
    root: &Path,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(ExportProgress),
) -> Result<Option<PathBuf>, ExportError> {
    let Some(pack) = &request.game.enhancements.texture_pack else {
        return Ok(None);
    };
    let adapter = profile
        .textures
        .ok_or_else(|| invalid("This game doesn't support HD textures."))?;
    check_cancelled(cancelled)?;
    let pack = adapter.inspect(&request.game.rom, pack).map_err(invalid)?;
    let parent = content.entrypoint.parent().unwrap_or(Path::new(""));
    let mut taken: HashSet<_> = content
        .files
        .iter()
        .flat_map(|f| f.written())
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect();
    let pack_root = match adapter.mapping() {
        Some(mapping) => {
            if taken.iter().any(|name| Path::new(name).starts_with(mapping.source)) {
                return Err(invalid("The game already contains a folder for HD textures."));
            }
            PathBuf::from(mapping.source)
        }
        None => parent.join("textures"),
    };
    if let Some(conversion) = pack.conversion {
        let relative = parent.join(&conversion.directory);
        let key = relative.to_string_lossy().to_lowercase();
        if taken
            .iter()
            .any(|name| Path::new(name).starts_with(&key) || Path::new(&key).starts_with(name))
        {
            return Err(invalid(
                "The game already contains a file in the HD texture folder. Choose a single pack.",
            ));
        }
        let destination = root.join(relative);
        let directory = destination.parent().unwrap();
        fs::create_dir_all(directory)
            .map_err(|error| ExportError::io(ErrorStage::Stage, directory, error))?;
        let result = conversion.convert(&destination, |done| {
            if done.is_multiple_of(100) {
                emit(
                    progress,
                    ExportStage::Stage,
                    0.10 + 0.08 * done as f32 / pack.count as f32,
                    &format!("Converting HD textures ({done} of {})", pack.count),
                );
            }
            if check_cancelled(cancelled).is_err() {
                std::ops::ControlFlow::Break(())
            } else {
                std::ops::ControlFlow::Continue(())
            }
        });
        check_cancelled(cancelled)?;
        result.map_err(|message| ExportError::new(ErrorStage::Stage, message))?;
    }
    for mut file in pack.files {
        check_cancelled(cancelled)?;
        file.relative = match adapter.mapping() {
            Some(mapping) => pack_root.join(file.relative.strip_prefix(mapping.directory)
                .map_err(|_| invalid("A texture is outside the game's texture folder."))?),
            None => parent.join(&file.relative),
        };
        if !taken.insert(file.relative.to_string_lossy().to_lowercase()) {
            return Err(invalid(
                "A texture has the same name as another game file. Choose a different pack.",
            ));
        }
        app_files::copy_content_file(&file, root)?;
    }
    Ok(Some(Path::new("content").join(pack_root)))
}

/// Only use a tool installed with the authoring application. A game or
/// project may never supply the path to a program to run during export.
fn converter() -> Option<PathBuf> {
    let name = format!("chdman{}", std::env::consts::EXE_SUFFIX);
    let executable = std::env::current_exe().ok()?;
    let bin = executable.parent()?;
    let mut roots = vec![bin.join("authoring-tools")];
    if bin.file_name() == Some(std::ffi::OsStr::new("bin")) {
        roots.push(bin.parent()?.join("authoring-tools"));
    }
    if cfg!(target_os = "macos") {
        roots.push(bin.join("../Resources/authoring-tools"));
    }
    #[cfg(debug_assertions)]
    if let Some(host) = crate::target::Target::host() {
        roots.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../work/authoring-tools")
                .join(host.key()),
        );
    }
    roots
        .into_iter()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
}

fn allowance(limit: u64, staged: u64) -> u64 {
    // Leave room for the pack index, icon, launcher details, recipe and
    // sampling uncertainty, even when a large archive has already been staged.
    (limit - limit / 10)
        .saturating_sub(staged)
        .saturating_sub(16 << 20)
}

pub(super) fn stage(
    request: &ExportRequest,
    profile: &Profile,
    mut content: ContentSet,
    app: &Path,
    root: &Path,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(ExportProgress),
) -> Result<ContentSet, ExportError> {
    if let Some((tool, plan, available)) =
        conversion(request, profile, &content, || app_files::tree_size(app))?
    {
        let converted = plan.convert(
            &tool,
            app.parent().unwrap(),
            available,
            cancelled,
            |fraction| {
                emit(
                    progress,
                    ExportStage::Stage,
                    0.56 + fraction * 0.10,
                    "Compressing and checking the disc",
                )
            },
        )?;
        if let Some(game) = converted {
            content = game;
        }
    }
    for file in &content.files {
        check_cancelled(cancelled)?;
        app_files::copy_content_file(file, root)?;
    }
    Ok(content)
}

pub(super) fn conversion(
    request: &ExportRequest,
    profile: &Profile,
    content: &ContentSet,
    staged: impl FnOnce() -> Result<u64, ExportError>,
) -> Result<Option<(PathBuf, Conversion, u64)>, ExportError> {
    if request.game.target != ExportTarget::Windows
        || request.game.windows_content.layout != ContentLayout::Automatic
        || profile.conversion.is_empty()
    {
        return Ok(None);
    }
    let Some(tool) = converter() else {
        return Ok(None);
    };
    let Some(plan) = Conversion::plan(content, &profile.conversion)? else {
        return Ok(None);
    };
    let available = allowance(windows_pack::PROGRAM_LIMIT, staged()?);
    Ok(needs_conversion(&plan, available)?.then_some((tool, plan, available)))
}

fn needs_conversion(plan: &Conversion, available: u64) -> Result<bool, ExportError> {
    Ok(available > 0 && plan.source_bytes() > available && plan.estimated_bytes()? <= available)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{collect_for, conversion::DiscFormat};

    #[test]
    fn count_the_track_even_when_the_sheet_is_tiny() {
        let root = rominabox_scratch::Scratch::dir("rominabox-track-space");
        let cue = root.join("Disc.cue");
        fs::write(
            &cue,
            b"FILE \"Track.bin\" BINARY\n TRACK 01 MODE1/2352\n INDEX 01 00:00:00\n",
        )
        .unwrap();
        fs::write(root.join("Track.bin"), vec![0; 2352 * 400]).unwrap();
        let content = collect_for(&cue, Some("ps1")).unwrap();
        let plan = Conversion::plan(&content, &[DiscFormat::CdCue])
            .unwrap()
            .unwrap();
        assert!(!needs_conversion(&plan, 2352 * 400).unwrap());
        assert!(!needs_conversion(&plan, 0).unwrap());
        assert!(!needs_conversion(&plan, 100).unwrap());
        let space = 500_000;
        assert!(plan.estimated_bytes().unwrap() < space);
        assert!(
            needs_conversion(&plan, space).unwrap(),
            "the track exceeds available space"
        );
    }
}
