pub mod achievements;
pub mod artwork;
pub mod builder;
pub mod chd_disc;
pub mod cores;
pub mod content;
pub mod controls;
pub mod disc_menu;
pub mod discs;
pub mod dumps;
pub mod enhancements;
pub mod export_cores;
pub mod export_error;
mod files;
pub mod game;
pub mod game_data;
pub mod game_library;
mod helper;
pub mod meta_binds;
pub mod icons;
/// What we need for the builder's Windows installer. A Mac builder has no
/// installer.
#[cfg(windows)]
pub mod installation;
pub mod kits;
pub(crate) mod launch_contract;
pub mod licences;
pub mod lists;
pub mod mach_o;
pub mod menu;
pub mod hotkeys;
pub mod metadata;
pub mod pad_positions;
pub mod pads;
pub mod packaging;
pub mod patches;
pub mod patching;
pub mod player_settings;
pub mod ppf;
mod portable_executable;
pub mod projects;
mod publish;
pub mod repo;
#[cfg(test)]
mod retroarch_probe;
pub mod shader_format;
mod shader_preset;
pub mod shader_source;
pub mod shaders;
pub mod scene_layout;
pub mod systems;
pub mod target;
pub mod traveling;

pub mod themes;
pub mod tv_system;
pub mod video;
pub mod volume;
mod windows_program;

#[cfg(test)]
mod measure;

/// The ROM-in-a-Box web address, which is the engine package's homepage.
pub const WEBSITE: &str = env!("CARGO_PKG_HOMEPAGE");

/// The repository of the engine package, where we publish the releases.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Where a person reports a bug: a new issue in the engine package's repository.
pub const BUG_REPORTS: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

/// The web address without its scheme, `www.rominabox.app`.
pub fn website_name() -> &'static str {
    WEBSITE.trim_start_matches("https://")
}
