//! A core update rewrites only the core and its licence. Retain the launcher,
//! dialog assets and other frames exactly as the author shipped them.

use super::*;
use crate::launch_contract::{core_file, windows_part};

fn resource(name: &str) -> String {
    format!("{}/{name}", windows_part!(Resources))
}

impl PackedGame {
    pub(crate) fn manifest(&mut self) -> io::Result<serde_json::Value> {
        let runtime = base_runtime(&self.runtime)?;
        if self.runtime != format!("{runtime}-{}", revision(self.head_hash, &self.entries)) {
            return Err(io::Error::other("The game file index is damaged."));
        }
        let path = resource("game.json");
        let entry = self
            .entries
            .iter()
            .find(|e| e.path == path && e.size <= 16 << 20)
            .ok_or_else(|| io::Error::other("Missing or oversized game manifest."))?;
        let mut bytes = Vec::new();
        decode(&mut self.file, entry, &mut bytes)?;
        serde_json::from_slice(&bytes).map_err(io::Error::other)
    }

    /// The export recorded the digest of each uncompressed file in its index.
    pub(crate) fn core_digest(&self) -> Result<[u8; 32], String> {
        let path = resource(core_file!(Windows));
        self.entries
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.whole)
            .ok_or_else(|| "The game has no embedded core.".into())
    }

    pub(crate) fn replace_core(
        mut self,
        core: &Path,
        expected: [u8; 32],
        licence_name: &str,
        licence: &Path,
        destination: &Path,
    ) -> Result<(), String> {
        let runtime = base_runtime(&self.runtime).map_err(|e| e.to_string())?;
        let core_path = resource(core_file!(Windows));
        let license_path = resource(&format!("Legal/Licenses/{licence_name}"));
        let cancelled = AtomicBool::new(false);
        let state = Encoding {
            cancelled: &cancelled,
            error: Default::default(),
            full: Default::default(),
        };
        let too_large = || "The updated game is too large for a Windows program.".to_string();
        let write_error = |e| failed(destination)(e).message;
        let mut output = Counting {
            inner: BufWriter::with_capacity(256 << 10, File::create(destination).map_err(write_error)?),
            written: 0,
            state: &state,
            limit: PROGRAM_LIMIT,
        };
        let mut buffer = vec![0; 256 << 10];
        self.file.rewind().map_err(write_error)?;
        if self.head_size > PROGRAM_LIMIT {
            return Err(too_large());
        }
        let mut launcher = Sha256::new();
        copy_bytes(
            &mut self.file,
            &mut output,
            &mut buffer,
            self.head_size,
            Some(&mut launcher),
        )
        .map_err(write_error)?;
        if <[u8; 32]>::from(launcher.finalize()) != self.head_hash {
            return Err("The game launcher is damaged.".into());
        }

        for entry in &mut self.entries {
            let replacement = if entry.path == core_path {
                Some(core)
            } else if entry.path == license_path && licence.is_file() {
                Some(licence)
            } else {
                None
            };
            if let Some(path) = replacement {
                *entry = encode(&mut output, entry.path.clone(), path)
                    .map_err(|e| e.message)?
                    .ok_or_else(too_large)?;
                if entry.path == core_path && entry.whole != expected {
                    return Err("The core changed during the update. Try again.".into());
                }
            } else {
                if entry.packed > PROGRAM_LIMIT - output.written {
                    return Err(too_large());
                }
                self.file.seek(SeekFrom::Start(entry.offset)).map_err(write_error)?;
                entry.offset = output.written;
                copy_bytes(&mut self.file, &mut output, &mut buffer, entry.packed, None).map_err(write_error)?;
            }
        }
        let [logo, font] = &self.artwork;
        if !finish_pack(
            &mut output,
            destination,
            runtime,
            &self.program_name,
            self.head_hash,
            [logo, font],
            &self.entries,
        )
        .map_err(|e| e.message)?
        {
            return Err(too_large());
        }
        Ok(())
    }
}

fn copy_bytes(
    file: &mut File,
    output: &mut Output<'_>,
    buffer: &mut [u8],
    mut left: u64,
    mut digest: Option<&mut Sha256>,
) -> io::Result<()> {
    while left > 0 {
        let size = left.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..size])?;
        if let Some(hash) = &mut digest {
            hash.update(&buffer[..size]);
        }
        output.write_all(&buffer[..size])?;
        if let Some(error) = output.state.error.take() {
            return Err(error);
        }
        left -= size as u64;
    }
    Ok(())
}
