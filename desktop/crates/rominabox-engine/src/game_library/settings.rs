//! Editing an installed game's settings does not require the original ROM,
//! its authoring project or a writable copy of the game program.
use super::{InstalledGame, Layout, Library};
use crate::enhancements::{
    self,
    player::{Choices, EditorOptions, PLAYER_INI},
    Profile,
};
use crate::files::{linked, managed_directory};
use crate::launch_contract::{declared, shipped};
use crate::packaging::ExportTarget;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const APPLIED: &str = declared(&["RIB_GAME_DATA"], "Applied", 1);
const UNAVAILABLE: &str = "This game has no editable settings.";
const INVALID: &str = "We couldn’t read the game’s settings.";

/// Values at the time the editor opened. The revision prevents another
/// session silently replacing changes made since then.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(Clone)]
pub struct GameSettings {
    pub target: ExportTarget,
    pub revision: String,
    pub choices: Choices,
    pub defaults: Choices,
    pub options: EditorOptions,
}

impl Layout {
    fn platform(self) -> ExportTarget {
        match self {
            Layout::Macos => ExportTarget::Macos,
            Layout::Windows => ExportTarget::Windows,
        }
    }
    fn editable_profile(self, system: &str) -> Result<Profile, String> {
        let profile = enhancements::for_game(system, self.platform().target())?.editable();
        if profile.controls.is_empty() {
            return Err(UNAVAILABLE.into());
        }
        Ok(profile)
    }
}

struct Document {
    file: PathBuf,
    text: String,
    original: String,
    files: String,
    file_defaults: String,
    profile: Profile,
}

fn read(data: &Path, path: &Path) -> Result<String, String> {
    let mut at = data.to_owned();
    for part in path.strip_prefix(data).map_err(|_| INVALID)?.components() {
        let std::path::Component::Normal(name) = part else {
            return Err(INVALID.into());
        };
        at.push(name);
        let info = match fs::symlink_metadata(&at) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
            other => other.map_err(|_| INVALID)?,
        };
        if linked(&info)
            || (at != path && !info.is_dir())
            || (at == path && (!info.is_file() || info.len() > 2 * 1024 * 1024))
        {
            return Err(INVALID.into());
        }
    }
    fs::read_to_string(path).map_err(|_| INVALID.into())
}

impl Document {
    fn open(game: &InstalledGame, layout: Layout) -> Result<Self, String> {
        if !game.app_present {
            return Err("We couldn’t find this game.".into());
        }
        let system = &game.game.system;
        let profile = layout.editable_profile(system)?;
        let library = crate::systems::find(system)
            .and_then(|system| system.preferred_core())
            .and_then(|core| core.library_name.as_deref())
            .ok_or(UNAVAILABLE)?;
        let relative = Path::new(shipped!(CoreOptions).1)
            .join(library)
            .join(format!("{library}.opt"));
        let file = game.data.join(&relative);
        let original = read(&game.data, &game.data.join(APPLIED).join(relative))?;
        let text = read(&game.data, &file)?;
        let file_defaults = read(&game.data, &game.data.join(APPLIED).join(PLAYER_INI))?;
        let files = read(&game.data, &game.data.join(PLAYER_INI))?;
        let profile = profile.with_files(&file_defaults);
        Ok(Self {
            files,
            file_defaults,
            file,
            text,
            original,
            profile,
        })
    }

    fn revision(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(self.original.len().to_le_bytes());
        digest.update(self.original.as_bytes());
        for source in [&self.text, &self.file_defaults, &self.files] {
            digest.update(source.len().to_le_bytes());
            digest.update(source.as_bytes());
        }
        format!("{:x}", digest.finalize())
    }

    fn sources(&self) -> String {
        format!("{}\n{}", self.text, self.files)
    }

    fn settings(self, target: ExportTarget) -> GameSettings {
        GameSettings {
            target,
            revision: self.revision(),
            choices: self.profile.read_choices(&self.sources()),
            defaults: self
                .profile
                .read_choices(&format!("{}\n{}", self.original, self.file_defaults)),
            options: self.profile.editor_options(&self.file_defaults),
        }
    }
}

impl Library {
    pub(super) fn editable_profile(&self, system: &str) -> Result<Profile, String> {
        self.layout.editable_profile(system)
    }

    /// Open the editor using the same platform capabilities as the export.
    pub fn game_settings(&self, identity: &str) -> Result<GameSettings, String> {
        let (game, _guard) = self.maintenance(identity)?;
        Ok(Document::open(&game, self.layout)?.settings(self.layout.platform()))
    }

