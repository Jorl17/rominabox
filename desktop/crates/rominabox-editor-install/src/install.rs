use crate::release::{self, Result};
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;
use tempfile::NamedTempFile;

const EDIT_SETTINGS: &str = "To edit custom settings";
const BUILDER: &str = "ROM-in-a-Box builder";
const OFFLINE: &str = "Couldn’t reach the download server.";
const DISK: &str = "Couldn’t save the download. Check the available space.";
const CANCEL: &str = "";
const FAILED: &str = "We couldn’t install the builder.";
const OPEN: &str = "We couldn’t open game settings.";
const POLL: Duration = Duration::from_millis(50);
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

extern "C" {
    // Negative progress spins, 0..1 shows progress, 2 hides it.
    fn show_dialog(
        title: *const i8,
        body: *const i8,
        action: *const i8,
        progress: f64,
        cancel: i32,
    ) -> i32;
}

struct Prompt {
    request: PathBuf,
    contents: String,
    update: bool,
    accepted: bool,
}

impl Prompt {
    fn current(&self) -> bool {
        fs::read_to_string(&self.request).is_ok_and(|text| text == self.contents)
    }

    fn show(&mut self, body: &str, action: &str, progress: f64, cancel: bool) -> Result<()> {
        if cancel && !self.current() {
            return Err(CANCEL);
        }
        let title = CString::new(if self.update {
            "Update required"
        } else {
            "Edit custom settings"
        })
        .unwrap();
        let body = CString::new(body).unwrap();
        let action = CString::new(action).unwrap();
        match unsafe {
            show_dialog(
                title.as_ptr(),
                body.as_ptr(),
                action.as_ptr(),
                progress,
                cancel as i32,
            )
        } {
            -1 if cancel => Err(CANCEL),
            1 if !action.is_empty() => {
                self.accepted = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn ask(&mut self, checking: bool, size: Option<u64>) -> Result<()> {
        if self.accepted {
            return self.show("Checking for the builder…", "", -1., true);
        }
        let size = size
            .map(|s| format!(" ({:.1} MB)", s as f64 / 1e6))
            .unwrap_or_default();
        let body = if self.update {
            format!("{EDIT_SETTINGS} for this game, you need a newer version of the {BUILDER}.\n\nUpdate now?")
        } else {
            format!("{EDIT_SETTINGS}, you need to install the {BUILDER}. It’s lightweight{size}.\n\nInstall now?")
        };
        self.show(
            &body,
            if self.update { "Update" } else { "Install" },
            if checking { -1. } else { 2. },
            true,
        )
    }

    // Use the OS copy of curl. Disable user configuration, bound both the
    // response and connection, and never leave a downloader running on Cancel.
    fn fetch(&mut self, path: &Path, url: &str, package: Option<&release::Offer>) -> Result<()> {
        let limit = if package.is_some() {
            release::MAX_PACKAGE
        } else {
            1024 * 1024
        };
        let mut command = platform::curl();
        let mut child = command
            .args([
                "-q",
                "--fail",
                "--silent",
                "--location",
                "--proto",
                "=https",
                "--connect-timeout",
                "7",
                "--speed-limit",
                "1",
                "--speed-time",
                "15",
                "--max-time",
                if package.is_some() { "900" } else { "12" },
                "--max-filesize",
                &limit.to_string(),
                "--output",
            ])
            .arg(path)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| OFFLINE)?;
        loop {
            let bytes = fs::metadata(path).map_or(0, |m| m.len());
            let status = if bytes > limit {
                Err(release::INVALID)
            } else if let Some(offer) = package {
                self.show(
                    "Downloading the builder…",
                    "",
                    offer.size.map_or(-1., |total| bytes as f64 / total as f64),
                    true,
                )
            } else {
                self.ask(true, None)
            };
            if let Err(error) = status {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
            if let Some(end) = child.try_wait().map_err(|_| OFFLINE)? {
                return match end.code() {
                    Some(0) => Ok(()),
                    Some(23) => Err(DISK),
                    Some(63) => Err(release::INVALID),
                    _ => Err(OFFLINE),
                };
            }
            sleep(POLL);
        }
    }

    fn check(&mut self, dir: &Path) -> Result<release::Offer> {
        let manifest = dir.join("latest.json");
        for url in release::feeds() {
            match self.fetch(&manifest, &url, None) {
                Ok(()) => {
                    return release::offer(&fs::read(&manifest).map_err(|_| DISK)?, platform::key())
                }
                Err(OFFLINE) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(OFFLINE)
    }

    fn install(&mut self) -> Result<()> {
        let temp = tempfile::tempdir().map_err(|_| DISK)?;
        self.ask(true, None)?;
        let mut checked = self.check(temp.path());
        if matches!(checked, Err(CANCEL)) {
            return Err(CANCEL);
        }
        while !self.accepted {
            self.ask(false, checked.as_ref().ok().and_then(|o| o.size))?;
            sleep(POLL);
        }
        if matches!(checked, Err(OFFLINE)) {
            checked = self.check(temp.path());
        }
        let offer = checked?;
        let path = temp.path().join(platform::PACKAGE);
        self.fetch(&path, &offer.url, Some(&offer))?;
        self.show("Verifying the download…", "", -1., true)?;
        offer.verify(&fs::read(&path).map_err(|_| DISK)?)?;
        self.show("Installing the builder…", "", -1., true)?;
        self.show("Installing the builder…", "", -1., false)?;
        platform::install(&path, &offer.version, self.update, || {
            let _ = self.show("Installing the builder…", "", -1., false);
        })
    }

    fn start(&mut self) -> Result<()> {
        let mut installed = false;
        loop {
            let outcome = if !installed { self.install() } else { Ok(()) }.and_then(|_| {
                installed = true;
                self.show("Opening game settings…", "", -1., true)?;
                platform::open(&self.request)
            });
            match outcome {
                Ok(()) => return Ok(()),
                Err(CANCEL) => return Err(CANCEL),
                Err(reason) => {
                    self.accepted = false;
                    while !self.accepted {
                        self.show(reason, "Retry", 2., true)?;
                        sleep(POLL);
                    }
                }
            }
        }
    }
}

fn token(text: &str) -> Option<&str> {
    text.strip_prefix("1\n")?
        .strip_suffix('\n')
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn run() {
    let Some((request, update)) = platform::request() else {
        return;
    };
    if !request.is_absolute()
        || request.file_name().and_then(|s| s.to_str()) != Some("edit.ribsettings")
        || fs::symlink_metadata(&request).map_or(true, |m| !m.is_file() || m.len() != 35)
    {
        return;
    }
    let Ok(contents) = fs::read_to_string(&request) else {
        return;
    };
    let Some(session) = token(&contents) else {
        return;
    };
    let data = request.parent().unwrap();
    let Ok(tmp) = NamedTempFile::new_in(data) else {
        return;
    };
    if tmp.as_file().try_lock().is_err() {
        return;
    }
    let Ok(_lock) = tmp.persist_noclobber(data.join("edit-installing")) else {
        return;
    };
    let mut prompt = Prompt {
        request: request.clone(),
        contents: contents.clone(),
        update,
        accepted: false,
    };
    if prompt.start().is_err() && prompt.current() {
        let reply = format!("session = \"{session}\"\n");
        if let Ok(tmp) = NamedTempFile::new_in(data) {
            if fs::write(tmp.path(), reply).is_ok() {
                let _ = tmp.persist_noclobber(data.join("edit-reply.cfg"));
            }
        }
    }
}

#[cfg(test)]
#[test]
fn accepts_only_a_versioned_editor_session() {
    assert!(token("1\n0123456789abcdef0123456789abcdef\n").is_some());
    assert!(token("2\n0123456789abcdef0123456789abcdef\n").is_none());
    assert!(token("1\n..\n").is_none());
}
