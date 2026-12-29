"""Check the staged chdman, its corresponding sources and conversion output.

    uv run python scripts/test_chdman.py [--target TARGET] [DESTINATION]

For a different host, inspect the files but never run the binary.
"""

from __future__ import annotations

import argparse
import os
import struct
import subprocess
import tempfile
import zipfile
from pathlib import Path

import build_chdman as build
import native_build as nb
from core_source import host_target


def check_package(folder: Path, target: str) -> Path:
    slices = nb.slices(target)
    program = folder / ("chdman.exe" if nb.is_windows(target) else "chdman")
    if nb.is_macos(target):
        assert nb.architectures_in(program) == {nb.architecture_of(part) for part in slices}
    elif nb.is_windows(target):
        with program.open("rb") as binary:
            binary.seek(0x3C)
            binary.seek(struct.unpack("<I", binary.read(4))[0])
            assert binary.read(6) == b"PE\0\0\x64\x86", "expected a Windows x64 program"
    else:
        raise SystemExit(f"No chdman checks for {target}.")
    for part in slices:
        foreign = nb.foreign_imports(program, part, nb.build_environment(part))
        assert not foreign, f"Unexpected linked libraries: {foreign}"
    with zipfile.ZipFile(build.source_archive(target)) as archive:
        assert archive.testzip() is None
        assert archive.read(build.NOTICE) == (folder / build.NOTICE).read_bytes()
        assert archive.read("CMakeLists.txt") == (build.RECIPE / "CMakeLists.txt").read_bytes()
        assert set(build.LEGAL) <= set(archive.namelist())
        assert "src/tools/chdman.cpp" in archive.namelist()
    print(f"{target}: binary, dependencies, licence and source archive checked")
    return program


def check_disc(program: Path, folder: Path) -> None:
    def run(*args: str) -> None:
        result = subprocess.run(
            [program, *args], cwd=folder, capture_output=True, timeout=60,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        if result.returncode:
            raise SystemExit(result.stderr.decode(errors="replace"))

    for kind, size, codec in (("dvd", 2048, "zlib"), ("cd", 2352, "cdzl")):
        data = bytes(((n // 17) ^ (n % 251)) & 255 for n in range(size * 257))
        image = f"sample-{kind}.chd"
        source = "input.iso" if kind == "dvd" else "input.bin"
        (folder / source).write_bytes(data)
        if kind == "dvd":
            run("createdvd", "-i", source, "-o", image, "-c", codec, "-hs", "32768", "-np", "1")
            run("extractdvd", "-i", image, "-o", "recovered.iso")
            result = folder / "recovered.iso"
        else:
            (folder / "input.cue").write_text(
                'FILE "input.bin" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n', encoding="ascii"
            )
            run("createcd", "-i", "input.cue", "-o", image, "-c", codec, "-np", "1")
            run("extractcd", "-i", image, "-o", "recovered.cue", "-ob", "recovered.bin")
            result = folder / "recovered.bin"
        run("verify", "-i", image)
        assert result.read_bytes() == data
        assert (folder / source).read_bytes() == data
        print(f"{kind.upper()}: verified all {len(data)} bytes")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, nargs="?")
    parser.add_argument("--target", default=host_target(), choices=[*nb.recipe()["targets"], *nb.universal_targets()])
    args = parser.parse_args()
    folder = args.destination or build.default_folder(args.target)
    program = check_package(folder.resolve(), args.target)
    if host_target() in nb.slices(args.target):
        with tempfile.TemporaryDirectory(dir=build.BUILD) as scratch:
            check_disc(program, Path(scratch))
    else:
        print(f"Skipped execution of {args.target} on {host_target()}")


if __name__ == "__main__":
    main()
