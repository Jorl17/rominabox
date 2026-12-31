//! Locate only the PCSX2 files relevant to this disc. Keep their contents
//! inside the engine, where we select the settings suitable for export.

use serde::Serialize;
use std::path::{Path, PathBuf};

mod disc;
pub(super) use disc::identify;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum GameOrigin {
    Matched,
    Legacy,
    Selected,
    NotFound,
    UnknownDisc,
}

pub(crate) struct Files {
    pub(crate) root: Option<PathBuf>,
    pub(crate) global: Option<String>,
    pub(crate) game: Option<String>,
    pub(crate) origin: GameOrigin,
}

fn default_root() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = dirs::document_dir();
    #[cfg(target_os = "macos")]
    let base = dirs::data_dir();
    #[cfg(target_os = "linux")]
    let base = dirs::config_dir();
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let base: Option<PathBuf> = None;
    base.map(|path| path.join("PCSX2"))
}

use super::import::{read, INI_LIMIT, UNREADABLE};

pub(super) fn configured_folder(root: &Path, value: &str) -> Result<PathBuf, String> {
    let path = value
        .trim_start_matches('\u{feff}')
        .trim()
        .replace('\\', "/");
    // Never initiate a network connection to a share named in a settings file.
    if path.starts_with("//") {
        return Err("Choose a local PCSX2 settings file.".into());
    }
    Ok(root.join(path))
}

/// A selected INI stands alone. Otherwise use the selected PCSX2 data
/// folder or the platform default. Resolve relative GameSettings paths
/// against the data root, as in EmuFolders::LoadConfig.
pub(crate) fn discover(
    disc: &Path,
    folder: Option<&Path>,
    game_ini: Option<&Path>,
    game_settings_path: fn(&str) -> Option<String>,
) -> Result<Files, String> {
    discover_edition(disc, folder, game_ini, game_settings_path, None)
}

/// Installed games carry an edition identifier so the original disc need
/// not still be on the computer that opens the editor.
pub(super) fn discover_edition(
    disc: &Path,
    folder: Option<&Path>,
    game_ini: Option<&Path>,
    game_settings_path: fn(&str) -> Option<String>,
    edition: Option<&str>,
) -> Result<Files, String> {
    if let Some(selected) = game_ini {
        if !selected
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("ini"))
        {
            return Err("Choose a PCSX2 settings file (.ini).".into());
        }
        let text = read(selected, INI_LIMIT)?.ok_or(UNREADABLE)?;
        let global = selected
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("PCSX2.ini"));
        let (global, game) = if global {
            (Some(text), None)
        } else {
            (None, Some(text))
        };
        return Ok(Files {
            root: None,
            global,
            game,
            origin: GameOrigin::Selected,
        });
    }
    let root = match folder {
        Some(dir) => match read(&dir.join("portable.txt"), 4096)? {
            Some(relative) => configured_folder(dir, &relative)?,
            None => dir.to_owned(),
        },
        None => default_root().ok_or("Choose your PCSX2 folder.")?,
    };
    let global = read(&root.join("inis/PCSX2.ini"), INI_LIMIT)?;
    let mut files = Files {
        root: Some(root.clone()),
        global,
        game: None,
        origin: GameOrigin::NotFound,
    };
    let saved = edition.and_then(|id| {
        let (serial, crc) = id.split_once('_')?;
        if serial.is_empty() || serial.len() > 64 || crc.len() != 8
            || !serial.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !crc.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some((serial.to_owned(), u32::from_str_radix(crc, 16).ok()?))
    });
    let Some((serial, crc)) = saved.or_else(|| disc::identify(disc)) else {
        files.origin = GameOrigin::UnknownDisc;
        return Ok(files);
    };
    let configured = files.global.as_deref().and_then(game_settings_path);
    let game_dir = configured_folder(&root, configured.as_deref().unwrap_or("gamesettings"))?;
    // Use the same priority as VMManager::UpdateGameSettingsLayer. A
    // different revision of the same serial can have different settings.
    for (name, origin) in [
        (format!("{serial}_{crc:08X}.ini"), GameOrigin::Matched),
        (format!("{crc:08X}.ini"), GameOrigin::Legacy),
    ] {
        if let Some(text) = read(&game_dir.join(name), INI_LIMIT)? {
            files.game = Some(text);
            files.origin = origin;
            break;
        }
    }
    Ok(files)
}
