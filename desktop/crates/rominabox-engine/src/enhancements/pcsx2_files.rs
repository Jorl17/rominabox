//! Locate only the PCSX2 files relevant to this disc. Keep their contents
//! inside the engine, where we select the settings suitable for export.

use serde::Serialize;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

mod disc;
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

const INI_LIMIT: u64 = 2 * 1024 * 1024;
const UNREADABLE: &str = "We couldn't read the PCSX2 settings. Choose another settings file.";

fn read(path: &Path, limit: u64) -> Result<Option<String>, String> {
    match fs::metadata(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(info) if info.is_file() && info.len() <= limit => {}
        _ => return Err(UNREADABLE.into()),
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_string(&mut text))
        .map_err(|_| UNREADABLE)?;
    if text.len() as u64 > limit || text.contains('\0') {
        return Err(UNREADABLE.into());
    }
    Ok(Some(text))
}

fn configured_folder(root: &Path, value: &str) -> Result<PathBuf, String> {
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
        global,
        game: None,
        origin: GameOrigin::NotFound,
    };
    let Some((serial, crc)) = disc::identify(disc) else {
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
