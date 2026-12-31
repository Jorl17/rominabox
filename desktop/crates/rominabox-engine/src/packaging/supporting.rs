//! Immutable companion files for Windows. The game identity stays the same
//! across changes in presentation. A separate digest identifies the exact
//! relative names and bytes that must accompany this export.

use super::{check_cancelled, windows_pack, ErrorStage, ExportError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentLayout {
    #[default]
    Automatic,
    Folder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Installation {
    #[default]
    Prompt,
    Automatic,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct WindowsContent {
    pub layout: ContentLayout,
    pub installation: Installation,
}

impl WindowsContent {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

pub(crate) const INDEX: &str = "Content.index";
const MARKER: &str = ".rominabox";

fn problem(path: &Path) -> impl Fn(io::Error) -> ExportError + '_ {
    move |error| ExportError::io(ErrorStage::Stage, path, error)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !name.eq_ignore_ascii_case(MARKER)
}

fn inventory(
    root: &Path,
    existing: bool,
    cancelled: &AtomicBool,
) -> Result<(u64, String), ExportError> {
    let mut list = String::new();
    let mut total = 0;
    let mut buffer = vec![0; 1024 * 1024];
    for (name, path) in windows_pack::files(root, root).map_err(problem(root))? {
        check_cancelled(cancelled)?;
        if existing && name == MARKER {
            continue;
        }
        if !name.split('/').all(valid_name) {
            return Err(ExportError::new(
                ErrorStage::Validate,
                format!("Rename {name} before exporting for Windows."),
            ));
        }
        let mut file = File::open(&path).map_err(problem(&path))?;
        let mut sha = Sha256::new();
        let mut bytes = 0;
        loop {
            check_cancelled(cancelled)?;
            let n = file.read(&mut buffer).map_err(problem(&path))?;
            if n == 0 {
                break;
            }
            sha.update(&buffer[..n]);
            bytes += n as u64;
        }
        let ends = windows_pack::ends_of(&path, bytes).map_err(problem(&path))?;
        let ends: String = ends.iter().map(|b| format!("{b:02x}")).collect();
        writeln!(list, "{bytes}\t{:x}\t{ends}\t{name}", sha.finalize()).unwrap();
        total += bytes;
    }
    Ok((total, list))
}

/// Move only the staged game tree. The runtime, firmware and menu stay in
/// the executable and all writable paths still refer to managed game data.
pub(super) fn detach(
    content: &Path,
    program: &Path,
    identity: &str,
    installation: Installation,
    cancelled: &AtomicBool,
) -> Result<PathBuf, ExportError> {
    let name = format!(
        "{} Data",
        program.file_stem().unwrap_or_default().to_string_lossy()
    );
    if !valid_name(&name)
        || identity.len() != super::launch_plan::IDENTITY_CHARS
        || !identity.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ExportError::new(
            ErrorStage::Validate,
            "Choose a name that Windows can use for the game files.",
        ));
    }
    let folder = program.with_file_name(&name);
    let (size, records) = inventory(content, false, cancelled)?;
    let id = format!("{:x}", Sha256::digest(records.as_bytes()));
    let policy = match installation {
        Installation::Prompt => "prompt",
        Installation::Automatic => "automatic",
        Installation::Off => "off",
    };
    let marker = format!("RIBCONTENT1\t{identity}\t{id}");
    let index = content.with_file_name(INDEX);
    fs::write(
        &index,
        format!("{marker}\t{size}\t{policy}\t{name}\n{records}"),
    )
    .map_err(problem(&index))?;
    fs::write(content.join(MARKER), marker).map_err(problem(content))?;
    crate::files::rename(content, &folder).map_err(problem(content))?;
    Ok(folder)
}

fn regular(path: &Path, directory: bool) -> bool {
    let Ok(data) = fs::symlink_metadata(path) else {
        return false;
    };
    if crate::files::linked(&data) {
        return false;
    }
    if directory {
        data.is_dir()
    } else {
        data.is_file()
    }
}

fn marked(root: &Path, marker: &str) -> bool {
    regular(root, true)
        && regular(&root.join(MARKER), false)
        && fs::read_to_string(root.join(MARKER)).as_deref().ok() == Some(marker)
}

// Only compare file samples when choosing between two copies with the same
// marker. An engine update never replaces either copy or issues a new marker.
fn matches_folder(root: &Path, records: &str, compare_samples: bool) -> bool {
    let mut directories = std::collections::HashSet::new();
    records.lines().all(|record| {
        let mut fields = record.splitn(4, '\t');
        let Some(size) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
            return false;
        };
        let Some(expected) = fields.nth(1) else {
            return false;
        };
        let Some(name) = fields.next() else {
            return false;
        };
        let mut path = root.to_path_buf();
        let mut parts = name.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            if !valid_name(part) {
                return false;
            }
            if parts.peek().is_some() && directories.insert(path.clone()) && !regular(&path, true) {
                return false;
            }
        }
        fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !crate::files::linked(&m) && m.len() == size)
            && (!compare_samples || windows_pack::ends_of(&path, size).is_ok_and(|bytes| {
                bytes.iter().map(|b| format!("{b:02x}")).collect::<String>() == expected
            }))
    })
}

