//! Expand replacement images under a private temporary directory.
use super::*;
use sevenz_rust2::{ArchiveReader, Password};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

fn named(path: &Path) -> bool {
    dolphin::texture_name(path).is_some()
        || path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.split_once('#'))
            .is_some_and(|(title, _)| {
                !title.is_empty() && loose::rice_filename(title, path).is_some()
            })
}

pub(super) fn candidate(path: &Path) -> Result<bool, String> {
    let mut matched = false;
    let mut fly = 0;
    let mut inspect = |name: &str| {
        let p = Path::new(name);
        if super::super::drop_selection::game_candidate(p) {
            return false;
        }
        matched |= named(p) || (extension_of(path) == "7z" && distinctive_replacement(p));
        if loose::flycast_filename(p).is_some() {
            fly += 1;
            matched |= p.ancestors().any(|d| {
                d.file_name().is_some_and(|n| {
                    n.eq_ignore_ascii_case("flycast") || n.eq_ignore_ascii_case("textures")
                })
            });
        }
        true
    };
    let valid = if extension_of(path) == "7z" {
        let archive = sevenz_rust2::Archive::open(path)
            .map_err(|_| "Couldn’t open this 7z archive. Choose a complete, unencrypted pack.")?;
        archive
            .files
            .iter()
            .filter(|e| !e.is_directory())
            .all(|e| inspect(e.name()))
    } else {
        let Ok(file) = File::open(path) else {
            return Ok(false);
        };
        let Ok(zip) = ZipArchive::new(BufReader::new(file)) else {
            return Ok(false);
        };
        let valid = zip.file_names().filter(|n| !n.ends_with('/')).all(inspect);
        valid
    };
    Ok(valid && (matched || fly >= 2))
}

fn unpack(path: &Path, cancel: &AtomicBool) -> Result<tempfile::TempDir, String> {
    let temp = tempfile::tempdir().map_err(|_| "Couldn’t create a temporary texture folder.")?;
    let mut bytes = 0u64;
    let mut count = 0;
    let mut write = |name: &str, size: u64, input: &mut dyn Read| -> io::Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("Cancelled"));
        }
        let item = Path::new(name);
        if name.contains('\\')
            || super::super::validate_relative_content_path(item).is_err()
            || item.components().count() > 64
            || name
                .split('/')
                .any(|p| p.ends_with(['.', ' ']) || p.contains('\0'))
        {
            return Err(io::Error::other("Unsafe archive path."));
        }
        bytes = bytes.saturating_add(size);
        count += 1;
        if size > 512 << 20 || bytes > 64u64 << 30 || count > 500_000 {
            return Err(io::Error::other("Texture archive too large."));
        }
        if !matches!(
            extension_of(item).as_str(),
            "png" | "dds" | "bmp" | "jpg" | "jpeg"
        ) {
            // A solid 7z shares its stream between entries.
            if extension_of(path) == "7z" {
                io::copy(&mut input.take(size), &mut io::sink())?;
            }
            return Ok(());
        }
        let dest = temp.path().join(item);
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut out = File::create_new(dest)?;
        if io::copy(&mut input.take(size + 1), &mut out)? != size {
            return Err(io::Error::other("Incomplete texture."));
        }
        Ok(())
    };
    if extension_of(path) == "7z" {
        let mut archive =
            ArchiveReader::open(path, Password::empty()).map_err(|_| unreadable(path))?;
        archive
            .for_each_entries(|e, stream| {
                if !e.is_directory() {
                    let attr = e.windows_attributes();
                    if attr & 0x400 != 0 || attr >> 28 == 10 {
                        return Err(sevenz_rust2::Error::Other("Link in texture archive".into()));
                    }
                    write(e.name(), e.size(), stream)?;
                }
                Ok(true)
            })
            .map_err(|e| format!("Couldn’t unpack this 7z texture pack. {e}"))?;
    } else {
        let mut zip = ZipArchive::new(BufReader::new(
            File::open(path).map_err(|_| unreadable(path))?,
        ))
        .map_err(|_| unreadable(path))?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|_| unreadable(path))?;
            if entry.is_symlink() || entry.enclosed_name().is_none() {
                return Err("Unsafe ZIP entry.".into());
            }
            if !entry.is_dir() {
                let name = entry.name().to_owned();
                write(&name, entry.size(), &mut entry)
                    .map_err(|e| format!("Couldn’t unpack this ZIP. {e}"))?
            }
        }
    }
    Ok(temp)
}

impl TextureAdapter {
    /// Estimate unpacked bytes from the archive directory. Editing unrelated
    /// options must never decompress an entire pack to predict the layout.
    pub(crate) fn archive_size(
        self,
        path: &Path,
        merge: bool,
        convert: bool,
    ) -> Result<Option<(u64, usize)>, String> {
        match extension_of(path).as_str() {
            "7z" => {
                let archive = sevenz_rust2::Archive::open(path).map_err(|_| unreadable(path))?;
                let bytes = archive
                    .files
                    .iter()
                    .fold(0u64, |sum, e| sum.saturating_add(e.size()));
                Ok(Some((bytes, archive.files.len())))
            }
            "zip" if merge || convert || !self.keeps_zip() => {
                let mut zip = ZipArchive::new(BufReader::new(
                    File::open(path).map_err(|_| unreadable(path))?,
                ))
                .map_err(|_| unreadable(path))?;
                let mut bytes = 0u64;
                for i in 0..zip.len() {
                    let entry = zip.by_index_raw(i).map_err(|_| unreadable(path))?;
                    bytes = bytes.saturating_add(entry.size());
                }
                Ok(Some((bytes, zip.len())))
            }
            _ => Ok(None),
        }
    }

    /// A single native ZIP can stay compressed. Multiple packs need individual
    /// image destinations so the order is independent of directory iteration.
    pub(crate) fn plan(
        self,
        game: &Path,
        path: &Path,
        merge: bool,
        cancel: &AtomicBool,
    ) -> Result<TexturePack, String> {
        let ext = extension_of(path);
        let mut result =
            if metadata(path)?.is_file() && (ext == "7z" || (ext == "zip" && !self.keeps_zip())) {
                if self == Self::Pcee2 {
                    Pcee2Pack::for_game(game)?.check_serial(&path.with_extension(""))?;
                }
                let dir = unpack(path, cancel)?;
                let mut plan = self.loose_plan(game, dir.path())?;
                plan.scratch.push(dir);
                plan
            } else {
                self.loose_plan(game, path)?
            };
        if merge
            && self.keeps_zip()
            && result
                .files
                .iter()
                .any(|f| extension_of(&f.source) == "zip")
        {
            let mut expanded = TexturePack::default();
            for f in &result.files {
                if extension_of(&f.source) == "zip" {
                    let dir = unpack(&f.source, cancel)?;
                    let part = self.loose_plan(game, dir.path())?;
                    expanded.bytes += part.bytes;
                    expanded.files.extend(part.files);
                    expanded.scratch.push(dir);
                } else {
                    expanded.bytes += metadata(&f.source)?.len();
                    expanded.files.push(f.clone());
                }
            }
            for f in &expanded.files {
                if image_format(
                    File::open(&f.source).map_err(|_| unreadable(&f.source))?,
                    &extension_of(&f.source),
                    metadata(&f.source)?.len(),
                ) == Some(ImageFormat::Bc7)
                {
                    expanded.bc7.loose(&f.source);
                }
            }
            expanded.count = expanded.files.len();
            expanded.scratch.append(&mut result.scratch);
            return Ok(expanded);
        }
        Ok(result)
    }
}