    /// Validate the complete edit under the game's maintenance lock, then
    /// replace its core options atomically. Game data backups include them.
    pub fn save_game_settings(
        &self,
        identity: &str,
        revision: &str,
        choices: Choices,
    ) -> Result<(), String> {
        let (game, _guard) = self.maintenance(identity)?;
        let doc = Document::open(&game, self.layout)?;
        if doc.revision() != revision {
            return Err("These settings have changed. Reopen them and try again.".into());
        }
        let edits = doc.profile.option_edits(&doc.sources(), choices)?;
        let (files, options): (Vec<_>, Vec<_>) =
            edits.into_iter().partition(|item| item.key.contains('/'));
        let next = Profile::merge_options(&doc.text, &options);
        let new_files = Profile::merge_options(&doc.files, &files);
        let file = game.data.join(PLAYER_INI);
        if new_files != doc.files {
            replace(&game.data, &file, &new_files)?;
        }
        if next != doc.text {
            if let Err(error) = replace(&game.data, &doc.file, &next) {
                if new_files != doc.files {
                    replace(&game.data, &file, &doc.files)?;
                }
                return Err(error);
            }
        }
        Ok(())
    }
}

fn replace(data: &Path, file: &Path, next: &str) -> Result<(), String> {
    let parent = file.parent().ok_or(INVALID)?;
    let error = |e: io::Error| format!("We couldn’t save the game settings. {e}");
    fs::create_dir_all(parent).map_err(error)?;
    if !managed_directory(data, parent) {
        return Err(INVALID.into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    temp.write_all(next.as_bytes()).map_err(error)?;
    temp.persist(file).map_err(|e| error(e.error))?;
    Ok(())
}

/// Only the game owns its live core. The editor replies to the request
/// document in that game's managed directory, never to a supplied path.
#[derive(Clone, Serialize)]
pub struct EditorSession {
    pub game: InstalledGame,
    pub token: String,
    pub settings: GameSettings,
}

const REQUEST: &str = "edit.ribsettings";
const REPLY: &str = "edit-reply.cfg";
const EXPIRED: &str = "This editing session has ended. Open the editor again from the game.";

impl EditorSession {
    /// Publish the activity marker only after locking it. The game checks
    /// the OS lock, so it can recover even if the builder crashes.
    pub fn hold_window(&self) -> Result<fs::File, String> {
        let marker = self.game.data.join("edit-active");
        let err = |e: io::Error| format!("Couldn’t open the settings editor. {e}");
        let tmp = tempfile::NamedTempFile::new_in(&self.game.data).map_err(err)?;
        tmp.as_file().lock().map_err(err)?;
        let file = tmp.persist_noclobber(&marker).map_err(|e| err(e.error))?;
        if read(&self.game.data, &self.game.data.join(REQUEST))? != format!("1\n{}\n", self.token) {
            drop(file);
            let _ = fs::remove_file(marker);
            return Err(EXPIRED.into());
        }
        Ok(file)
    }
}

impl Library {
    /// Resolve a document delivered by the OS back to a known game.
    pub fn editor_session(&self, path: &Path) -> Result<EditorSession, String> {
        let identity = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .ok_or(EXPIRED)?;
        let game = self.find(identity)?;
        let request = game.data.join(REQUEST);
        if path.file_name() != request.file_name()
            || path.canonicalize().map_err(|_| EXPIRED)?
                != request.canonicalize().map_err(|_| EXPIRED)?
        {
            return Err(EXPIRED.into());
        }
        let token = read(&game.data, &request)?;
        let token = token.strip_prefix("1\n").ok_or(EXPIRED)?.trim();
        if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(EXPIRED.into());
        }
        let settings = Document::open(&game, self.layout)?.settings(self.layout.platform());
        Ok(EditorSession {
            game,
            token: token.into(),
            settings,
        })
    }

    pub fn reply_to_editor(
        &self,
        identity: &str,
        token: &str,
        revision: &str,
        choices: Option<Choices>,
    ) -> Result<(), String> {
        let game = self.find(identity)?;
        let request = game.data.join(REQUEST);
        let expected = format!("1\n{token}\n");
        if token.len() != 32
            || !token.bytes().all(|b| b.is_ascii_hexdigit())
            || read(&game.data, &request)? != expected
        {
            return Err(EXPIRED.into());
        }
        let mut reply = format!("session = \"{token}\"\n");
        if let Some(choices) = choices {
            let doc = Document::open(&game, self.layout)?;
            if doc.revision() != revision {
                return Err("The game settings changed. Open the editor again.".into());
            }
            let edits = doc.profile.option_edits(&doc.sources(), choices)?;
            for item in edits {
                reply.push_str(&format!("{} = \"{}\"\n", item.key, item.value));
            }
        }
        let error = |e: io::Error| format!("We couldn’t send the settings to the game. {e}");
        let mut temp = tempfile::NamedTempFile::new_in(&game.data).map_err(error)?;
        temp.write_all(reply.as_bytes()).map_err(error)?;
        if read(&game.data, &request)? != expected {
            return Err(EXPIRED.into());
        }
        temp.persist(game.data.join(REPLY))
            .map_err(|e| error(e.error))?;
        Ok(())
    }
}