/// Only an installed game with a matching folder can supply this to the packager.
#[derive(Debug)]
pub(crate) struct Existing {
    pub(crate) root: PathBuf,
    pub(super) index: String,
}

impl Existing {
    pub(super) fn texture_path(&self, game: &crate::game::Game) -> Result<Option<PathBuf>, ExportError> {
        game.enhancements.texture_pack.as_ref().map(|pack| {
            let path = pack.strip_prefix(&self.root).map_err(|_| {
                ExportError::new(ErrorStage::Validate, "The texture folder is outside the game's Data folder.")
            })?;
            Ok(Path::new("content").join(path))
        }).transpose()
    }
}

/// Resolve the same files for a rebuild as at launch, even for a renamed program.
pub(crate) fn resolve(
    resources: &Path,
    program: &Path,
    local: &Path,
    identity: &str,
) -> Result<Option<Existing>, String> {
    let index = resources.join(INDEX);
    let invalid = || "The list of game files is damaged. Restore the original game.".to_string();
    let text = match fs::read_to_string(&index) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|_| invalid())?,
    };
    let (header, records) = text.split_once('\n').ok_or_else(invalid)?;
    let fields = header.split('\t').collect::<Vec<_>>();
    let ["RIBCONTENT1", game, id, _, _, name] = fields.as_slice() else {
        return Err(invalid());
    };
    if *game != identity
        || game.len() != super::launch_plan::IDENTITY_CHARS
        || !game.bytes().all(|b| b.is_ascii_hexdigit())
        || !valid_name(name)
        || format!("{:x}", Sha256::digest(records.as_bytes())) != *id
    {
        return Err(invalid());
    }
    let marker = fields[..3].join("\t");
    let sibling = program.with_file_name(name);
    let mut installed = local.to_path_buf();
    let has_install = ["ROM-in-a-Box", "Content", game, id].into_iter().all(|part| {
        installed.push(part);
        regular(&installed, true)
    }) && marked(&installed, &marker);
    let nearby = marked(&sibling, &marker);
    let compare_samples = nearby && has_install;
    if nearby && matches_folder(&sibling, records, compare_samples) {
        return Ok(Some(Existing { root: sibling, index: text }));
    }
    if has_install && matches_folder(&installed, records, compare_samples) {
        return Ok(Some(Existing { root: installed, index: text }));
    }
    Err(format!(
        "Put the original “{name}” folder beside the game and try again."
    ))
}

/// Remove only the installed revision described by this program. The portable
/// folder, including any copy beside the program, belongs to the player.
pub(crate) fn uninstall(program: &Path, local: &Path, identity: &str) -> Result<(), String> {
    let damaged =
        || "We couldn't verify the installed game files. We left them in place.".to_string();
    let Some(text) = windows_pack::content_index(program).map_err(|_| damaged())? else {
        return Ok(());
    };
    let (header, records) = text.split_once('\n').ok_or_else(damaged)?;
    let fields = header.split('\t').collect::<Vec<_>>();
    let ["RIBCONTENT1", game, id, _, _, _] = fields.as_slice() else {
        return Err(damaged());
    };
    if *game != identity
        || game.len() != super::launch_plan::IDENTITY_CHARS
        || !game.bytes().all(|b| b.is_ascii_hexdigit())
        || format!("{:x}", Sha256::digest(records.as_bytes())) != *id
    {
        return Err(damaged());
    }
    let mut parent = local.to_path_buf();
    for part in ["ROM-in-a-Box", "Content", game] {
        parent.push(part);
        if !parent.try_exists().map_err(|_| damaged())? {
            return Ok(());
        }
        if !regular(&parent, true) {
            return Err(damaged());
        }
    }
    remove_revision(&parent, game, id)
}

