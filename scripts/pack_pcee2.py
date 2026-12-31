"""Pack both verified PCEE2 builds and their notices for a core release.

    uv run python scripts/pack_pcee2.py --pin
    uv run python scripts/pack_pcee2.py --check

Only --pin changes the download list. Neither command publishes files.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import zipfile

import build_pcee2 as recipe
from pcee2 import patch_groups

PINS = recipe.ROOT / "desktop/patched-cores.json"
OUTPUT = recipe.ROOT / "work/core-releases"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def pack(output: Path, cache: Path, work: Path) -> dict:
    """Check the provenance and exact notices before pairing the files."""
    if recipe.output("git", "-C", work / "source", "write-tree") != recipe.TREE:
        raise ValueError("Unexpected PCEE2 source tree")
    targets = {}
    output.mkdir(parents=True, exist_ok=True)
    for target, filename in recipe.CORES.items():
        for dependency, path in recipe.library_sources(target, work / "libraries"):
            if recipe.output("git", "-C", path, "rev-parse", "HEAD") != dependency.revision:
                raise ValueError(f"Unexpected revision of {dependency.name}")
        binary = cache / target / "cores" / filename
        recipe.verify_core(binary, target)
        core = binary.read_bytes()
        notice = (cache / target / "licenses/pcee2.txt").read_bytes()
        if notice != recipe.notices(work / "source", work / "libraries", target).encode():
            raise ValueError(f"{target} notices differ from the build recipe")
        targets[target] = {"binary": digest(core), "notice": digest(notice)}
        with zipfile.ZipFile(output / f"pcee2-{target}.zip", "w") as archive:
            for name, data in [(filename, core), ("pcee2.txt", notice)]:
                archive.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED)
    key = digest(json.dumps(targets, sort_keys=True).encode())[:16]
    return {"tag": f"pcee2-{key}", "targets": targets}


def check(output: Path, pin: dict) -> str:
    indexes = set()
    for target, filename in recipe.CORES.items():
        expected = pin["targets"][target]
        with zipfile.ZipFile(output / f"pcee2-{target}.zip") as archive:
            if len(archive.infolist()) != 2 or any(
                digest(archive.read(name)) != expected[field]
                for name, field in [(filename, "binary"), ("pcee2.txt", "notice")]
            ):
                raise ValueError(f"Unexpected files or digests for {target}")
            indexes.add(patch_groups.embedded(archive.read(filename)))
    if len(indexes) != 1:
        raise ValueError("PCEE2 builds disagree on the available patches")
    return indexes.pop()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--pin", action="store_true", help="pack the cached builds and update the release pin")
    action.add_argument("--check", action="store_true", help="verify the archives against the committed pin")
    action.add_argument("--refresh-index", action="store_true", help="regenerate the patch index from both pinned archives")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--work", type=Path, default=recipe.ROOT / "work/pcee2")
    parser.add_argument("--cache", type=Path, default=recipe.ROOT / "work/core-cache")
    args = parser.parse_args()
    pins = json.loads(PINS.read_text(encoding="utf-8")) if PINS.exists() else {}
    if args.pin:
        pins["pcee2"].update(pack(args.output, args.cache, args.work))
    index = check(args.output, pins["pcee2"])
    if args.check and index != patch_groups.INDEX.read_text(encoding="utf-8"):
        parser.error("The patch index differs from the pinned cores. Run --refresh-index with both pinned archives.")
    if args.pin or args.refresh_index:
        patch_groups.INDEX.write_text(index, encoding="utf-8")
    if args.pin:
        PINS.write_text(json.dumps(pins, indent=2) + "\n", encoding="utf-8")
    print(pins["pcee2"]["tag"])


if __name__ == "__main__":
    main()
