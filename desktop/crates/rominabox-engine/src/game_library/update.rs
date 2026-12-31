//! Updates to a game on this computer, made in place: the newest nightly of
//! its core, or the whole game built again with the builder's engine. We
//! never touch the game's data folder, which is named after its identity, so
//! its saves, states and settings stay.

use super::{Layout, Library};
use crate::cores::Transport;
use crate::packaging::{
    check_windows_core, copy_tree, finish_macos_core, macos_app_targets, rebuild_game, recipe, windows_pack,
    resolve_cached, seal_macos_app, unpack_windows_game, ExportRequest, ExportTarget,
};
use crate::target::Target;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::collections::BTreeMap;
use crate::launch_contract::core_file;
use std::time::{SystemTime, UNIX_EPOCH};

/// The result of an update of a core.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoreUpdate {
    /// We put a newer core into the game.
    Updated,
    /// The game already has the newest core.
    Current,
}

/// The core a game was made with, as its game.json records it.
pub(crate) struct GameCore {
    /// The core's file among the game's own files.
    file: String,
    core: &'static crate::systems::Core,
    system_name: &'static str,
}

impl GameCore {
    /// The core the game manifest names for this target. We
    /// refuse a game made with another core than the one its console now
    /// uses: that is a change of core, which an update of the engine makes.
    fn read(manifest: serde_json::Value, target: Target) -> Result<Self, String> {
        let file = match target {
            Target::WindowsX86_64 => core_file!(Windows),
            Target::MacosArm64 | Target::MacosX86_64 => core_file!(Macos),
        };
        if manifest["core"] != file {
            return Err("The game names an unexpected core file.".into());
        }
        let field = |name: &str| manifest[name].as_str().unwrap_or_default().to_string();
        let system = crate::systems::find(&field("system"))
            .ok_or_else(|| format!("We do not know the console of this game, {}.", field("system")))?;
        let core = system
            .preferred_core()
            .ok_or_else(|| format!("We have no core for {}.", system.name))?;
        if core.artifact_for(target) != Some(field("coreSource").as_str()) {
            return Err(format!(
                "This game was made with another core than the one we now use for {}. Update its engine to change it.",
                system.name
            ));
        }
        Ok(Self { file: file.into(), core, system_name: &system.name })
    }
}

