"""Check both core toolchains and cache installation without starting an emulator.

    uv run python scripts/test_pcee2_build.py
    uv run python scripts/test_pcee2_build.py --source work/pcee2/source --libraries work/pcee2/libraries

With --source we also reconstruct the pinned tree offline, including PCSX2
game patches. With --libraries we check every pinned dependency and notice.
"""

from __future__ import annotations

import argparse
import io
import zipfile
import os
import subprocess
from pathlib import Path

import build_pcee2 as recipe
import scratch
from pcee2 import patch_groups

# We link a small stand-in for the external core. No game code runs.
PROJECT = """cmake_minimum_required(VERSION 3.16)
project(sample C)
add_library(pcee2_libretro SHARED sample.c)
set_target_properties(pcee2_libretro PROPERTIES PREFIX "")
if(WIN32)
    target_link_libraries(pcee2_libretro PRIVATE avrt powrprof winhttp)
elseif(APPLE)
    target_link_options(pcee2_libretro PRIVATE "LINKER:-sectcreate,__DATA,__pcsx2_mtllib,${CMAKE_CURRENT_SOURCE_DIR}/sample.metallib")
endif()
"""
SAMPLE = """
#ifdef _WIN32
#include <windows.h>
#include <avrt.h>
#include <powrprof.h>
#include <winhttp.h>
#define API __declspec(dllexport)
FARPROC imports[] = {
    (FARPROC)AvRevertMmThreadCharacteristics,
    (FARPROC)PowerGetActiveScheme,
    (FARPROC)WinHttpCloseHandle
};
#else
#define API
#endif
API void retro_init(void) {}
API void retro_load_game(void) {}
API void retro_run(void) {}
API void retro_serialize(void) {}
API void retro_unserialize(void) {}
"""


def sample_core(folder: Path, target: str) -> Path:
    source = folder / "test project"
    source.mkdir(exist_ok=True)
    (source / "CMakeLists.txt").write_text(PROJECT)
    (source / "sample.c").write_text(SAMPLE)
    binary = folder / target
    env, flags, core = recipe.build_settings(target, binary / "deps")
    if target == "macos-arm64":
        shader = source / "sample.metal"
        shader.write_text("kernel void sample_kernel() {}\n")
        recipe.run("xcrun", "metal", "-std=macos-metal2.3", "-target", "air64-apple-macos11.0",
                   "-c", shader, "-o", source / "sample.air")
        recipe.run("xcrun", "metallib", "-o", source / "sample.metallib", source / "sample.air")
    recipe.run("cmake", "-S", source, "-B", binary, "--no-warn-unused-cli", *flags, *core, env=env)
    recipe.run("cmake", "--build", binary, "--parallel", "2", env=env)
    return binary / recipe.CORES[target]


def check_install(program: Path, target: str, cache: Path, text: str) -> None:
    recipe.install(program, target, cache, text)
    core = cache / "cores" / recipe.CORES[target]
    notice = cache / "licenses/pcee2.txt"
    assert core.read_bytes() == program.read_bytes()
    assert notice.read_text(encoding="utf-8") == text
    assert {p for p in cache.rglob("*") if p.is_file()} == {core, notice}
    try:
        recipe.install(notice, target, cache, "do not replace")
    except (ValueError, subprocess.CalledProcessError):
        pass
    else:
        raise AssertionError("A plain text file replaced a working library")
    assert core.read_bytes() == program.read_bytes()
    assert notice.read_text(encoding="utf-8") == text


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, help="local PCEE2 checkout with game patches")
    parser.add_argument("--libraries", type=Path, help="source directory for dependencies")
    parser.add_argument("--target", choices=recipe.CORES, action="append", help="limit checks to one target")
    parser.add_argument("--cache", type=Path, help="also check a built core in this target cache")
    args = parser.parse_args()
    if args.libraries and not args.source:
        parser.error("--libraries needs --source")
    if args.cache and len(args.target or []) != 1:
        parser.error("--cache needs exactly one --target")
    # The patch ZIP is embedded among unrelated data in the compiled core.
    data = {"TEST-12345_11223344": b"[Example]\npatch=1,EE,00000000,word,00000000"}
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w") as archive:
        for stem, contents in data.items():
            archive.writestr(stem + ".pnach", contents)
    assert patch_groups.embedded(b"corePK\x05\x06" + bytes(32) + stream.getvalue() + b"tail") == patch_groups.render(data)
    os.environ["GIT_ALLOW_PROTOCOL"] = "file"
    with scratch.scratch("rominabox-pcee2-") as directory:
        folder = Path(directory)
        source = folder / "PCEE2"
        if args.source:
            recipe.prepare_source(source, args.source.resolve())
            recipe.prepare_source(source, args.source.resolve())
            assert patch_groups.index(source / recipe.GAME_PATCHES / "patches") == patch_groups.INDEX.read_text(encoding="utf-8")
            print(f"Verified the PCEE2 source tree {recipe.TREE} and its game patches.")
        for target in args.target or recipe.CORES:
            text = "sample licence\n"
            if args.libraries:
                for dep, path in recipe.library_sources(target, args.libraries):
                    assert recipe.output("git", "-C", path, "rev-parse", "HEAD") == dep.revision, path
                text = recipe.notices(source, args.libraries, target)
                assert recipe.INTEGRATION in text and "GNU GENERAL PUBLIC LICENSE" in text
            check_install(sample_core(folder, target), target, folder / "cache" / target, text)
            if args.cache:
                core = args.cache / "cores" / recipe.CORES[target]
                check_install(core, target, folder / "staging" / target, text)
            print(f"Verified {target} imports, exports and installation.")


if __name__ == "__main__":
    main()
