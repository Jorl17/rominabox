//! Companion files with names that depend on the format of a pack.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::{extension_of, games_beside, same_file};
use crate::systems::{CompanionGroup, System};

pub(super) fn files(game: &Path, systems: &[&System]) -> Vec<PathBuf> {
    let extension = extension_of(game);
    systems
        .iter()
        .filter(|system| system.extensions.contains(&extension))
        .flat_map(|system| {
            system
                .companion_groups()
                .flat_map(move |group| group.files(game, system))
        })
        .collect()
}

enum Host<'a> {
    Named(&'a str),
    OnlyCartridge,
}

/// Match a dropped track only when we would include it with the game.
pub(super) fn hosts(dropped: &Path, system: &System) -> Vec<PathBuf> {
    let mut hosts = Vec::new();
    for group in system.companion_groups() {
        let Some(host) = group.host(dropped) else {
            continue;
        };
        let games: Vec<_> = games_beside(dropped)
            .into_iter()
            .filter(|game| system.extensions.contains(&extension_of(game)))
            .collect();
        if matches!(host, Host::OnlyCartridge) && games.len() != 1 {
            continue;
        }
        for game in games {
            if matches!(host, Host::Named(stem) if game.file_stem() != Some(stem.as_ref())) {
                continue;
            }
            if group
                .files(&game, system)
                .iter()
                .any(|file| same_file(file, dropped))
            {
                hosts.push(game);
            }
        }
    }
    hosts
}

impl CompanionGroup {
    fn files(self, game: &Path, system: &System) -> Vec<PathBuf> {
        match self {
            Self::Msu1 => msu1_files(game, system),
        }
    }

    fn host(self, file: &Path) -> Option<Host<'_>> {
        let name = file.file_name()?.to_str()?;
        match self {
            Self::Msu1 => match name {
                "msu1.rom" => Some(Host::OnlyCartridge),
                _ => name
                    .strip_suffix(".msu")
                    .or_else(|| name.strip_suffix(".msu1"))
                    .or_else(|| track_name(name).map(|(stem, _)| stem))
                    .map(Host::Named),
            },
        }
    }
}

fn regular(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// MSU-1 track numbers occupy two bytes. In Snes9x we need their decimal
/// names without leading zeros.
fn track_name(name: &str) -> Option<(&str, u16)> {
    let (stem, number) = name.strip_suffix(".pcm")?.rsplit_once('-')?;
    let track = number.parse::<u16>().ok()?;
    (track.to_string() == number).then_some((stem, track))
}

fn audio(mut file: impl Read) -> bool {
    let mut header = [0; 8];
    file.read_exact(&mut header).is_ok() && header.starts_with(b"MSU1")
}

/// A pack can contain just the numbered audio if we have the data file or
/// track zero beside the game. Keep the pack intact, including any patch.
fn usable_pack(path: &Path, loose_data_or_zero: bool) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let Ok(mut pack) = zip::ZipArchive::new(file) else {
        return false;
    };
    for index in 0..pack.len() {
        let Ok(file) = pack.by_index(index) else {
            continue;
        };
        if file.name().ends_with(".msu")
            || file.name().ends_with("msu1.rom")
            || (track_name(file.name())
                .is_some_and(|(_, number)| loose_data_or_zero || number == 0)
                && audio(file))
        {
            return true;
        }
    }
    false
}

/// In Snes9x we can use MSU-1 with a data file (even an empty one) or
/// with track zero. Skip the directory scan for an ordinary cartridge.
fn msu1_files(game: &Path, system: &System) -> Vec<PathBuf> {
    let Some(stem) = game.file_stem().and_then(|name| name.to_str()) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    let data = game.with_extension("msu");
    let sdk = game.with_file_name("msu1.rom");
    let pack = game.with_extension("msu1");
    if regular(&data) {
        files.push(data);
    } else if regular(&sdk)
        && !games_beside(game).iter().any(|other| {
            system.extensions.contains(&extension_of(other)) && !same_file(other, game)
        })
    {
        files.push(sdk);
    }
    let zero = game.with_file_name(format!("{stem}-0.pcm"));
    let loose_data_or_zero =
        !files.is_empty() || (regular(&zero) && fs::File::open(zero).is_ok_and(audio));
    if regular(&pack) && usable_pack(&pack, loose_data_or_zero) {
        files.push(pack);
    }
    if files.is_empty() && !loose_data_or_zero {
        return files;
    }

    let Some(entries) = game.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return files;
    };
    let mut tracks = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((base, track)) = name.to_str().and_then(track_name) else {
            continue;
        };
        if base == stem
            && entry.file_type().is_ok_and(|kind| kind.is_file())
            && fs::File::open(entry.path()).is_ok_and(audio)
        {
            tracks.push((track, entry.path()));
        }
    }
    tracks.sort_unstable_by_key(|(track, _)| *track);
    files.extend(tracks.into_iter().map(|(_, path)| path));
    files
}