/// The revision is the digest of the complete file inventory. This also
/// lets the Windows uninstaller verify ownership after the EXE has moved.
fn remove_revision(parent: &Path, game: &str, id: &str) -> Result<(), String> {
    let root = parent.join(id);
    let failed = |e: io::Error| format!("We couldn't remove the installed game files. {e}");
    let damaged = || {
        format!(
            "We couldn't verify {}. We left it in place.",
            root.display()
        )
    };
    if root.try_exists().map_err(failed)? {
        let marker = format!("RIBCONTENT1\t{game}\t{id}");
        if !marked(&root, &marker) {
            return Err(damaged());
        }
        let (_, records) =
            inventory(&root, true, &AtomicBool::new(false)).map_err(|_| damaged())?;
        if format!("{:x}", Sha256::digest(records.as_bytes())) != id {
            return Err(damaged());
        }
        for line in records.lines() {
            let path = root.join(line.splitn(4, '\t').nth(3).ok_or_else(damaged)?);
            fs::remove_file(&path).map_err(failed)?;
            for dir in path.ancestors().skip(1).take_while(|d| *d != root) {
                if fs::remove_dir(dir).is_err() {
                    break;
                }
            }
        }
        fs::remove_file(root.join(MARKER)).map_err(failed)?;
        let _ = fs::remove_dir(&root);
    }
    let choice = root.with_extension("choice");
    if regular(&choice, false)
        && matches!(
            fs::read_to_string(&choice).as_deref(),
            Ok("portable" | "declined")
        )
    {
        fs::remove_file(choice).map_err(failed)?;
    }
    Ok(())
}

/// Remove installations and remembered choices only on explicit data
/// deletion. Never follow a redirected parent or visit portable folders.
#[cfg(windows)]
pub(crate) fn uninstall_all(local: &Path, failures: &mut Vec<String>) {
    let content = local.join("ROM-in-a-Box/Content");
    if !crate::files::managed_directory(local, &content) {
        return;
    }
    let entries = |folder: &Path| -> io::Result<Vec<PathBuf>> {
        fs::read_dir(folder)?
            .map(|entry| entry.map(|item| item.path()))
            .collect()
    };
    let games = match entries(&content) {
        Ok(games) => games,
        Err(error) => {
            failures.push(error.to_string());
            return;
        }
    };
    for parent in games {
        let Some(game) = parent.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if game.len() != super::launch_plan::IDENTITY_CHARS
            || !game.bytes().all(|c| c.is_ascii_hexdigit())
            || !regular(&parent, true)
        {
            continue;
        }
        let paths = match entries(&parent) {
            Ok(paths) => paths,
            Err(error) => {
                failures.push(error.to_string());
                continue;
            }
        };
        let mut revisions = std::collections::BTreeSet::new();
        for path in &paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let id = name.strip_suffix(".choice").unwrap_or(name);
            if id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()) {
                revisions.insert(id);
            }
        }
        for id in revisions {
            let marker = parent.join(id).join(MARKER);
            if regular(&parent.join(id), true) && !regular(&marker, false) {
                continue;
            }
            if let Err(error) = remove_revision(&parent, game, id) {
                failures.push(error);
            }
        }
        let _ = fs::remove_dir(parent);
    }
    let _ = fs::remove_dir(content);
}

