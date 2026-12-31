"""Check controller bindings in the menu and after returning to the game.

The harness polls the fork's menu input and reads the controller through
the core callback, without starting RetroArch or opening a window.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import retroarch_probe  # noqa: E402
from test_menu_typing import DEFINES, FORK  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "work/test-output/menu-pad"


def main() -> int:
    binary = retroarch_probe.build([ROOT / "scripts/native_runtime/test_menu_pad.c"], FORK, OUTPUT, DEFINES)
    return subprocess.run([str(binary)]).returncode


if __name__ == "__main__":
    sys.exit(main())
