"""Build the x64 Windows runtime and builder on macOS.

    uv run --locked --group windows-cross python scripts/build_windows.py

The first builder build uses cargo-xwin to fetch Microsoft's SDK and CRT.
Read the licence linked in README.md before running it. --runtime-only
produces the kit without the Windows SDK or the installer.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

import build_builder
import build_kit
import build_player
import native_build
from folder_lock import Lock


ROOT = native_build.ROOT
TARGET = "windows-x86_64"
OUTPUT = ROOT / "work/windows-cross"
PLAYER = OUTPUT / "player"


def builder_environment() -> dict[str, str]:
    """Keep clang-cl, the resource compiler and lld local to the Tauri build."""
    brew = shutil.which("brew")
    if not brew:
        raise SystemExit("Install Homebrew and the Windows build tools listed in README.md.")
    prefix = Path(subprocess.check_output([brew, "--prefix"], text=True).strip())
    paths = [prefix / "opt" / package / "bin" for package in ("llvm@21", "lld@21")]
    # Cargo already sets +crt-static. Tauri's separate override excludes the
    # static UCRT that cargo-xwin selects, leaving neither runtime linkable.
    environment = dict(os.environ, ROMINABOX_PYTHON=sys.executable, STATIC_VCRUNTIME="false",
                       XWIN_VERSION="17", XWIN_SDK_VERSION="10.0.26100", XWIN_CRT_VERSION="14.44.17.14")
    environment["PATH"] = os.pathsep.join([*map(str, paths), environment["PATH"]])
    for program in ("clang-cl", "llvm-rc", "lld-link", "cargo-xwin", "makensis", "npm", "rustup"):
        if not shutil.which(program, path=environment["PATH"]):
            raise SystemExit(f"Missing {program}. See the Windows cross-build setup in README.md.")
    installed = subprocess.check_output(["rustup", "target", "list", "--installed"], text=True)
    if build_builder.WINDOWS_TRIPLE not in installed.splitlines():
        raise SystemExit(f"Run rustup target add {build_builder.WINDOWS_TRIPLE} first.")
    if not (ROOT / "desktop/node_modules/@tauri-apps/cli").is_dir():
        raise SystemExit("Run npm --prefix desktop ci first.")
    return environment


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--runtime-only", action="store_true", help="stop after staging the Windows runtime kit")
    args = parser.parse_args()
    if not native_build.cross_windows(TARGET):
        raise SystemExit("This command cross-compiles on macOS. On Windows follow the native build in README.md.")
    for program in native_build.MINGW_TOOLS.values():
        if not shutil.which(f"{native_build.MINGW}-{program}"):
            raise SystemExit(f"Missing {native_build.MINGW}-{program}. Install mingw-w64 with Homebrew.")
    environment = None if args.runtime_only else builder_environment()
    with Lock(OUTPUT / ".building", wait=0):
        build_player.build(PLAYER, TARGET)
        kit = build_kit.stage(PLAYER)
        if environment:
            installer = build_builder.cross_builder(kit.parent, environment)
            print(f"Built {installer}")
        print(f"Windows runtime kit: {kit}")


if __name__ == "__main__":
    main()
