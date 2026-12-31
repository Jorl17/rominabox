//! A Windows game: the packager. We write the icons and names into its
//! programs with `crate::windows_program`.

use super::app_files::{copy_file, tree_size};
use super::{kit_file, system_libraries, ErrorStage, ExportError, ExportRequest, Packager};
use crate::icons;
use crate::launch_contract::{app_file, core_file, shipped, windows_part};
use crate::target::Target;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The longest per-user data folder that we unpack a Windows game under, for
/// a local account name of twenty characters, the longest Windows allows.
pub const LONGEST_LOCAL_APP_DATA: &str = r"C:\Users\fcporto-campeao-2026\AppData\Local";

/// The longest path that can be opened on Windows, whatever the program.
pub const LONGEST_PATH: usize = 259;

/// The longest possible path of `inside`, a path among the menu assets, in an
/// unpacked Windows game, under the longest per-user data folder.
pub fn longest_menu_asset_path(inside: &Path) -> String {
    let runtime = format!(
        "{}-{}",
        super::launch_plan::runtime_folder(&"0".repeat(super::launch_plan::IDENTITY_CHARS)),
        "0".repeat(super::windows_pack::PACK_ID_CHARS)
    );
    let path = Path::new(&runtime)
        .join(windows_part!(Resources))
        .join(app_file!(MenuAssets))
        .join(inside);
    format!("{LONGEST_LOCAL_APP_DATA}\\{}", path.to_string_lossy()).replace('/', "\\")
}

/// A Windows game: one program, the launcher, with the game packed inside it
/// (`windows_pack`). We first lay it out as the folder it unpacks into, with
/// the launcher next to `Resources`, the game's files, and `Runtime`, the
/// player. The player is one program that uses only what Windows has.
#[derive(Default)]
pub(super) struct WindowsPackager {
    app: PathBuf,
    resources: PathBuf,
    player: PathBuf,
    launcher: PathBuf,
    core: PathBuf,
    identity: String,
    preferences: super::WindowsContent,
    supporting: Option<PathBuf>,
    existing: Option<super::supporting::Existing>,
}

impl WindowsPackager {
    const TARGET: Target = Target::WindowsX86_64;

    pub(super) fn new(existing: Option<super::supporting::Existing>) -> Self {
        Self { existing, ..Self::default() }
    }
}

impl Packager for WindowsPackager {
    fn check_host(&self) -> Result<(), ExportError> {
        // We sign and compile nothing, so someone can make a Windows game on
        // any machine with a Windows kit.
        Ok(())
    }

    fn player_in_kit(&self) -> PathBuf {
        kit_file(Self::TARGET, "player")
    }

    fn lay_out(&mut self, app: &Path) -> Result<PathBuf, ExportError> {
        self.app = app.to_path_buf();
        self.resources = app.join(windows_part!(Resources));
        self.player = app.join(windows_part!(Player));
        let name = app.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.launcher = app.join(format!("{name}.exe"));
        fs::create_dir_all(&self.resources)
            .map_err(|error| ExportError::io(ErrorStage::Stage, &self.resources, error))?;
        Ok(self.resources.clone())
    }

    fn place_player(&mut self, runtime_kit: &Path) -> Result<(), ExportError> {
        copy_file(&runtime_kit.join(self.player_in_kit()), &self.player)
    }

    fn core_file(&self) -> &'static str {
        core_file!(Windows)
    }

    /// A Windows game has one target, so one core.
    fn place_core(
        &mut self,
        builds: &[(Target, PathBuf)],
        destination: &Path,
        _system_name: &str,
    ) -> Result<(), ExportError> {
        match builds {
            [(_, only)] => copy_file(only, destination),
            several => Err(ExportError::new(
                ErrorStage::Stage,
                format!("a Windows game has one core, not {}", several.len()),
            )),
        }
    }

    fn stage_dependencies(
        &mut self,
        _runtime_kit: &Path,
        core: &Path,
        _cancelled: &AtomicBool,
    ) -> Result<(), ExportError> {
        // We checked the player and the launcher when we built them, but a
        // core comes from a download, so we check it here.
        self.core = core.to_path_buf();
        check_core(core).map(drop)
    }

    fn install_launcher(&mut self, runtime_kit: &Path) -> Result<(), ExportError> {
        // The person opens the launcher, so it has the game's name.
        copy_file(&runtime_kit.join(kit_file(Self::TARGET, "launcher")), &self.launcher)
    }

    fn describe(
        &mut self,
        request: &ExportRequest,
        identity: &str,
        _staging: &Path,
    ) -> Result<(), ExportError> {
        self.identity = identity.to_string();
        self.preferences = request.game.windows_content;
        let default_icon = icons::default_icon_path(&request.runtime_kit);
        let icon = request
            .game.icon
            .as_deref()
            .or(default_icon.as_deref())
            .map(icons::windows_icon)
            .transpose()?;
        for program in [&self.launcher, &self.player] {
            crate::windows_program::describe(program, icon.as_deref(), &request.game.title)?;
        }
        Ok(())
    }

    fn finishing(&self) -> Option<&'static str> {
        None
    }

    fn finish(
        &mut self,
        _request: &ExportRequest,
        _identity: &str,
        _staging: &Path,
        _cancelled: &AtomicBool,
    ) -> Result<(), ExportError> {
        Ok(())
    }

    fn existing_content(&self) -> Option<&super::supporting::Existing> {
        self.existing.as_ref()
    }

    fn supporting_folder(&self) -> Option<&Path> {
        self.supporting.as_deref()
    }

    fn deliver(
        &mut self,
        app: &Path,
        staging: &Path,
        name: &str,
        cancelled: &AtomicBool,
    ) -> Result<PathBuf, ExportError> {
        self.deliver_with_limit(app, staging, name, cancelled, super::windows_pack::PROGRAM_LIMIT)
    }

    fn runtime_bytes(&self) -> Result<u64, ExportError> {
        Ok(tree_size(&self.player)?
            + tree_size(&self.app.join("Runtime/editor-install.exe"))?
            + tree_size(&self.launcher)?
            + tree_size(&self.core)?
            + tree_size(&self.resources.join(app_file!(MenuAssets)))?
            + tree_size(&self.resources.join(shipped!(Autoconfig).0))?)
    }
}


