use super::{Result, FAILED, OPEN, POLL};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

extern "C" {
    fn builder_path(path: *mut u16, count: u32) -> i32;
    fn GetSystemDirectoryW(path: *mut u16, size: u32) -> u32;
}
pub const PACKAGE: &str = "builder-setup.exe";
pub fn request() -> Option<(PathBuf, bool)> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next()?;
    let request = PathBuf::from(args.next()?);
    if flag != "--edit-game" || args.next().is_some() {
        return None;
    }
    let mut path = [0u16; 32768];
    Some((
        request,
        unsafe { builder_path(path.as_mut_ptr(), path.len() as u32) } != 0,
    ))
}
pub fn key() -> &'static str {
    "windows-x86_64"
}
pub fn curl() -> Command {
    let mut buf = [0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let dir = String::from_utf16(&buf[..length]).expect("Windows system directory");
    assert!(Path::new(&dir).is_absolute());
    let mut command = Command::new(Path::new(&dir).join("curl.exe"));
    command.creation_flags(0x08000000);
    command
}
pub fn install(path: &Path, _version: &str, update: bool, mut tick: impl FnMut()) -> Result<()> {
    let mut child = Command::new(path)
        .args(crate::setup::arguments(update))
        .spawn()
        .map_err(|_| FAILED)?;
    loop {
        tick();
        if let Some(status) = child.try_wait().map_err(|_| FAILED)? {
            return if status.success() {
                Ok(())
            } else {
                Err(FAILED)
            };
        }
        std::thread::sleep(POLL);
    }
}
pub fn open(request: &Path) -> Result<()> {
    let mut path = [0u16; 32768];
    if unsafe { builder_path(path.as_mut_ptr(), path.len() as u32) } != 1 {
        return Err(OPEN);
    }
    let end = path.iter().position(|v| *v == 0).ok_or(OPEN)?;
    let exe = PathBuf::from(String::from_utf16(&path[..end]).map_err(|_| OPEN)?);
    if !exe.is_absolute() || !exe.is_file() {
        return Err(OPEN);
    }
    Command::new(exe)
        .arg("--edit-game")
        .arg(request)
        .spawn()
        .map(|_| ())
        .map_err(|_| OPEN)
}
