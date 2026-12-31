"""Index the names of the selectable groups in PCEE2's built-in patches.

    uv run python scripts/pcee2/patch_groups.py work/pcee2/source/3rdparty/pcsx2_patches/patches
"""

from __future__ import annotations

import argparse
import io
import json
import zipfile
from pathlib import Path
import re

INDEX = Path(__file__).resolve().parents[2] / "integrations/consoles/ps2/patch-groups.json"


def groups(text: str) -> set[str]:
    result = set()
    name = ""
    for line in text.splitlines():
        line = line.partition("//")[0].strip()
        if line.startswith("[") and line.endswith("]"):
            name = line[1:-1]
        elif name and re.match(r"(?:patch|dpatch)\s*=", line, re.I):
            if name != name.strip() or not name.isprintable():
                raise ValueError(f"Unusable patch group {name!r}")
            result.add(name)
    return result


def index(folder: Path) -> str:
    """Group editions with the same choices. The patch code stays in the core."""
    return render({path.stem: path.read_bytes() for path in folder.glob("*.pnach")})


def embedded(binary: bytes) -> str:
    """Read the ZIP inside a compiled core without executing it."""
    end = 0
    while (offset := binary.find(b"PK\x05\x06", end)) != -1:
        end = offset + 22
        try:
            with zipfile.ZipFile(io.BytesIO(binary[:end])) as archive:
                files = {Path(n).stem: archive.read(n) for n in archive.namelist() if n.endswith(".pnach")}
        except zipfile.BadZipFile:
            continue
        if files:
            return render(files)
    raise ValueError("No embedded patch archive in PCEE2")


def render(files: dict[str, bytes]) -> str:
    editions: dict[tuple[str, ...], list[str]] = {}
    for key, data in sorted(files.items()):
        names = groups(data.decode("utf-8-sig", errors="replace"))
        editions.setdefault(tuple(sorted(names)), []).append(key)
    if not editions:
        raise ValueError("No game patches found")
    lines = []
    for names, games in sorted(editions.items()):
        for start in range(0, len(games), 24):
            lines.append(json.dumps([names, games[start:start + 24]], ensure_ascii=False))
    return "[\n  " + ",\n  ".join(lines) + "\n]\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    INDEX.write_text(index(parser.parse_args().folder), encoding="utf-8")
