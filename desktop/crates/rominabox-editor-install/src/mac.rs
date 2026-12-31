use super::{Result, FAILED, OPEN, POLL};
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::process::Command;

extern "C" {
    fn open_request(update: *mut i32) -> *const i8;
    fn replace_builder(path: *const i8, version: *const i8) -> i32;
}
pub const PACKAGE: &str = "builder.app.tar.gz";
pub fn request() -> Option<(PathBuf, bool)> {
    let mut update = 0;
    let path = unsafe { open_request(&mut update) };
    if path.is_null() {
        return None;
    }
    Some((
        PathBuf::from(unsafe { CStr::from_ptr(path) }.to_str().ok()?),
        update != 0,
    ))
}
pub fn key() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "darwin-aarch64"
    } else {
        "darwin-x86_64"
    }
}
pub fn curl() -> Command {
    Command::new("/usr/bin/curl")
}
fn destination() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or(FAILED)?;
    Ok(PathBuf::from(home).join("Applications/ROM-in-a-Box.app"))
}
pub fn install(path: &Path, version: &str, _update: bool, mut tick: impl FnMut()) -> Result<()> {
    let dest = destination()?;
    let parent = dest.parent().ok_or(FAILED)?;
    std::fs::create_dir_all(parent).map_err(|_| FAILED)?;
    let dir = tempfile::tempdir_in(parent).map_err(|_| FAILED)?;
    let app = dir.path().join("ROM-in-a-Box.app");
    let mut tar = Command::new("/usr/bin/tar");
    tar.env_remove("TAR_OPTIONS")
        .arg("-xzf")
        .arg(path)
        .arg("-C")
        .arg(dir.path());
    let mut check = Command::new("/usr/bin/codesign");
    check.args(["--verify", "--strict", "--deep"]).arg(&app);
    for cmd in [&mut tar, &mut check] {
        let mut child = cmd.spawn().map_err(|_| FAILED)?;
        loop {
            tick();
            if let Some(status) = child.try_wait().map_err(|_| FAILED)? {
                if !status.success() {
                    return Err(FAILED);
                }
                break;
            }
            std::thread::sleep(POLL);
        }
    }
    let path = std::ffi::CString::new(app.as_os_str().as_encoded_bytes()).map_err(|_| FAILED)?;
    let version = std::ffi::CString::new(version).map_err(|_| FAILED)?;
    match unsafe { replace_builder(path.as_ptr(), version.as_ptr()) } {
        1 => Ok(()),
        2 => Err("Close the builder before updating it."),
        _ => Err(FAILED),
    }
}
pub fn open(request: &Path) -> Result<()> {
    Command::new("/usr/bin/open")
        .arg("-a")
        .arg(destination()?)
        .arg(request)
        .status()
        .ok()
        .filter(|s| s.success())
        .map(|_| ())
        .ok_or(OPEN)
}