/// Publish the Data folder before the program. Never replace a folder, even
/// when the author agrees to replace an executable with the same name.
pub(super) fn publish(
    folder: &Path,
    program: &Path,
    destination: &Path,
    replace: bool,
    cancelled: &AtomicBool,
) -> Result<(), ExportError> {
    let target = destination.with_file_name(folder.file_name().unwrap());
    let existing = target.try_exists().map_err(problem(&target))?;
    if existing {
        let marker = fs::read_to_string(folder.join(MARKER)).map_err(problem(folder))?;
        let identical = replace
            && regular(&target, true)
            && regular(&target.join(MARKER), false)
            && fs::read_to_string(target.join(MARKER)).as_deref().ok() == Some(&marker);
        let identical = identical && {
            let (_, records) = inventory(&target, true, cancelled)?;
            marker
                .rsplit_once('\t')
                .is_some_and(|(_, id)| format!("{:x}", Sha256::digest(records.as_bytes())) == id)
        };
        if !identical {
            return Err(ExportError::new(
                ErrorStage::Exists,
                format!(
                    "Choose another destination to keep the files in {}.",
                    target.display()
                ),
            )
            .about(&target));
        }
        check_cancelled(cancelled)?;
    } else {
        crate::files::rename(folder, &target).map_err(problem(&target))?;
    }
    let result = crate::publish::put_in_place(program, destination, replace);
    if result.is_err() && !existing {
        crate::files::rename(&target, folder).map_err(problem(&target))?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use rominabox_scratch::Scratch;
    const GAME: &str = "0123456789abcdef01234567";

    #[test]
    fn prefer_the_exact_sibling_then_the_matching_installation() {
        let root = Scratch::dir("rominabox-resolution");
        let resources = root.join("Resources");
        let make = |bytes: &[u8], name: &str| {
            let content = resources.join("content");
            fs::create_dir_all(content.join("tracks")).unwrap();
            fs::write(content.join("disc.cue"), "FILE tracks/1.bin BINARY").unwrap();
            fs::write(content.join("tracks/1.bin"), bytes).unwrap();
            detach(
                &content,
                &root.join(name),
                GAME,
                Installation::Automatic,
                &AtomicBool::new(false),
            )
            .unwrap()
        };
        let other = make(b"other", "Other.exe");
        let sibling = make(b"track", "Original.exe");
        let program = root.join("Renamed.exe");
        let find = || resolve(&resources, &program, &root, GAME).map(|found| found.unwrap().root);
        assert_eq!(find().unwrap(), sibling);
        let id = fs::read_to_string(sibling.join(MARKER)).unwrap();
        let installed = root
            .join("ROM-in-a-Box/Content")
            .join(GAME)
            .join(id.split('\t').last().unwrap());
        fs::create_dir_all(installed.parent().unwrap()).unwrap();
        fs::rename(&sibling, &installed).unwrap();
        fs::rename(&other, &sibling).unwrap();
        assert_eq!(find().unwrap(), installed);
        fs::write(sibling.join(MARKER), id).unwrap();
        assert_eq!(find().unwrap(), installed);
        fs::write(sibling.join("tracks/1.bin"), "track").unwrap();
        assert_eq!(find().unwrap(), sibling);
        fs::remove_file(sibling.join("tracks/1.bin")).unwrap();
        fs::remove_file(installed.join("disc.cue")).unwrap();
        assert!(find().unwrap_err().contains("Original Data"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                installed.join("tracks/1.bin"),
                sibling.join("tracks/1.bin"),
            )
            .unwrap();
            assert!(find().is_err());
        }
    }

    #[test]
    fn only_remove_installed_files_that_still_match_the_export() {
        let root = Scratch::dir("rominabox-installed");
        let app = root.join("stage");
        let content = app.join("Resources/content");
        let program = root.join("Original.exe");
        let launcher = app.join("player.exe");
        let cancelled = AtomicBool::new(false);
        fs::create_dir_all(content.join("tracks")).unwrap();
        fs::write(&launcher, "player").unwrap();
        fs::write(content.join("tracks/1.bin"), "track").unwrap();
        let data = detach(&content, &program, GAME, Installation::Prompt, &cancelled).unwrap();
        windows_pack::pack(&app, &launcher, "runtime", &program, &cancelled).unwrap();
        let marker = fs::read_to_string(data.join(MARKER)).unwrap();
        let parent = root.join("ROM-in-a-Box/Content").join(GAME);
        let installed = parent.join(marker.split('\t').next_back().unwrap());
        fs::create_dir_all(installed.join("tracks")).unwrap();
        fs::write(installed.join(MARKER), marker).unwrap();
        fs::write(installed.join("tracks/1.bin"), "wrong").unwrap();
        fs::write(parent.join("other"), "keep").unwrap();
        let choice = installed.with_extension("choice");
        fs::write(&choice, "portable").unwrap();
        assert!(uninstall(&program, &root, GAME).is_err());
        assert!(installed.exists());
        fs::write(installed.join("tracks/1.bin"), "track").unwrap();
        uninstall(&program, &root, GAME).unwrap();
        assert!(!installed.exists() && !choice.exists());
        assert!(parent.join("other").exists() && data.join("tracks/1.bin").exists());
    }

    #[test]
    fn budget_includes_the_runtime_and_stops_writes_before_the_limit() {
        let root = Scratch::dir("rominabox-program-budget");
        let app = root.join("source");
        fs::create_dir_all(app.join("Resources/content")).unwrap();
        let launcher = app.join("Launcher.exe");
        fs::write(&launcher, b"launcher").unwrap();
        fs::write(app.join("Resources/content/test.nes"), b"content").unwrap();
        let cancelled = AtomicBool::new(false);
        let budget = 2 << 20;
        assert!(windows_pack::fits(&app, &launcher, budget, &cancelled).unwrap());
        fs::write(app.join("Resources/core.dll"), vec![1; budget as usize]).unwrap();
        assert!(!windows_pack::fits(&app, &launcher, budget, &cancelled).unwrap());
        let target = root.join("out");
        assert!(
            !windows_pack::pack_with_limit(&app, &launcher, "game", &target, &cancelled, 100)
                .unwrap()
        );
        assert!(fs::metadata(target).unwrap().len() <= 100);
    }
}
