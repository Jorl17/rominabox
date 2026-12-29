"""Verify an NSIS installer against the Cargo release directory that produced it.

    uv run python scripts/test_windows_installer.py PATH-TO-SETUP.EXE

The post-install hook moves the CLI from the install root to bin. Check the
input to that hook by extracting the actual installer, without running it.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import build_chdman
from build_builder import PROGRAM


def extract_and_check(installer: Path, folder: Path) -> None:
    """Extract the installer in a scratch directory and compare both programs."""
    if not shutil.which("7zz"):
        raise SystemExit("Install sevenzip with Homebrew to check the Windows installer.")
    subprocess.run(["7zz", "x", "-y", "-bso0", f"-o{folder}", str(installer)], check=True)
    build_chdman.bundled(folder, "windows-x86_64")
    release = installer.parents[2]
    for name in (f"{PROGRAM}.exe", "rominabox-cli.exe"):
        installed = folder / name
        if not installed.is_file():
            raise SystemExit(f"{installer.name} is missing {name}")
        expected = (release / name).read_bytes()
        if name == f"{PROGRAM}.exe":
            # Tauri marks the GUI's bundle type during packaging, then restores it.
            expected = expected.replace(b"__TAURI_BUNDLE_TYPE_VAR_UNK", b"__TAURI_BUNDLE_TYPE_VAR_NSS", 1)
        if installed.read_bytes() != expected:
            raise SystemExit(f"{installer.name} contains a different {name}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    with tempfile.TemporaryDirectory() as scratch:
        extract_and_check(Path(sys.argv[1]).resolve(), Path(scratch))
    print("Both Windows programs match the build.")
