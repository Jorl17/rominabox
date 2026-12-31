"""Check actual Windows artifacts on a Mac without launching Windows code.

Run scripts/build_windows.py first. The export uses the cached Nestopia
core and a generated test cartridge. Installer inspection needs 7zz.
"""

from __future__ import annotations

import json
import os
import struct
import sys
import tempfile
from pathlib import Path

import build_builder
import build_kit
import build_windows
import core_source
import hands_on_game
import native_build
import picture_edges
import test_windows_installer
import windows_pack


def check_x64(path: Path) -> None:
    """Read the PE signature and COFF machine field, including for a packed game."""
    with path.open("rb") as program:
        program.seek(0x3c)
        program.seek(struct.unpack("<I", program.read(4))[0])
        if program.read(6) != b"PE\0\0\x64\x86":
            raise SystemExit(f"{path} is not a Windows x64 executable")


def check_export(kit: Path, folder: Path) -> None:
    cache = core_source.seeded_cache(build_windows.TARGET)
    core = cache / "cores/nestopia_libretro.dll"
    if not core.exists():
        print("Skipping NES export. Seed the windows-x86_64 core cache first.")
        return
    rom = folder / "Edges.nes"
    rom.write_bytes(picture_edges.edge_rom())
    os.environ["ROMINABOX_OFFLINE"] = "1"
    for menu in (True, False):
        check_cartridge(kit, folder, cache, rom, core, menu)


def check_cartridge(kit: Path, folder: Path, cache: Path, rom: Path, core: Path, menu: bool) -> None:
    result = hands_on_game.export({
        "target": "windows", "title": "Edges", "system": "nes", "rom": str(rom),
        "runtimeKit": str(kit), "coreCache": str(cache), "outputDir": str(folder / ("menu" if menu else "bare")),
        "online": False, "showMenu": menu,
    })
    program = Path(result["appPath"])
    check_x64(program)
    pack = windows_pack.packed(program)
    if not pack:
        raise SystemExit(f"{program} has no game")
    files = dict(pack.files)
    binaries = {name for name in files if name.lower().endswith((".exe", ".dll", ".so", ".dylib"))}
    expected = {"Runtime/retroarch.exe", "Resources/game-core.dll"}
    if menu:
        expected.add("Runtime/editor-install.exe")
        if files.get("Runtime/editor-install.exe") != (kit / "editor/editor-install.exe").stat().st_size:
            raise SystemExit("The export did not include the expected settings installer")
    if binaries != expected:
        raise SystemExit(f"Unexpected game binaries: {sorted(binaries)}")
    for name, source in (("Resources/content/Edges.nes", rom), ("Resources/game-core.dll", core)):
        if files.get(name) != source.stat().st_size:
            raise SystemExit(f"The export did not include the expected {name}")
    print(f"Windows NES export: {program.stat().st_size} bytes, {len(files)} packed files")


def check_installer(resources: Path, folder: Path) -> None:
    target = build_builder.cargo_output() / build_builder.WINDOWS_TRIPLE
    release = target / "release"
    if not (release / "bundle/nsis").is_dir():
        print("Skipping installer inspection. Only the runtime is present.")
        return
    installer = build_builder.windows_finish(target)
    test_windows_installer.extract_and_check(installer, folder)
    expected = {p.relative_to(resources).as_posix(): p for p in resources.rglob("*") if p.is_file()}
    # Each generated folder should contain only the target's own files.
    actual = {p.relative_to(folder).as_posix() for name in ("runtime", "preview", "menu-previews", "bin", "authoring-tools")
              for p in (folder / name).rglob("*") if p.is_file()}
    if extra := actual - expected.keys():
        raise SystemExit(f"Unexpected installer resources: {sorted(extra)}")
    for name, source in expected.items():
        installed = folder / name
        if not installed.is_file() or installed.read_bytes() != source.read_bytes():
            raise SystemExit(f"{installer.name} has a missing or different {name}")
    check_x64(folder / "authoring-tools/chdman.exe")
    for name in (f"{build_builder.PROGRAM}.exe", "rominabox-cli.exe"):
        check_x64(folder / name)
    print(f"{installer.name} contains the two Windows programs and {len(expected)} matching resources")


def main() -> None:
    target = build_windows.TARGET
    resources = build_kit.resources_for(build_windows.PLAYER, target)
    kit = resources / "runtime"
    if sys.platform != "darwin" or not (kit / "manifest.json").is_file():
        print("Skipping Windows cross-build checks. Build the Windows kit on a Mac first.")
        return
    manifest = json.loads((kit / "manifest.json").read_text(encoding="utf-8"))
    if (manifest["platform"], manifest["architecture"]) != ("windows", "x86_64"):
        raise SystemExit("The cross-build staged a kit for another platform")
    for entry in native_build.recipe()["kit"][target]["files"].values():
        check_x64(kit / entry["at"])
    check_x64(kit / "editor/editor-install.exe")
    check_x64(native_build.preview_resource(target, resources))
    designs = json.loads((build_windows.ROOT / "desktop/designs.json").read_text(encoding="utf-8"))
    count = len(designs["designs"]) * len(designs["palettes"])
    if len(list((resources / "menu-previews").glob("*.png"))) != count:
        raise SystemExit("Missing menu pictures in the Windows resources")
    with tempfile.TemporaryDirectory() as scratch:
        check_export(kit, Path(scratch))
        check_installer(resources, Path(scratch) / "setup")


if __name__ == "__main__":
    main()
