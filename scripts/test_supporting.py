"""Exercise Windows supporting folders with synthetic exports and no GUI.

    uv run python scripts/test_supporting.py
    uv run python scripts/test_supporting.py --binary PATH/TO/test-supporting.exe

For a cross-build, copy the test program, this script, scratch.py and
directory_links.py to one directory on Windows. The second command runs
the same tests without installing a compiler or launching the player.

On macOS with MinGW-w64 we only compile and link the Windows test program.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

from directory_links import link_directory
from scratch import scratch

TARGET = "windows-x86_64"
HARNESS = Path(__file__).resolve().parent / "native_runtime/test_supporting.c"


def build(folder: Path) -> Path:
    """Compile the launch and verification code with a console entry and no UI."""
    import native_build as nb

    recipe = nb.recipe()
    launcher = recipe["launcher"][TARGET]
    windows = nb.LAUNCHER / "windows"
    zstd = recipe["zstd"]
    source = nb.release_source(folder, "zstd")
    includes = [*nb.launcher_includes("windows"), *(f"-I{source / name}" for name in zstd["includes"])]
    flags = [flag for flag in launcher["flags"] if flag != "-mwindows"]
    compiler = "cc" if sys.platform == "win32" else "x86_64-w64-mingw32-gcc"
    env = nb.build_environment(TARGET) if sys.platform == "win32" else dict(os.environ)
    ours = [HARNESS, windows / "supporting.c", windows / "unpack.c", *nb.launch_sources("windows")]
    libs = [*nb.LIBRARIES, *(source / name for name in zstd["sources"])]
    steps = []
    for path in [*ours, *libs]:
        options = flags if path in ours else ["-std=gnu99", "-O1", "-w", *zstd["flags"]]
        steps.append(nb.compile_step(folder / "objects", len(steps), path, [compiler, *options, *includes]))
    binary = folder / "test-supporting.exe"
    objects = [step.output for step in steps]
    steps.append(nb.Step(binary, objects, [
        compiler, *flags, "-o", str(binary), *map(str, objects), *launcher["libraries"],
        "-Wl,--wrap=__imp_MoveFileExW", "-Wl,--wrap=__imp_GetDiskFreeSpaceExW",
    ]))
    nb.ninja(folder, steps, env)
    return binary


GAME = "0123456789abcdef01234567"
NAME = "Café Data"
FILES = {"disc.iso": bytes(range(256)) * 1024, "textures/pack.zip": b"synthetic"}
SIZE = sum(map(len, FILES.values()))


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def inventory() -> bytes:
    lines = []
    end = 64 * 1024
    for name, data in sorted(FILES.items()):
        ends = digest(data[:end] + data[-end:])
        lines.append(f"{len(data)}\t{digest(data)}\t{ends}\t{name}\n")
    return "".join(lines).encode()


class SupportingFolders(unittest.TestCase):
    binary: Path

    def setUp(self) -> None:
        self.root = Path(self.enterContext(scratch("support-"))).resolve()
        self.program = self.root / "start" / "Café.exe"
        self.program.parent.mkdir()
        self.program.write_bytes(b"synthetic program")
        self.resources = self.root / "Resources"
        self.resources.mkdir()
        self.local = self.root / "local"
        self.local.mkdir()
        self.index = self.resources / "Content.index"
        self.revision = digest(inventory())
        self.marker = f"RIBCONTENT1\t{GAME}\t{self.revision}".encode()
        self.installed = self.local / "ROM-in-a-Box/Content" / GAME / self.revision
        self.partial = self.installed.with_suffix(".partial")
        (self.resources / "launch.plan").write_bytes((
            f"identity\t{GAME}\ncontent\tcontent/disc.iso\ntitle\tSample\n"
            f"data_dir\t$user_data/ROM-in-a-Box/Games/{GAME}\nmanaged\tlogs\n"
            "\n---config---\naudio_enable = \"false\"\n"
        ).encode())

    @property
    def beside(self) -> Path:
        return self.program.with_name(NAME)

    def export(self, policy: str = "prompt") -> None:
        self.index.write_bytes(self.marker + f"\t{SIZE}\t{policy}\t{NAME}\n".encode() + inventory())
        for name, data in FILES.items():
            path = self.beside / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        (self.beside / ".rominabox").write_bytes(self.marker)

    def intact(self, folder: Path) -> None:
        self.assertEqual((folder / ".rominabox").read_bytes(), self.marker)
        for name, data in FILES.items():
            self.assertEqual((folder / name).read_bytes(), data, name)

    def launch(self, selected: Path | None, *, answer="none", action="play", volume="same",
               grant=True, error="", warning="") -> None:
        # Keep the full launch plan and all writable paths in this fixture.
        env = {k: v for k, v in os.environ.items() if not k.startswith("ROMINABOX_")}
        result = subprocess.run(
            [self.binary, self.program, self.resources, self.local, answer, action, volume],
            cwd=self.root, env=env, encoding="utf-8", capture_output=True, timeout=30,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        lines = result.stdout.splitlines()
        details = f"{result.args}\n{result.stdout}\n{result.stderr}"
        self.assertEqual(result.returncode, 1 if error else 0, details)
        asked = [line for line in lines if line.startswith("asked=")]
        self.assertEqual(asked, [] if answer == "none" else [f"asked={SIZE}"], details)
        if error:
            self.assertIn(error, result.stderr, details)
            self.assertFalse(any(line.startswith("disc=") for line in lines), details)
            return
        if warning:
            self.assertIn(warning, result.stderr, details)
        self.assertIn(f"installed={int(selected == self.installed)}", lines, details)
        if selected is not None:
            self.assertIn(f"grant={int(grant)}", lines, details)
        expected = selected or self.resources / "content"
        self.assertIn(f"disc={expected / 'disc.iso'}", lines, details)
        transfers = [line for line in lines if line.startswith("copy=") or line == "end"]
        direction = "portable" if action == "portable" else "install"
        self.assertEqual(transfers, [] if volume == "same" else [f"copy={direction}", "end"], details)
        self.assertEqual("cancelled" in lines, volume == "cancel", details)

    def test_self_contained_never_installs(self) -> None:
        (self.resources / "content").mkdir()
        (self.resources / "content/disc.iso").write_bytes(FILES["disc.iso"])
        self.launch(None)
        self.assertFalse(self.installed.parent.exists())

    def test_decline_survives_moving_the_pair_and_replacing_the_exe(self) -> None:
        self.export()
        self.launch(self.beside, answer="close")
        self.launch(self.beside, answer="no")
        self.program.parent.rename(self.root / "moved")
        self.program = self.root / "moved" / "renamed.exe"
        self.program.write_bytes(b"updated program")
        self.launch(self.beside)
        self.intact(self.beside)
        self.assertFalse(self.installed.exists())

    def test_install_move_exe_and_make_portable(self) -> None:
        self.export()
        before = (self.beside / "disc.iso").stat().st_ino
        self.launch(self.installed, answer="yes")
        self.assertFalse(self.beside.exists())
        self.intact(self.installed)
        self.assertEqual((self.installed / "disc.iso").stat().st_ino, before)
        self.program = self.program.rename(self.root / "renamed.exe")
        self.launch(self.installed, action="portable")
        self.assertFalse(self.installed.exists())
        self.intact(self.beside)
        self.launch(self.beside)

    def test_off_and_missing_or_wrong_files(self) -> None:
        self.export("off")
        self.launch(self.beside)
        self.assertFalse(self.installed.parent.exists())
        (self.beside / "disc.iso").write_bytes(b"?" * len(FILES["disc.iso"]))
        self.launch(None, error=NAME)
        self.beside.rename(self.root / "other")
        self.launch(None, error=NAME)

    def test_cancel_low_space_then_continue_an_interrupted_copy(self) -> None:
        self.export("automatic")
        self.launch(self.beside, volume="full", warning="free space")
        self.intact(self.beside)
        self.assertFalse(self.installed.exists())
        self.launch(self.beside, volume="cancel")
        self.intact(self.beside)
        self.assertFalse(self.installed.exists())
        (self.partial / "disc.iso").write_bytes(FILES["disc.iso"][:19000])
        self.launch(self.installed, volume="other")
        self.intact(self.installed)
        self.assertFalse(self.partial.exists())
        self.assertFalse(self.beside.exists())
        self.launch(self.installed, action="portable", volume="other")
        self.intact(self.beside)
        self.assertFalse(self.installed.exists())
        self.launch(self.beside)
        self.intact(self.beside)

    def test_read_only_file_survives_copy_and_cleanup(self) -> None:
        self.export("automatic")
        (self.beside / "disc.iso").chmod(0o444)
        self.launch(self.installed, volume="other", warning="couldn't be removed")
        self.intact(self.installed)
        self.intact(self.beside)

    def test_unrelated_partial_copy_survives(self) -> None:
        self.export("automatic")
        self.partial.mkdir(parents=True)
        (self.partial / ".rominabox").write_bytes(self.marker)
        unexpected = self.partial / "disc.iso"
        unexpected.write_bytes(b"unrelated")
        self.launch(self.beside, volume="other", warning="couldn't be moved")
        self.assertEqual(unexpected.read_bytes(), b"unrelated")
        self.intact(self.beside)
        self.assertFalse(self.installed.exists())

    def test_unrelated_install_location_preserves_source(self) -> None:
        self.export("automatic")
        self.installed.mkdir(parents=True)
        other = self.installed / "other"
        other.write_bytes(b"unrelated")
        self.launch(self.beside, warning="couldn't be moved")
        self.intact(self.beside)
        self.assertEqual(other.read_bytes(), b"unrelated")

    def test_destination_collision_preserves_both(self) -> None:
        self.export("automatic")
        self.launch(self.installed)
        self.beside.mkdir()
        other = self.beside / "other"
        other.write_bytes(b"unrelated")
        self.launch(self.installed, action="portable", warning="couldn't make")
        self.intact(self.installed)
        self.assertEqual(other.read_bytes(), b"unrelated")
        self.assertFalse(self.installed.with_suffix(".choice").exists())

    def test_cancel_portable_keeps_the_prior_installation_choice(self) -> None:
        self.export("automatic")
        self.launch(self.installed)
        self.launch(self.installed, action="portable", volume="cancel", warning="couldn't make")
        self.assertFalse(self.installed.with_suffix(".choice").exists())
        self.intact(self.installed)
        self.assertFalse(self.beside.exists())
        self.launch(self.installed)

    def test_failed_portable_preserves_an_earlier_refusal(self) -> None:
        self.export()
        self.launch(self.beside, answer="no")
        self.export("automatic")
        self.launch(self.installed)
        self.beside.write_bytes(b"occupied")
        self.launch(self.installed, action="portable", warning="couldn't make")
        self.intact(self.installed)
        self.assertEqual(self.installed.with_suffix(".choice").read_bytes(), b"declined")

    def test_uninstall_preserves_portable_other_game_and_revision(self) -> None:
        self.export("automatic")
        self.launch(self.installed)
        self.export()
        other = self.installed.parent.parent / ("f" * 24) / self.revision
        previous = self.installed.with_name("e" * 64)
        for folder in (other, previous):
            folder.mkdir(parents=True)
            (folder / "other").write_bytes(b"unrelated")
        self.launch(self.beside, action="uninstall")
        self.assertFalse(self.installed.exists())
        self.intact(self.beside)
        for folder in (other, previous):
            self.assertEqual((folder / "other").read_bytes(), b"unrelated")

    def test_uninstall_verifies_the_middle_of_a_file(self) -> None:
        self.export("automatic")
        self.launch(self.installed)
        disc = self.installed / "disc.iso"
        with disc.open("r+b") as output:
            output.seek(128 * 1024)
            output.write(b"changed")
        self.launch(self.installed, action="uninstall", warning="left them in place")
        self.assertEqual(disc.read_bytes()[128 * 1024:][:7], b"changed")
        self.assertTrue((self.installed / "textures/pack.zip").is_file())

    def test_redirected_install_parent(self) -> None:
        self.export("automatic")
        outside = self.root / "elsewhere"
        outside.mkdir()
        self.installed.parent.parent.mkdir(parents=True)
        link_directory(self.installed.parent, outside)
        self.launch(self.beside, warning="couldn't be moved")
        self.assertEqual(list(outside.iterdir()), [])
        self.intact(self.beside)

    def test_junction_under_installed_folder(self) -> None:
        self.export("automatic")
        self.launch(self.installed)
        self.export("off")
        pack = self.installed / "textures"
        outside = pack.rename(self.root / "elsewhere")
        link_directory(pack, outside)
        self.launch(self.beside, action="uninstall", warning="left them in place")
        self.assertEqual((outside / "pack.zip").read_bytes(), FILES["textures/pack.zip"])
        self.assertTrue(pack.is_junction())
        self.intact(self.beside)

    def test_no_access_grant_through_a_hard_link(self) -> None:
        self.export("off")
        (self.root / "outside").hardlink_to(self.beside / "disc.iso")
        self.launch(self.beside, grant=False)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="run an existing console harness on Windows")
    args, remaining = parser.parse_known_args()
    if args.binary:
        if sys.platform != "win32" or not args.binary.is_file():
            parser.error("--binary needs the compiled test program on Windows")
        SupportingFolders.binary = args.binary.resolve()
        unittest.main(argv=[sys.argv[0], *remaining], verbosity=2)
        return
    import native_build as nb
    import test_launcher_cards as cards

    if sys.platform == "darwin" and not shutil.which("x86_64-w64-mingw32-gcc"):
        print("Skipped Windows lifecycle build because MinGW-w64 is unavailable.")
        return
    if sys.platform not in ("win32", "darwin"):
        print(f"Skipped Windows lifecycle build on {sys.platform}.")
        return
    with nb.tree_build("test-supporting") as folder:
        renderer = cards.build(folder)
        if sys.platform == "win32":
            with scratch("cards-") as pictures:
                subprocess.run([renderer, *(Path(pictures) / f"{name}.png" for name in cards.NAMES)], check=True)
                cards.verify(Path(pictures))
        SupportingFolders.binary = build(folder)
        if sys.platform == "win32":
            unittest.main(verbosity=2)
        else:
            print("Cross-compiled the Windows supporting-folder tests. Run them on Windows.")


if __name__ == "__main__":
    main()