/// `names` as a list in a sentence: "a", "a and b", "a, b and c".
fn spoken(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Refuse a Windows core that needs a library Windows does not have, with
/// which the game would fail when the core loads.
/// Return the checked bytes so an updater can compare exactly the image it validated.
pub(crate) fn check_core(core: &Path) -> Result<Vec<u8>, ExportError> {
    let image = fs::read(core).map_err(|error| ExportError::io(ErrorStage::Dependencies, core, error))?;
    let imported = crate::portable_executable::imports(&image).map_err(|message| {
        ExportError::new(ErrorStage::Dependencies, format!("{}: {message}", core.display()))
    })?;
    let system = system_libraries(Target::WindowsX86_64);
    let foreign: Vec<String> = imported
        .into_iter()
        .filter(|name| {
            let name = name.to_ascii_lowercase();
            !system.contains(&name) && !name.starts_with("api-ms-win-")
        })
        .collect();
    if foreign.is_empty() {
        Ok(image)
    } else {
        Err(ExportError::new(
            ErrorStage::CoreLibraries,
            format!(
                "The emulator for this console needs {}, which Windows does not include, so the game would not start. Try again later: a newer version of the emulator may not need it.",
                spoken(&foreign)
            ),
        ))
    }
}

impl WindowsPackager {
    fn deliver_with_limit(
        &mut self,
        app: &Path,
        staging: &Path,
        name: &str,
        cancelled: &AtomicBool,
        budget: u64,
    ) -> Result<PathBuf, ExportError> {
        let program = staging.join(name);
        let runtime = super::launch_plan::runtime_folder(&self.identity);
        if let Some(existing) = &self.existing {
            let index = self.resources.join(super::supporting::INDEX);
            fs::write(&index, &existing.index).map_err(|e| ExportError::io(ErrorStage::Stage, &index, e))?;
            super::windows_pack::pack(app, &self.launcher, &runtime, &program, cancelled)?;
            return Ok(program);
        }
        let content = self.resources.join("content");
        let embedded = self.preferences.layout == super::ContentLayout::Automatic
            && super::windows_pack::fits(app, &self.launcher, budget, cancelled)?
            && super::windows_pack::pack_with_limit(app, &self.launcher, &runtime, &program, cancelled, budget)?;
        if !embedded {
            self.supporting = Some(super::supporting::detach(
                &content, &program, &self.identity, self.preferences.installation, cancelled,
            )?);
            super::windows_pack::pack(app, &self.launcher, &runtime, &program, cancelled)?;
        }
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packaging::windows_pack;
    use rominabox_scratch::Scratch;

    #[test]
    fn flycast_imports_are_available_on_windows() {
        let root = Scratch::dir("rominabox-flycast-imports");
        let core = root.join("flycast_libretro.dll");
        let image = crate::portable_executable::image_importing(&[
            "ADVAPI32.dll",
            "bcrypt.dll",
            "D3DCOMPILER_47.dll",
            "IPHLPAPI.DLL",
            "KERNEL32.dll",
            "msvcrt.dll",
            "MSWSOCK.dll",
            "WININET.dll",
            "WS2_32.dll",
        ]);
        std::fs::write(&core, image).unwrap();
        super::check_core(&core).unwrap();
    }

    #[test]
    fn a_disc_with_compressible_samples_can_still_need_a_folder() {
        let root = Scratch::dir("rominabox-pack-miss");
        let app = root.join("Game");
        let mut game = WindowsPackager {
            identity: "a".repeat(super::super::launch_plan::IDENTITY_CHARS),
            ..Default::default()
        };
        let content = game.lay_out(&app).unwrap().join("content");
        fs::create_dir(&content).unwrap();
        fs::write(&game.launcher, b"MZ launcher").unwrap();
        // Sparse blank sectors at the sample points hide the incompressible data in between.
        let mut disc = vec![0u8; 64 << 20];
        let mut x = 1u32;
        for word in disc.chunks_exact_mut(4) {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            word.copy_from_slice(&x.to_le_bytes());
        }
        let sample = 256 << 10;
        for i in 0..17 {
            let at = (disc.len() - sample) * i / 16;
            disc[at..at + sample].fill(0);
        }
        fs::write(content.join("disc.iso"), &disc).unwrap();
        let cancel = AtomicBool::new(false);
        let limit = 42 << 20;
        assert!(windows_pack::fits(&app, &game.launcher, limit, &cancel).unwrap());
        let program = game.deliver_with_limit(&app, &root, "Game.exe", &cancel, limit).unwrap();
        assert!(fs::metadata(&program).unwrap().len() < limit);
        let index = windows_pack::content_index(&program).unwrap().unwrap();
        assert!(index.contains("Game Data"));
        assert!(index.contains("disc.iso"));
        let saved = game.supporting_folder().unwrap().join("disc.iso");
        assert!(fs::read(saved).unwrap() == disc);
    }
}