pub(super) fn game_manifest(resources: &Path) -> Result<serde_json::Value, String> {
    let path = resources.join("game.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| format!("We could not read {}.", path.display()))
}

/// A folder of our own beside a game's app, on the same drive, so that we
/// can move a new copy of the app into place. We remove it when we are done.
struct Work {
    path: PathBuf,
}

impl Work {
    fn beside(app: &Path) -> Result<Self, String> {
        let parent = app.parent().ok_or_else(|| format!("{} has no folder.", app.display()))?;
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        for attempt in 0_u32..1000 {
            let path = parent.join(format!(".rominabox-update-{seed}-{attempt}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("We could not create {}: {error}", path.display())),
            }
        }
        Err(format!("We could not create a folder beside {}.", app.display()))
    }

    /// Put `new` in place of `app`. We move a folder (a Mac app) aside first
    /// and back again when the new one does not go in.
    fn replace(&self, new: &Path, app: &Path) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("We could not replace {}: {error}", app.display());
        if !app.is_dir() {
            return fs::rename(new, app).map_err(failed);
        }
        let previous = self.path.join("previous");
        fs::rename(app, &previous).map_err(failed)?;
        fs::rename(new, app).map_err(|error| {
            let _ = fs::rename(&previous, app);
            failed(error)
        })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn stage_mac_app(app: &Path, work: &Work) -> Result<PathBuf, String> {
    let copy = work.path.join(app.file_name().ok_or_else(|| format!("{} has no name.", app.display()))?);
    copy_tree(app, &copy).map_err(|error| error.message)?;
    Ok(copy)
}

/// Engine updates need the full recipe and assets. Core checks use only the manifest.
fn stage_resources(layout: Layout, app: &Path, work: &Work) -> Result<PathBuf, String> {
    match layout {
        Layout::Windows => {
            let folder = work.path.join("game");
            fs::create_dir(&folder).map_err(|error| format!("We could not create {}: {error}", folder.display()))?;
            unpack_windows_game(app, &folder).map_err(|error| format!("We could not read the game: {error}"))?;
            Ok(folder.join("Resources"))
        }
        Layout::Macos => Ok(stage_mac_app(app, work)?.join("Contents/Resources")),
    }
}

/// The recipe in the resources `resources` of the game `identity`.
fn own_recipe(resources: &Path, identity: &str) -> Result<recipe::Recipe, String> {
    let recipe = recipe::read(resources)?;
    if recipe.identity != identity {
        return Err("The recipe in this game is the recipe of another game.".to_string());
    }
    Ok(recipe)
}

/// The export that builds the game of `recipe` again for `platform` with
/// the kit `kit`, into `work`, with its identity.
fn rebuild_request(
    recipe: recipe::Recipe,
    platform: ExportTarget,
    work: &Work,
    kit: &Path,
    core: Option<PathBuf>,
    core_cache: Option<PathBuf>,
) -> ExportRequest {
    ExportRequest {
        game: crate::game::Game { target: platform, both_platforms: false, ..recipe.game },
        zip: None,
        output_dir: work.path.join("out"),
        replace: false,
        runtime_kit: kit.to_path_buf(),
        core,
        core_cache,
        accounts_folder: None,
        identity: Some(recipe.identity),
    }
}

fn digest(path: &Path) -> Result<[u8; 32], String> {
    let failed = |error| format!("We could not read {}: {error}", path.display());
    let mut file = fs::File::open(path).map_err(failed)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(failed)?;
    Ok(hash.finalize().into())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to).map(drop).map_err(|error| format!("We could not copy {} to {}: {error}", from.display(), to.display()))
}

#[derive(Clone)]
struct CoreSource {
    binary: PathBuf,
    licence: PathBuf,
}

impl CoreSource {
    fn new(binary: PathBuf, kit: &Path, cache: &Path, core: &GameCore) -> Self {
        let licence = resolve_cached(kit, Some(cache), &Path::new("licenses").join(&core.core.license_file));
        Self { binary, licence }
    }
}

/// One update operation. Each component and architecture is checked once.
/// Dropping the batch discards the results, including any network failures.
pub struct CoreUpdates {
    kit: PathBuf,
    cache: PathBuf,
    sources: BTreeMap<(String, Target), Result<CoreSource, String>>,
    checked: BTreeMap<PathBuf, [u8; 32]>,
}

impl CoreUpdates {
    pub fn new(kit: &Path, cache: &Path) -> Self {
        Self {
            kit: kit.to_owned(),
            cache: cache.to_owned(),
            sources: BTreeMap::new(),
            checked: BTreeMap::new(),
        }
    }

    /// Check or update one game, retaining source checks for the next game.
    pub fn update(&mut self, library: &Library, identity: &str, transport: &dyn Transport) -> Result<CoreUpdate, String> {
        let own = Target::host().ok_or("We update games only on Windows and on a Mac.")?;
        let sources = &mut self.sources;
        let kit = &self.kit;
        let cache = &self.cache;
        library.apply_core(identity, kit, &mut self.checked, |core, targets| {
            targets.iter().map(|&target| {
                let key = (core.core.component.clone(), target);
                let result = sources.entry(key).or_insert_with(|| {
                    let artifact = core.core.artifact_for(target).ok_or_else(|| format!("We have no {target} core."))?;
                    let cache = crate::export_cores::cache_for(cache, own, target)?;
                    let cache = crate::cores::release::prepare(
                        &core.core.component, target, Some(&cache), kit, None, transport, || {},
                    )?.unwrap_or(cache);
                    let relative = Path::new("cores").join(artifact);
                    let wanted = crate::export_cores::Wanted {
                        component: &core.core.component,
                        platform: target,
                        cache: &cache,
                        present: resolve_cached(kit, Some(&cache), &relative).is_file(),
                    };
                    crate::export_cores::prepare(&[wanted], transport, |_| {})
                        .map_err(|_| "We could not download the core. Try again later.".to_owned())?;
                    Ok(CoreSource::new(resolve_cached(kit, Some(&cache), &relative), kit, &cache, core))
                });
                result.clone().map(|source| (target, source))
            }).collect()
        })
    }
}

impl Library {
    /// Update one installed game with the core a new export would use.
    pub fn update_core(
        &self,
        identity: &str,
        kit: &Path,
        cache: &Path,
        transport: &dyn Transport,
    ) -> Result<CoreUpdate, String> {
        CoreUpdates::new(kit, cache).update(self, identity, transport)
    }

    #[cfg(test)]
    pub(crate) fn change_core(
        &self,
        identity: &str,
        kit: &Path,
        cache: &Path,
        newest: impl FnOnce(&GameCore, &[Target]) -> Result<Vec<(Target, PathBuf)>, String>,
    ) -> Result<CoreUpdate, String> {
        self.apply_core(identity, kit, &mut BTreeMap::new(), |core, targets| {
            Ok(newest(core, targets)?.into_iter()
                .map(|(target, path)| (target, CoreSource::new(path, kit, cache, core)))
                .collect())
        })
    }

    /// Put the core `newest` gives for the game `identity` into the game,
    /// when it differs from the core the game has. `newest` gives a file for
    /// each target of the game.
    fn apply_core(
        &self,
        identity: &str,
        kit: &Path,
        checked: &mut BTreeMap<PathBuf, [u8; 32]>,
        newest: impl FnOnce(&GameCore, &[Target]) -> Result<Vec<(Target, CoreSource)>, String>,
    ) -> Result<CoreUpdate, String> {
        let (app, _guard) = self.app_to_change(identity, "update")?;
        let mut pack = match self.layout {
            Layout::Windows => Some(windows_pack::open_pack(&app).map_err(|e| e.to_string())?),
            Layout::Macos => None,
        };
        let (manifest, targets) = match &mut pack {
            Some(pack) => (pack.manifest().map_err(|e| e.to_string())?, vec![Target::WindowsX86_64]),
            None => (game_manifest(&app.join("Contents/Resources"))?, macos_app_targets(&app).map_err(|e| e.message)?),
        };
        let target = *targets.first().ok_or("The game runs on no computer we know.")?;
        let core = GameCore::read(manifest, target)?;
        let sources = newest(&core, &targets)?;
        let licence_name = &core.core.license_file;
        let licence = &sources.first().ok_or("The game has no core.")?.1.licence;
        if let Some(pack) = pack {
            let [(Target::WindowsX86_64, source)] = sources.as_slice() else {
                return Err("A Windows game has one core.".into());
            };
            let source = &source.binary;
            let expected = match checked.get(source) {
                Some(hash) => *hash,
                None => {
                    let image = check_windows_core(source).map_err(|e| e.message)?;
                    let hash = Sha256::digest(image).into();
                    checked.insert(source.clone(), hash);
                    hash
                }
            };
            if pack.core_digest()? == expected {
                return Ok(CoreUpdate::Current);
            }
            let work = Work::beside(&app)?;
            let program = work.path.join("game.exe");
            pack.replace_core(source, expected, licence_name, licence, &program)?;
            work.replace(&program, &app)?;
        } else {
            // Compare the signed, relocated library. Raw downloads differ from the installed bytes.
            let work = Work::beside(&app)?;
            let finished = work.path.join(&core.file);
            let builds: Vec<_> = sources.iter().map(|(target, source)| (*target, source.binary.clone())).collect();
            finish_macos_core(&builds, &finished, &app, core.system_name).map_err(|e| e.message)?;
            if digest(&finished)? == digest(&app.join("Contents/Resources").join(&core.file))? {
                return Ok(CoreUpdate::Current);
            }
            let staged = stage_mac_app(&app, &work)?;
            let resources = staged.join("Contents/Resources");
            copy(&finished, &resources.join(&core.file))?;
            let shipped = resources.join("Legal/Licenses").join(licence_name);
            if licence.is_file() && shipped.is_file() {
                copy(licence, &shipped)?;
            }
            let recipe = own_recipe(&resources, identity)?;
            let request = rebuild_request(recipe, ExportTarget::Macos, &work, kit, None, None);
            seal_macos_app(&staged, &request, identity).map_err(|error| error.message)?;
            work.replace(&staged, &app)?;
        }
        Ok(CoreUpdate::Updated)
    }

    /// Build the game `identity` again from its recipe with the runtime kit
    /// `kit`, with the core it has and its identity, and put the new game in
    /// place of its app. Its data folder, named after its identity, stays.
    pub fn update_engine(&self, identity: &str, kit: &Path) -> Result<(), String> {
        let platform = match self.layout {
            Layout::Windows => ExportTarget::Windows,
            Layout::Macos => ExportTarget::Macos,
        };
        let (app, _guard) = self.app_to_change(identity, "update")?;
        let work = Work::beside(&app)?;
        let resources = stage_resources(self.layout, &app, &work)?;
        let mut recipe = own_recipe(&resources, identity)?;
        let existing = match self.layout {
            Layout::Windows => crate::packaging::supporting::resolve(&resources, &app, &self.root, identity)?,
            Layout::Macos => None,
        };
        if let Some(folder) = &existing {
            let content = resources.join("content");
            for path in std::iter::once(&mut recipe.game.rom)
                .chain(recipe.game.files.added.iter_mut())
                .chain(recipe.game.enhancements.texture_pack.iter_mut())
            {
                if let Ok(relative) = path.strip_prefix(&content) {
                    *path = folder.root.join(relative);
                }
            }
        }
        let core = resources.join(game_manifest(&resources)?["core"].as_str().unwrap_or_default());
        // The licence text of the core the game has, which we keep with it.
        let cache = work.path.join("cache");
        let licences = cache.join("licenses");
        fs::create_dir_all(&licences).map_err(|error| format!("We could not create {}: {error}", licences.display()))?;
        if let Ok(entries) = fs::read_dir(resources.join("Legal/Licenses")) {
            for entry in entries.flatten().filter(|entry| entry.path().is_file()) {
                copy(&entry.path(), &licences.join(entry.file_name()))?;
            }
        }
        let request = rebuild_request(recipe, platform, &work, kit, Some(core), Some(cache));
        let made = rebuild_game(&request, existing).map_err(|error| error.message)?;
        work.replace(&made.app_path, &app)
    }
}
