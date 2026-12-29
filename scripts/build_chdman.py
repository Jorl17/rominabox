"""Build the authoring copy of chdman from the pinned MAME sources.

    uv run python scripts/build_chdman.py [DESTINATION] [--target TARGET]

See docs/build-chdman.md for tests and the matching source archive.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import file_lock  # noqa: E402
import native_build as nb  # noqa: E402
from core_source import host_target  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "work/build-chdman"
RECIPE = ROOT / "scripts/chdman"
VERSION = "0.289"
TAG = "mame" + VERSION.replace(".", "")
URL = f"https://github.com/mamedev/mame/archive/refs/tags/{TAG}.tar.gz"
SHA256 = "0929cc749afabcef892900e10dd90bd8b05f94a7dde8f367ac6a5d2082589f84"
SOURCE = BUILD / f"mame-{TAG}"
NOTICE = "chdman-LICENSE.txt"
PROVENANCE = f"chdman {VERSION}\n{URL}\nSHA-256 {SHA256}"
LEGAL = (
    "COPYING", "docs/legal/GPL-2.0", "docs/legal/BSD-3-Clause",
    "3rdparty/flac/COPYING.Xiph", "3rdparty/utf8proc/LICENSE.md",
    "3rdparty/zlib/LICENSE", "3rdparty/zstd/LICENSE", "3rdparty/lzma/DOC/lzma-sdk.txt",
)
PARTS = (
    "src/lib/util/", "src/osd/", "3rdparty/flac/include/", "3rdparty/flac/src/libFLAC/",
    "3rdparty/flac/src/share/win_utf8_io/", "3rdparty/lzma/C/", "3rdparty/zstd/lib/",
    "3rdparty/utf8proc/", "3rdparty/zlib/",
)


def default_folder(target: str) -> Path:
    return ROOT / "work/authoring-tools" / target


def source_archive(target: str) -> Path:
    """Matching sources to distribute alongside a builder release."""
    return BUILD / f"chdman-{VERSION}-{target}-source.zip"


def extract() -> None:
    """Read only regular files in the utility and codec source directories."""
    stamp = SOURCE / ".archive"
    if stamp.is_file() and stamp.read_text() == SHA256:
        return
    archive = nb.download(URL, SHA256)
    print(f"Extracting the chdman sources from {archive.name}", flush=True)
    with tarfile.open(archive, "r|gz", stream=True) as tar:
        for member in tar:
            if not member.isfile() or not member.name.startswith(SOURCE.name + "/"):
                continue
            path = member.name[len(SOURCE.name) + 1:]
            if path in LEGAL or path == "src/tools/chdman.cpp" or path.startswith(PARTS):
                tar.extract(member, BUILD, filter="data")
    stamp.write_text(SHA256)


def program_name(target: str) -> str:
    """The executable to install for the platform of the builder."""
    return "chdman.exe" if nb.is_windows(target) else "chdman"


def bundled(resources: Path, target: str) -> Path:
    """Check the converter and its notices inside a builder or installer."""
    folder = resources / "authoring-tools"
    program = folder / program_name(target)
    notice = folder / NOTICE
    if not program.is_file() or not program.stat().st_size or (nb.is_macos(target) and not os.access(program, os.X_OK)):
        raise SystemExit(f"Missing or unusable disc converter in {folder}")
    if not notice.is_file() or not notice.read_text(encoding="utf-8").startswith(PROVENANCE + "\n\nsrc/"):
        raise SystemExit(f"Missing or outdated chdman credits in {folder}")
    if any((resources / "runtime").rglob("chdman*")):
        raise SystemExit("Remove the authoring tools from the game runtime kit.")
    return program


def build_slice(target: str, jobs: int) -> tuple[Path, set[Path]]:
    folder = BUILD / target
    env = nb.build_environment(target)
    nb.run(["cmake", "-S", str(RECIPE), "-B", str(folder), "-G", "Ninja",
            "-DCMAKE_BUILD_TYPE=MinSizeRel", f"-DMAME_SOURCE={SOURCE.as_posix()}",
            f"-DMAME_VERSION={VERSION}", *nb.cmake_flags(target)], BUILD, env)
    nb.run(["cmake", "--build", str(folder), "--parallel", str(jobs)], BUILD, env)
    # Include the headers and codec sources for the actual build, without
    # a second list of inputs to maintain alongside the CMake recipe.
    deps = subprocess.check_output(
        [nb.resolve("ninja", env), "-t", "deps"], cwd=folder, env=env, encoding="utf-8"
    )
    files = set()
    for line in deps.splitlines():
        if line.startswith("    "):
            path = Path(os.path.normpath(line.strip()))
            if path.is_relative_to(SOURCE):
                files.add(path.relative_to(SOURCE))
    if Path("src/tools/chdman.cpp") not in files:
        raise SystemExit("Cannot identify the chdman sources for this build.")
    program = folder / program_name(target)
    foreign = nb.foreign_imports(program, target, env)
    if foreign:
        raise SystemExit(f"Non-system dependency in chdman for {target}: {', '.join(foreign)}")
    return program, files


def notices(target: str, files: set[Path]) -> str:
    """Include the per-file credits of the MAME code compiled for this target."""
    rows = [PROVENANCE, ""]
    for path in sorted(files):
        if path.parts[0] != "src":
            continue
        with (SOURCE / path).open(encoding="utf-8-sig") as file:
            licence = file.readline().strip().removeprefix("// license:")
            holders = file.readline().strip().removeprefix("// copyright-holders:")
        if licence not in ("BSD-3-Clause", "Public Domain") or not holders:
            raise SystemExit(f"Review the licence and attribution of {path} before shipping chdman.")
        rows.append(f"{path.as_posix()} ({licence})  {holders}")
    for name in LEGAL:
        rows.extend(["", name, "", (SOURCE / name).read_text(encoding="utf-8")])
    if nb.is_windows(target):
        for runtime in ("mingw-w64-runtime", "winpthreads", "gcc-runtime"):
            rows.extend(["", (ROOT / f"licenses/native/{runtime}.txt").read_text(encoding="utf-8")])
    return "\n".join(rows)


def merge_notices(arm: str, intel: str) -> str:
    """Combine credits for processor-specific headers in a universal Mac build."""
    credits: set[str] = set()
    licence = ""
    for text in (arm, intel):
        source, _, rest = text.partition("\n\n")
        rows, _, terms = rest.partition("\n\n")
        if source != PROVENANCE or not rows or not terms or any(
            not line.startswith("src/") for line in rows.splitlines()
        ):
            raise SystemExit(f"Unexpected version or missing credits in {NOTICE}")
        if licence and terms != licence:
            raise SystemExit(f"Different licence terms in {NOTICE}")
        credits.update(rows.splitlines())
        licence = terms
    return "\n\n".join((PROVENANCE, "\n".join(sorted(credits)), licence))


def sources(target: str, files: set[Path], notice: str) -> None:
    """Keep the build recipe and corresponding source separate from the tools."""
    output = source_archive(target)
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(files.union(map(Path, LEGAL))):
            archive.write(SOURCE / path, path.as_posix())
        archive.write(RECIPE / "CMakeLists.txt", "CMakeLists.txt")
        archive.writestr(NOTICE, notice)
        archive.writestr("README.txt", (
            f"chdman {VERSION} for {target}\n{URL}\nSHA-256 {SHA256}\n\n"
            "Use CMake, Ninja and the native C and C++ compilers (MinGW-w64 on Windows).\n"
            "From the extracted directory run\n\n"
            f'cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=MinSizeRel '
            f'-DMAME_SOURCE:PATH=. -DMAME_VERSION={VERSION}\n'
            "cmake --build build --parallel 2\n"
        ))
    print(f"Corresponding source: {output}", flush=True)


def prepare(destination: Path, target: str | None = None, jobs: int = 2) -> Path:
    """Stage chdman and its notices for a builder. Return the executable path.

    Choose the target of the builder, independently of any game runtime kit.
    """
    target = target or host_target()
    slices = nb.slices(target)
    if not (nb.is_macos(target) or nb.is_windows(target)):
        raise SystemExit(f"No chdman build for {target}.")
    if jobs < 1:
        raise SystemExit("Choose at least one compile job.")
    if nb.is_macos(target) and sys.platform != "darwin":
        raise SystemExit("Build the macOS disc converter on macOS.")
    BUILD.mkdir(parents=True, exist_ok=True)
    with (BUILD / "build.lock").open("a+b") as lock:
        file_lock.hold_exclusively(lock)
        extract()
        programs, files = zip(*(build_slice(part, jobs) for part in slices))
        inputs = set().union(*files)
        notice = notices(target, inputs)
        sources(target, inputs, notice)
        destination = destination.resolve()
        destination.mkdir(parents=True, exist_ok=True)
        executable = destination / programs[0].name
        with tempfile.TemporaryDirectory(dir=destination) as staging:
            program = Path(staging) / executable.name
            if len(programs) == 1:
                shutil.copy2(programs[0], program)
            else:
                subprocess.run(["lipo", "-create", *programs, "-output", program], check=True)
            nb.write_if_changed(destination / NOTICE, notice.encode("utf-8"))
            os.replace(program, executable)
        return executable


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, nargs="?", help="default work/authoring-tools/TARGET")
    parser.add_argument("--target", default=host_target(),
                        choices=[*nb.recipe()["targets"], *nb.universal_targets()])
    parser.add_argument("--jobs", type=int, default=2, help="parallel compile jobs (default 2)")
    args = parser.parse_args()
    print(prepare(args.destination or default_folder(args.target), args.target, args.jobs))


if __name__ == "__main__":
    main()
