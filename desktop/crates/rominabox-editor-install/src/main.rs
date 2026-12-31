#![cfg_attr(windows, windows_subsystem = "windows")]
//! Separate, on-demand installer. The game passes only its request document.
//! All download and installation decisions are made outside the game.
#[cfg(any(windows, target_os = "macos"))]
mod install;
#[cfg(any(windows, target_os = "macos"))]
mod release;
#[cfg(any(windows, test))]
mod setup;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    install::run();
}
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}
