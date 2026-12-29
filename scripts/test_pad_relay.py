"""Test the controller relay of a sandboxed Windows game with DirectInput.

    uv run python scripts/test_pad_relay.py

We compile the launcher side (`desktop/src-tauri/launcher/windows/pad_relay.c`)
and the DirectInput stand-in of the player
(`vendor/retroarch/input/drivers/rominabox_dinput.c`) with
`scripts/pad_relay_test.c` and run it. The game must list the controllers
that DirectInput lists outside and every other device as DirectInput lists
it. We set up a controller, read it within the range that the game set,
send it rumble through the launcher, and stop answering in the launcher,
after which the game must lose its controllers. We also send presses and
axis changes through an SDL virtual DualSense and check both rumble motors
through the relay, even without physical hardware. We link the launcher with the
recipe's SDL2, built in the launcher build folder of this checkout as for the
launcher. The relay is only for Windows, and elsewhere we only check that
both sides build for it with zig, against SDL's own headers.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import core_source  # noqa: E402
import native_build  # noqa: E402
import toolchain  # noqa: E402

PLAYER = ROOT / "vendor/retroarch"
LAUNCHER = ROOT / "desktop/src-tauri/launcher/windows"
OUTPUT = ROOT / "work/test-output"
RELAY = [LAUNCHER / "pad_relay.c", PLAYER / "input/drivers/rominabox_dinput.c"]
# In the launcher we answer the game's requests about its data on the relay's
# thread, with the zips of a game's data on the launcher's file layer.
GAME_DATA = [LAUNCHER / "game_data_requests.c", native_build.GAMEDATA / "game_data.c",
             native_build.LAUNCHER / "portable_fs.c", LAUNCHER / "portable_fs.c"]
# In the stand-in we read the relay's name as we read the environment in the
# player, through libretro's UTF-8 conversion.
SOURCES = [ROOT / "scripts/pad_relay_test.c", *RELAY, *GAME_DATA, PLAYER / "libretro-common/encodings/encoding_utf.c",
           PLAYER / "libretro-common/compat/compat_strl.c"]
INCLUDES = native_build.launcher_includes("windows")
WARNINGS = ["-Wall", "-Wextra", "-Werror"]
WINDOWS = "windows-x86_64"


def main() -> int:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    if core_source.host_target().startswith("windows-"):
        toolchain.activate()
        binary = toolchain.executable(OUTPUT / "pad-relay-test")
        cc = toolchain.describe()["cc"]
        # The libraries of the game data, which we compile without our warnings.
        libraries = [OUTPUT / f"pad-relay-{library.stem}.o" for library in native_build.LIBRARIES]
        for library, compiled in zip(native_build.LIBRARIES, libraries):
            subprocess.run([cc, "-std=gnu99", "-w", *INCLUDES, "-c", str(library), "-o", str(compiled)], check=True)
        with native_build.tree_build(native_build.kit_target(WINDOWS)) as folder:
            native_build.build_sdl2(folder, WINDOWS, os.cpu_count() or 1)
            subprocess.run(
                [cc, "-std=gnu99", "-O1", "-g", *WARNINGS, *INCLUDES,
                 native_build.sdl2_include(folder), *map(str, SOURCES), *map(str, libraries), "-o", str(binary),
                 "-lSDL2", *native_build.sdl2_libraries(folder), "-ldinput8", "-ldxguid", "-lole32", "-luser32",
                 "-lcomdlg32"],
                check=True,
            )
        with tempfile.TemporaryDirectory(prefix="rominabox-pad-relay-") as data_dir:
            subprocess.run([str(binary), data_dir], check=True)
        return 0
    zig = shutil.which("zig")
    if not zig:
        print("pad relay: Windows's own; not built, zig is not installed")
        return 0
    with native_build.tree_build(native_build.kit_target(WINDOWS)) as folder:
        headers = native_build.sdl2_source(folder) / "include"
        for source in RELAY:
            subprocess.run(
                [zig, "cc", "-target", "x86_64-windows-gnu", "-std=gnu99", *WARNINGS, *INCLUDES,
                 f"-I{headers}", "-c", str(source), "-o", str(OUTPUT / f"{source.stem}-windows.o")],
                check=True,
            )
    print("pad relay: builds for Windows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
