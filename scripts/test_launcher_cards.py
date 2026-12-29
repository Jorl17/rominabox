"""Build the windowless launcher card renderer for the supporting-folder tests."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys

import native_build as nb

NAMES = ("question", "hover", "press", "focus", "move", "unpack")
TARGET = "windows-x86_64"


def build(folder: Path) -> Path:
    """Use the same logo, font, palette and rendering code as the launcher."""
    env = nb.build_environment(TARGET)
    rc = folder / "artwork.rc"
    logo = nb.ROOT / "desktop/src-tauri/icons/icon-large.png"
    font = nb.ROOT / "integrations/designs/native/ScienceGothic-Bold.ttf"
    rc.write_text(f'101 RCDATA "{logo.as_posix()}"\n102 RCDATA "{font.as_posix()}"\n', encoding="utf-8")
    resources = folder / "artwork.o"
    prefix = "x86_64-w64-mingw32-" if sys.platform == "darwin" else ""
    subprocess.run([prefix + "windres", "-i", rc, "-O", "coff", "-o", resources], check=True, env=env)
    w = nb.LAUNCHER / "windows"
    binary = folder / "test-launcher-cards.exe"
    launcher = nb.recipe()["launcher"][TARGET]
    subprocess.run([prefix + "gcc", *launcher["flags"], *nb.launcher_theme(), *nb.launcher_includes("windows"),
                    nb.ROOT / "scripts/native_runtime/test_launcher_cards.c", w / "unpack_dialog.c",
                    w / "content_dialog.c", resources, "-o", binary, *launcher["libraries"]], check=True, env=env)
    return binary


def verify(folder: Path) -> None:
    """Examine actual Windows pixels at 100%, 125% and 150% scaling."""
    from PIL import Image, ImageChops

    palettes = json.loads((nb.ROOT / "desktop/designs.json").read_text(encoding="utf-8"))["palettes"]
    default = json.loads((nb.ROOT / "desktop/defaults.json").read_text(encoding="utf-8"))["palette"]
    brand = next(p for p in palettes if p["id"] == default)
    ink = tuple(bytes.fromhex(brand["background"][1:]))
    pictures = [Image.open(folder / f"{name}.png").convert("RGB") for name in NAMES]
    for image in pictures:
        if image.getpixel((1, 1)) != ink or image.getpixel((image.width-2, image.height-2)) != ink:
            raise AssertionError("Missing card border or shadow")
    question, hover, press, focus, move, unpack = pictures
    for before, after in ((question, hover), (hover, press)):
        bounds = ImageChops.difference(before, after).getbbox()
        if not bounds or bounds[1] < question.height // 2:
            raise AssertionError("Expected a visible change confined to the button row")
    if focus.width <= question.width or move.width <= unpack.width:
        raise AssertionError("Check the DPI and the room for the Cancel button")

