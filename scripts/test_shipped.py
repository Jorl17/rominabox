"""Check that the core options in an export reach the game's options file,
and that the settings a player chose in the game's menu reach the next launch.

The options of a core come from the game's data directory, not from the app,
so in the launcher we put the export's values there before RetroArch starts.
A file already in the data directory must not hide the export's values,
whether it is a copy from an older data location, a file from an earlier
export of the same game, or a file that RetroArch rewrote with every option
of the core. A value that the player changed after we last set it stays.

For a player setting it is the other way round, and in the export we only
set the default. On the next launch we give RetroArch the value that the
player chose in the game's menu, from a separate file in the game's data,
whatever the default in a later export. A player who never chose gets the
default from the export.

We compile the launcher as a plan tool, with which we prepare the data
directory and exit before any core or window exists. On macOS this is the
plan entry, and on Windows the game's launcher, stopped by ROMINABOX_PLAN_ONLY.

    uv run python scripts/test_shipped.py
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import zipfile
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import native_build  # noqa: E402
import scratch  # noqa: E402
import toolchain  # noqa: E402
from launcher_plan import compile_plan, windows_part  # noqa: E402
import exported_game  # noqa: E402
import menu_shots  # noqa: E402
from exported_game import QUIET_ENV  # noqa: E402
from launch_header import TEST_USER_DATA_ENV, launch_declaration  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
LAUNCHER = ROOT / "desktop/src-tauri/launcher"
CORE = "Nestopia"
FILTER = "nestopia_blargg_ntsc_filter"

# The file we get from RetroArch for a game exported without options, with
# every option of the core at its default.
RETROARCH_DEFAULTS = (
    'nestopia_aspect = "auto"\n'
    f'{FILTER} = "composite"\n'
    'nestopia_palette = "royaltea"\n'
)


def write(path: Path, text: str) -> None:
    """Return `text` in the file format of the exporter and RetroArch: UTF-8,
    with LF line ends on every platform."""
    path.write_bytes(text.encode("utf-8"))


# The lines in which we declare the player settings in an export's plan, as
# we write them in packaging: file, key, default.
PLAYER_SETTINGS = (
    "player_setting\tvolume.cfg\taudio_volume\t0.0\n"
    "player_setting\tbackground-play.cfg\tpause_nonactive\t{pause}\n"
    "player_setting\trumble.cfg\tinput_rumble_enable\ttrue\n"
)


def in_user_data(user_data: Path, folder: Path) -> str:
    """Return `folder` inside `user_data` as we write it in a launch plan: below
    $user_data, which is `user_data` in a test's launch."""
    return "$user_data/" + folder.relative_to(user_data).as_posix()


def ship_plan(resources: Path, data: str, pause_nonactive: str = "true",
              managed: tuple[str, ...] = ("logs",), shader_initial: str | None = None,
              system: str = "megadrive") -> None:
    """Return the export's launch plan, with `data` as its data folder."""
    resources.mkdir(parents=True, exist_ok=True)
    write(
        resources / "launch.plan",
        "identity\tplan\n"
        "content\tcontent/Plan Game.md\n"
        "title\tPlan\n"
        f"system\t{system}\n"
        "console\tMega Drive / Genesis\n"
        "made_with\t0.3.0\n"
        + PLAYER_SETTINGS.format(pause=pause_nonactive)
        + (f"shader_initial\t{shader_initial}\n" if shader_initial else "")
        + f"data_dir\t{data}\n"
        + "".join(f"managed\t{name}\n" for name in managed)
        + "\n---config---\n"
        'audio_driver = "null"\n'
    )


def ship(resources: Path, data: str, options: str) -> None:
    """Return the export, a launch plan and the options file we stage at packaging."""
    ship_plan(resources, data)
    shipped = resources / "core-options" / CORE
    shipped.mkdir(parents=True, exist_ok=True)
    write(shipped / f"{CORE}.opt", options)


def launch(binary: Path, home: Path, user_data: Path) -> None:
    ran = plan_tool(binary, home, user_data)
    if ran.returncode != 0:
        raise SystemExit(f"the launcher plan tool exited {ran.returncode}\n{ran.stderr[-400:]}")


def plan_tool(binary: Path, home: Path, user_data: Path | None) -> subprocess.CompletedProcess:
    """Run a plan-only launch with `user_data` as the per-user data folder. With
    None, it is the platform's folder, below HOME on macOS."""
    env = os.environ.copy()
    env["ROMINABOX_PLAN_ONLY"] = "1"
    # A separate HOME for the test, with a Mac game's data below it when no
    # folder is set.
    env["HOME"] = str(home)
    env.pop(TEST_USER_DATA_ENV, None)
    if user_data is not None:
        env[TEST_USER_DATA_ENV] = str(user_data)
    # A launch that is not quiet. A quiet run never pauses in the background,
    # which would hide the player's background-play choice.
    env.pop(QUIET_ENV, None)
    return subprocess.run([str(binary)], env=env, capture_output=True, text=True, timeout=30)


def values(path: Path) -> dict[str, str]:
    found = {}
    for line in path.read_text().splitlines():
        key, equals, value = line.partition("=")
        if equals:
            found[key.strip()] = value.strip().strip('"')
    return found


def run() -> list[str]:
    failures = []

    def expect(label: str, got: dict[str, str], key: str, wanted: str | None) -> None:
        if got.get(key) != wanted:
            failures.append(f"{label}: {key} is {got.get(key)!r}, expected {wanted!r}")

    with scratch.scratch("rominabox-core-options-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        home = root / "home"
        home.mkdir()

        # In a new data directory we write the export's value.
        fresh = root / "fresh"
        ship(resources, in_user_data(root, fresh), f'{FILTER} = "disabled"\n')
        codes = resources / "defaults/codes" / CORE / "game.cht"
        codes.parent.mkdir(parents=True)
        write(codes, 'cheats = "1"\ncheat0_code = "AAAA-BBBB"\ncheat0_enable = "true"\n')
        launch(binary, home, root)
        installed = fresh / "cheats" / CORE / "game.cht"
        expect("game codes", values(installed), "cheat0_code", "AAAA-BBBB")
        codes.unlink()
        launch(binary, home, root)
        expect("removed game codes", values(installed), "cheat0_code", None)
        expect("fresh data", values(fresh / "config" / CORE / f"{CORE}.opt"), FILTER, "disabled")

        # A file that existed before we shipped the value in the export.
        data = root / "data"
        game_options = data / "config" / CORE / f"{CORE}.opt"
        game_options.parent.mkdir(parents=True)
        write(game_options, RETROARCH_DEFAULTS)
        ship(resources, in_user_data(root, data), f'{FILTER} = "disabled"\n')
        launch(binary, home, root)
        got = values(game_options)
        expect("file from before the export", got, FILTER, "disabled")
        expect("file from before the export", got, "nestopia_palette", "royaltea")

        # In RetroArch the file is written again with every option when the
        # game closes. Launching the same export again changes nothing.
        write(game_options, RETROARCH_DEFAULTS.replace('"composite"', '"disabled"'))
        launch(binary, home, root)
        expect("relaunch", values(game_options), FILTER, "disabled")

        # The player changes it afterwards. We keep that value on this launch,
        # and after an export that ships the same value again.
        write(game_options, RETROARCH_DEFAULTS.replace('"composite"', '"svideo"'))
        launch(binary, home, root)
        expect("player's change", values(game_options), FILTER, "svideo")
        ship(resources, in_user_data(root, data), f'{FILTER} = "disabled"\n')
        launch(binary, home, root)
        expect("player's change after re-export", values(game_options), FILTER, "svideo")

        # We give a new value from a new export to a player who never changed it.
        other = root / "other"
        ship(resources, in_user_data(root, other), f'{FILTER} = "disabled"\n')
        launch(binary, home, root)
        other_options = other / "config" / CORE / f"{CORE}.opt"
        write(other_options, RETROARCH_DEFAULTS.replace('"composite"', '"disabled"'))
        ship(resources, in_user_data(root, other), f'{FILTER} = "rgb"\n')
        launch(binary, home, root)
        expect("new export value", values(other_options), FILTER, "rgb")

        # When an export no longer sets the option, the core's default applies.
        ship(resources, in_user_data(root, other), 'nestopia_aspect = "4:3"\n')
        launch(binary, home, root)
        got = values(other_options)
        expect("option no longer shipped", got, FILTER, None)
        expect("option newly shipped", got, "nestopia_aspect", "4:3")

        # With an export that has no options at all, every option set by an
        # earlier export goes back to the core's default. We remove only the
        # shipped file and its folders, each by name, never recursively.
        (resources / "core-options" / CORE / f"{CORE}.opt").unlink()
        (resources / "core-options" / CORE).rmdir()
        (resources / "core-options").rmdir()
        launch(binary, home, root)
        expect("no options shipped", values(other_options), "nestopia_aspect", None)

        # We still copy a shipped file without assignments to a game that has
        # no file, as with the copy it replaced.
        probe = resources / "core-options" / "probe-core"
        probe.mkdir(parents=True)
        write(probe / "copied.cfg", "copied-from-kit\n")
        plain = root / "plain"
        ship_plan(resources, in_user_data(root, plain))
        launch(binary, home, root)
        copied = plain / "config" / "probe-core" / "copied.cfg"
        if not copied.is_file() or copied.read_text() != "copied-from-kit\n":
            failures.append("a shipped file without assignments did not reach a fresh game")
        (probe / "copied.cfg").unlink()
        probe.rmdir()
        (resources / "core-options").rmdir()

        # The same rule as for core options applies to remaps and controller
        # profiles. A file left by an earlier export does not replace the new app.
        pads = root / "pads"
        remap = pads / "remaps" / "Genesis Plus GX" / "Genesis Plus GX.rmp"
        profile = pads / "autoconfig" / "hid" / "Pad.cfg"
        for leftover, text in ((remap, 'input_libretro_device_p1 = "1"\n'),
                               (profile, 'input_b_btn = "1"\n')):
            leftover.parent.mkdir(parents=True)
            write(leftover, text)
        ship_plan(resources, in_user_data(root, pads))
        shipped_remap = resources / "remaps" / "Genesis Plus GX" / "Genesis Plus GX.rmp"
        shipped_profile = resources / "autoconfig" / "hid" / "Pad.cfg"
        for shipped, text in ((shipped_remap, 'input_libretro_device_p1 = "513"\n'),
                              (shipped_profile, 'input_b_btn = "2"\n')):
            shipped.parent.mkdir(parents=True)
            write(shipped, text)
        launch(binary, home, root)
        expect("remap from an earlier export", values(remap), "input_libretro_device_p1", "513")
        expect("controller profile from an earlier export", values(profile), "input_b_btn", "2")

        # The person who builds the game chooses the firmware, never the player.
        # We replace a different file with the shipped one, and remove a file
        # from an earlier export when this one has none. A file from a core stays.
        bios = root / "bios"
        system = bios / "system"
        system.mkdir(parents=True)
        (system / "core-made.dat").write_bytes(b"core")
        ship_plan(resources, in_user_data(root, bios))
        firmware = resources / "firmware"
        firmware.mkdir()
        (firmware / "scph1001.bin").write_bytes(b"first")
        launch(binary, home, root)
        (firmware / "scph1001.bin").unlink()
        (firmware / "scph5501.bin").write_bytes(b"second")
        (system / "scph5501.bin").write_bytes(b"left over")
        launch(binary, home, root)
        if (system / "scph5501.bin").read_bytes() != b"second":
            failures.append("firmware: a different file in the game was not replaced")
        if (system / "scph1001.bin").exists():
            failures.append("firmware: a file the earlier export shipped was left behind")
        if (system / "core-made.dat").read_bytes() != b"core":
            failures.append("firmware: a file the core wrote was touched")

        # PCSX2 reads patches from its system directory. An update can
        # remove one section or the last file without disturbing other files.
        pnach = resources / "defaults/pcsx2/patches/TEST-12345_01234567-0.pnach"
        pnach.parent.mkdir(parents=True, exist_ok=True)
        installed = system / "pcsx2/patches" / pnach.name
        for contents in ("[First]\npatch=1", "[Second]\npatch=2"):
            write(pnach, contents)
            launch(binary, home, root)
            if not installed.is_file() or installed.read_bytes() != pnach.read_bytes():
                failures.append("a PCSX2 patch did not reach the game's system folder")
        pnach.unlink()
        launch(binary, home, root)
        if installed.exists():
            failures.append("an earlier export left a PCSX2 patch in the game")

        # We put the PPF patch of a PlayStation disc at the top of the game's
        # data, the folder where the player starts, because PCSX ReARMed looks
        # for it there under the disc's serial. We remove it when a later export
        # has none, and keep the game's files beside it.
        (bios / "core-written.dat").write_bytes(b"the game's own")
        patches = resources / "patches"
        patches.mkdir()
        (patches / "SCES_015.64").write_bytes(b"PPF30 patch")
        launch(binary, home, root)
        if not (bios / "SCES_015.64").is_file() or (bios / "SCES_015.64").read_bytes() != b"PPF30 patch":
            failures.append("patch: the shipped PPF did not reach the top of the game's data")
        (patches / "SCES_015.64").unlink()
        launch(binary, home, root)
        if (bios / "SCES_015.64").exists():
            failures.append("patch: a PPF the earlier export shipped was left behind")
        if (bios / "core-written.dat").read_bytes() != b"the game's own":
            failures.append("patch: a file of the game's own beside it was touched")
        if not (system / "scph5501.bin").is_file():
            failures.append("patch: shipping patches removed the firmware")
    return failures


def run_player_settings() -> list[str]:
    """Return the value we give RetroArch for a setting the player changes in the menu."""
    failures = []

    def expect(label: str, data: Path, key: str, wanted: str | None) -> None:
        got = values(data / "retroarch.cfg").get(key)
        if got != wanted:
            failures.append(f"{label}: {key} is {got!r}, expected {wanted!r}")

    with scratch.scratch("rominabox-player-settings-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        home = root / "home"
        home.mkdir()
        data = root / "data"

        # With nothing chosen, each setting has the export's default.
        ship_plan(resources, in_user_data(root, data), pause_nonactive="true")
        launch(binary, home, root)
        expect("no choice", data, "pause_nonactive", "true")
        expect("no choice", data, "audio_volume", "0.0")
        expect("no choice", data, "input_rumble_enable", "true")
        if (data / "background-play.cfg").exists():
            failures.append("the export's default was written into the player's file")

        # A player who never chose gets the new default from a new export.
        ship_plan(resources, in_user_data(root, data), pause_nonactive="false")
        launch(binary, home, root)
        expect("new default, no choice", data, "pause_nonactive", "false")

        # The player chooses in the menu, and we write the setting's file.
        write(data / "background-play.cfg", 'pause_nonactive = "true"\n')
        write(data / "volume.cfg", 'audio_volume = "-35.6"\n')
        write(data / "rumble.cfg", 'input_rumble_enable = "false"\n')
        launch(binary, home, root)
        expect("the player's choice", data, "pause_nonactive", "true")
        expect("the player's choice", data, "audio_volume", "-35.6")
        expect("the player's choice", data, "input_rumble_enable", "false")

        # After a re-export with the other default, the player's choice stays.
        ship_plan(resources, in_user_data(root, data), pause_nonactive="false")
        launch(binary, home, root)
        expect("re-export after a choice", data, "pause_nonactive", "true")
        if values(data / "background-play.cfg").get("pause_nonactive") != "true":
            failures.append("a re-export changed the player's own file")

        # Only the setting's key comes from its file.
        write(
            data / "background-play.cfg",
            'pause_nonactive = "false"\nvideo_driver = "vulkan"\n')
        launch(binary, home, root)
        expect("a stray key in a setting's file", data, "video_driver", None)
        expect("a stray key in a setting's file", data, "pause_nonactive", "false")
    return failures


def run_game_manifest() -> list[str]:
    """On every launch we write the game's manifest and copy its icon into
    its data, and before anything reads the data, we import a backup that the
    player chose in the menu."""
    failures = []
    with scratch.scratch("rominabox-game-manifest-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        home = root / "home"
        home.mkdir()
        data = root / "data"
        ship_plan(resources, in_user_data(root, data), managed=("logs", "saves"))
        (resources / "game-icon.png").write_bytes(b"\x89PNG icon")
        launch(binary, home, root)
        written = (data / "game.json").read_text(encoding="utf-8") if (data / "game.json").exists() else "{}"
        manifest = json.loads(written)
        expected = {"format": 1, "identity": "plan", "title": "Plan", "system": "megadrive",
                    "console": "Mega Drive / Genesis", "content": "Plan Game", "made_with": "0.3.0",
                    "player_files": ["volume.cfg", "background-play.cfg", "rumble.cfg"]}
        for member, value in expected.items():
            if manifest.get(member) != value:
                failures.append(f"the manifest's {member} is not {value!r}: {written!r}")
        # On macOS, the app, by the path the launcher resolves.
        if sys.platform == "darwin" and manifest.get("app") != str(binary.parents[2].resolve()):
            failures.append(f"the manifest does not name the app {binary.parents[2].resolve()}: {written!r}")
        if not (data / "game-icon.png").is_file() or (data / "game-icon.png").read_bytes() != b"\x89PNG icon":
            failures.append("the game's icon is not beside its manifest")

        # A backup the player chose in the menu, with a state named after
        # another game's file: we import it, renamed, and remove the zip.
        backup = {**manifest, "identity": "other", "content": "Other"}
        with zipfile.ZipFile(data / "import.zip", "w") as archive:
            archive.writestr("game.json", json.dumps(backup))
            archive.writestr("saves/Other.srm", "imported save")
        write(data / "saves" / "Plan Game.srm", "old save")
        # And the request to start the game again, left by a player that
        # ended before it could act on it.
        write(data / "restart-after-import", "")
        launch(binary, home, root)
        if (data / "restart-after-import").exists():
            failures.append("a request to start the game again stayed from before the launch")
        if (data / "saves" / "Plan Game.srm").read_text() != "imported save":
            failures.append("the backup set aside was not imported, renamed to this game's file")
        if (data / "import.zip").exists():
            failures.append("the backup set aside stayed after the launch")

        # One for another console: the game still starts, with its own data.
        with zipfile.ZipFile(data / "import.zip", "w") as archive:
            archive.writestr("game.json", json.dumps({**backup, "system": "gbc"}))
            archive.writestr("saves/Other.srm", "wrong console")
        ran = plan_tool(binary, home, root)
        if ran.returncode != 0 or (data / "saves" / "Plan Game.srm").read_text() != "imported save":
            failures.append(f"a backup for another console stopped the launch or changed the data: {ran.stderr[-300:]}")
        if (data / "import.zip").exists():
            failures.append("the refused backup stayed after the launch")
    return failures


def run_shader_choice() -> list[str]:
    """We store the filter that a player chose by its id, as in the menu, and on
    the next launch we look for that filter's file wherever the game's files
    are now. After a re-export a Windows game unpacks into a new folder, and a
    Mac game can be moved. A saved path would point to the old folder, and the
    first launch after a re-export would have no filter."""
    failures = []
    presets = {"none": "", "scanlines": "shaders/scanlines/scanlines.glslp",
               "royale": "shaders/glsl/crt/crt-royale.glslp"}
    with scratch.scratch("rominabox-shader-choice-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        home = root / "home"
        home.mkdir()
        data = root / "data"
        ship_plan(resources, in_user_data(root, data), shader_initial=presets["scanlines"])
        assets = resources / "menu-assets"
        assets.mkdir(parents=True, exist_ok=True)
        write(assets / "shaders.cfg",
              f'shader_ids = "{" ".join(presets)}"\n'
              + "".join(f'shader_preset_{name} = "{preset}"\n' for name, preset in presets.items()))
        for preset in filter(None, presets.values()):
            (assets / preset).parent.mkdir(parents=True, exist_ok=True)
            write(assets / preset, "shaders = 1\n")

        def started(label: str, wanted: str) -> None:
            ran = plan_tool(binary, home, root)
            said = [line.split("\t", 1)[1] for line in ran.stdout.splitlines() if line.startswith("shader\t")]
            got = Path(said[0]).resolve() if said else None
            expected = (assets / wanted).resolve() if wanted else None
            if ran.returncode != 0 or got != expected:
                failures.append(f"{label}: the launch asks for {got}, expected {expected}")

        started("no choice", presets["scanlines"])
        write(data / "shader-choice", "royale\n")
        started("the player chose CRT Royale", presets["royale"])
        write(data / "shader-choice", "none\n")
        started("the player chose Unfiltered", "")
        write(data / "shader-choice", "gone\n")
        started("a filter this export no longer has", presets["scanlines"])
    return failures


def run_plan_places() -> list[str]:
    """Check that the data folder and managed folders of a plan stay in bounds.

    We refuse the content path when it starts at a root or climbs out with
    `..`, and apply the same rule to every managed folder and to the data
    folder below $user_data. The data folder must be a folder below
    $user_data, so we refuse an absolute one and the per-user folder itself.
    For a refused plan we stop before we make anything, so the place in the
    plan is never created.
    """
    failures = []
    with scratch.scratch("rominabox-plan-places-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        home = root / "home"
        home.mkdir()
        # The per-user folder of the launch, one below the scratch folder, so
        # that a plan that climbs out of it ends up where we look.
        user_data = root / "user-data"
        data = "$user_data/data"
        # Each case contains the data folder, the managed folders, and where we
        # would write if we followed it.
        cases = {
            "an absolute data folder": (str(root / "absolute-data"), ("logs",), root / "absolute-data"),
            "the per-user folder itself": ("$user_data/", ("logs",), user_data),
            "the per-user folder by its `.`": ("$user_data/.", ("logs",), user_data),
            "a data folder climbing out of $user_data": (
                "$user_data/../escaped-user-data", ("logs",), root / "escaped-user-data"),
            "a managed folder climbing out": (data, ("logs", "../escaped-managed"), user_data / "escaped-managed"),
            # Joined to the data folder, this path is inside it on macOS and is
            # no folder at all on Windows. We check for the refusal.
            "a managed folder from the root": (data, ("logs", str(root / "rooted")), None),
        }
        for label, (data_dir, managed, escaped) in cases.items():
            ship_plan(resources, data_dir, managed=managed)
            ran = plan_tool(binary, home, user_data)
            if ran.returncode == 0:
                failures.append(f"{label}: the launcher was not refused")
            elif "leaves" not in ran.stderr:
                failures.append(f"{label}: refused for another reason: {ran.stderr.strip()[-300:]}")
            if escaped is not None and escaped.exists():
                failures.append(f"{label}: the launcher made {escaped}")

        # A plan as we write it in an export still launches, in the per-user
        # folder: the one set in the test, or on macOS, with none set, HOME's.
        ship_plan(resources, "$user_data/ROM-in-a-Box/Games/plan", managed=("logs", "overlays/keyboards"))
        places = {"the test's per-user folder": (user_data, user_data)}
        if sys.platform == "darwin":
            places["HOME's per-user folder"] = (None, home / "Library/Application Support")
        for label, (named, folder) in places.items():
            ran = plan_tool(binary, home, named)
            games = folder / "ROM-in-a-Box/Games/plan"
            if ran.returncode != 0:
                failures.append(f"an export's plan in {label} was refused: {ran.stderr.strip()[-300:]}")
            elif not (games / "retroarch.cfg").is_file() or not (games / "overlays/keyboards").is_dir():
                failures.append(f"an export's plan in {label} did not make its data folder at {games}")
    return failures


def stand_in_player(path: Path) -> None:
    """Return a program in place of the player that ends at once, with no window."""
    toolchain.activate()
    source = path.with_name("stand-in-player.c")
    path.parent.mkdir(parents=True, exist_ok=True)
    write(source, "int main(void) { return 0; }\n")
    built = subprocess.run([toolchain.describe()["cc"], "-O2", "-static", "-o", str(path), str(source)],
                           capture_output=True, text=True)
    if built.returncode != 0:
        raise SystemExit(built.stderr[-600:] or "the stand-in player did not compile")


def run_forget_places() -> list[str]:
    """Check that UNINSTALL removes the game's folder in the ROM-in-a-Box games
    folder, and nothing else.

    In the program of a Windows game we remove the game's data folder after
    the player ends, outside the game's sandbox and with all of the person's
    rights (forget_if_asked, launcher/windows/main.c). Whatever folder the
    plan contains, we only remove a folder of the games folder below the
    per-user folder. We use a stand-in player that ends at once, and a quiet
    launch. On a Mac we remove the game's folder inside its sandbox when the
    player exits, so this check is for Windows only.
    """
    if sys.platform != "win32":
        return []
    failures = []
    marker = launch_declaration("RIB_FORGET_MARKER")
    with scratch.scratch("rominabox-forget-places-") as made:
        root = Path(made)
        binary, resources = compile_plan(root)
        stand_in_player(binary.parent / windows_part("Player"))
        user_data = root / "user-data"
        games = user_data / "ROM-in-a-Box" / "Games"
        # Each case contains the plan's data folder, the folder in it, and
        # whether UNINSTALL removes it. The game's folder comes first, to show
        # that the launch reached the removal at all.
        cases = {
            "the game's folder in the games folder": ("$user_data/ROM-in-a-Box/Games/plan", games / "plan", True),
            "a folder beside the games folder": ("$user_data/ROM-in-a-Box/kept", games.parent / "kept", False),
            "a folder outside ROM-in-a-Box": ("$user_data/kept", user_data / "kept", False),
            "the games folder itself": ("$user_data/ROM-in-a-Box/Games", games, False),
            "an absolute folder": (str(root / "absolute"), root / "absolute", False),
        }
        for label, (data_dir, folder, removed) in cases.items():
            folder.mkdir(parents=True, exist_ok=True)
            write(folder / marker, "")
            write(folder / "the-persons-file", "kept\n")
            ship_plan(resources, data_dir)
            env = os.environ.copy()
            env.pop("ROMINABOX_PLAN_ONLY", None)
            env[QUIET_ENV] = "1"
            env[TEST_USER_DATA_ENV] = str(user_data)
            ran = subprocess.run([str(binary)], env=env, stdin=subprocess.DEVNULL, capture_output=True,
                                 text=True, timeout=60)
            said = f" (exit {ran.returncode}: {ran.stderr.strip()[-300:]})"
            if removed and folder.exists():
                failures.append(f"{label}: UNINSTALL left {folder}{said}")
            if not removed and not (folder / "the-persons-file").is_file():
                failures.append(f"{label}: UNINSTALL removed {folder}{said}")
    return failures


def run_menu_sounds() -> list[str]:
    """Check that the menu sounds are in the folder that we give RetroArch in an
    exported game.

    When the game starts, the menu's OK, Cancel and movement sounds come from
    `assets_directory/sounds`, and no other sound plays. We prepare an export
    with a sound pack with the launcher, in which we write the game's config
    and stop before RetroArch. The folder in the config must be the folder
    where we put the pack in the export.
    """
    import size_bundles  # noqa: E402

    with scratch.scratch("rominabox-menu-sounds-") as made:
        root = Path(made)
        rom = root / "stand-in.bin"
        rom.write_bytes(b"RIBsounds")
        name = "shipped-menu-sounds"
        # We unpack the game with the launcher from the tree, and it contains
        # the packs from the tree, not those from the last build of the kit.
        app = size_bundles.export(
            size_bundles.cli(), name, menu_shots.staged_kit(root / "kit"),
            size_bundles.core_cache(), rom, {"menuSounds": "blip"},
        )
        # We remove the game's files, and what we made to unpack them,
        # however this ends.
        try:
            with menu_shots.game_folder(app) as folder:
                shipped = exported_game.resources_of(folder) / "assets" / "sounds"
                if not (shipped / "ok.wav").is_file():
                    return [f"the export shipped no pack at {shipped}"]
                binary, resources = compile_plan(root)
                shutil.copytree(exported_game.resources_of(folder), resources, dirs_exist_ok=True)
        finally:
            size_bundles.remove_owned(app.parent)
        # The export's data folder is below the per-user folder, which we set
        # here for this run. A game in its sandbox could not write here, so we
        # run the plan tool outside it, as we run an unsigned Mac one whatever
        # its plan contains.
        plan = resources / "launch.plan"
        exported = plan.read_text(encoding="utf-8")
        write(plan, "".join(line for line in exported.splitlines(keepends=True)
                            if not line.startswith("sandbox\t")))
        data = exported_game.launch.data_dir(exported, root)
        home = root / "home"
        home.mkdir()
        launch(binary, home, root)
        written = data / "retroarch.cfg"
        if not written.is_file():
            return ["the launcher wrote no retroarch.cfg"]
        assets = values(written).get("assets_directory", "")
        told = Path(assets) / "sounds" / "ok.wav"
        if not told.is_file():
            return [f"menu sounds: RetroArch is told they are in {assets}/sounds, which does not "
                    f"hold the pack (it is in {resources / 'assets/sounds'})"]
    return []


# The modules that a Windows launcher shares, with its file layer and path
# rules. We cannot run them on Windows here, but we check that they compile
# there, so that no POSIX-only call can slip in.


def windows_build(directory: Path) -> list[str]:
    zig = shutil.which("zig")
    if not zig:
        print("core options: Windows build not checked, zig is not installed")
        return []
    failures = []
    for source in native_build.launch_sources("windows"):
        name = source.relative_to(LAUNCHER.parent).as_posix()
        built = subprocess.run(
            [zig, "cc", "-target", "x86_64-windows-gnu", "-Wall", "-Wextra", "-Werror",
             *native_build.launcher_includes("windows"),
             "-c", str(source), "-o", str(directory / f"{name.replace('/', '-')}.obj")],
            capture_output=True, text=True,
        )
        if built.returncode != 0:
            failures.append(f"{name} does not build for Windows:\n{built.stderr[-600:]}")
    return failures


def run_resource_plan() -> list[str]:
    """Run the standalone Mac plan binary through normal exit. It contains
    no player. A refusal with an occupied destination proves it used the
    declaration, even though the mapping is gone after a successful exit."""
    if sys.platform != "darwin":
        return []
    with scratch.scratch("rominabox-resource-plan-") as made:
        root = Path(made).resolve()
        binary, resources = compile_plan(root)
        env = {**os.environ, TEST_USER_DATA_ENV: str(root), QUIET_ENV: "1"}
        env.pop("ROMINABOX_PLAN_ONLY", None)
        location = "ROM-in-a-Box/Games/plan"
        pack = resources / "content/textures"
        pack.mkdir(parents=True)
        sample = pack / "sample.png"
        sample.write_bytes(b"sample")
        plan = resources / "launch.plan"
        write(plan, "identity\tplan\nsandbox\t1\ncontent\tcontent/Example.gdi\n"
              f"data_dir\t$user_data/{location}\nmanaged\tlogs\nmanaged\tsystem\n"
              "resource\tdc/textures\n---config---\naudio_driver = \"null\"\n")
        link = root / location / "system/dc/textures"
        for attempt in range(2):
            ran = subprocess.run([binary], env=env, capture_output=True, text=True, timeout=15)
            if ran.returncode or not link.parent.is_dir() or link.is_symlink() or link.exists():
                return [f"resource launch {attempt}: {ran.returncode} {ran.stderr}"]
            if not attempt:
                # The launcher must refuse to replace even a link to the
                # correct source when it has no record of creating it.
                link.symlink_to(pack)
                refused = subprocess.run([binary], env=env, capture_output=True, timeout=15)
                if refused.returncode != 1 or not link.is_symlink() or link.readlink() != pack:
                    return ["the launcher accepted or removed an unrelated link"]
                link.unlink()
        if sample.read_bytes() != b"sample":
            return ["resource cleanup changed the source"]
    return []


def run_quality_startup() -> None:
    layer = "windows" if sys.platform == "win32" else "posix"
    with scratch.scratch("rominabox-quality-startup-") as made:
        program = Path(made).resolve() / "startup.exe"
        subprocess.run([
            toolchain.describe()["cc"], "-Wall", "-Wextra", "-Werror",
            f"-I{LAUNCHER}", f"-I{ROOT / 'vendor/retroarch'}",
            str(ROOT / "scripts/native_runtime/test_quality_startup.c"),
            str(LAUNCHER / "shipped_settings.c"), str(LAUNCHER / "portable_fs.c"),
            str(LAUNCHER / layer / "portable_fs.c"), "-o", str(program),
        ], check=True)
        subprocess.run([str(program)], cwd=made, check=True)


def main() -> int:
    run_quality_startup()
    failures = (run() + run_player_settings() + run_game_manifest() + run_shader_choice() + run_plan_places() + run_forget_places()
                + run_menu_sounds() + run_resource_plan())
    with scratch.scratch("rominabox-core-options-windows-") as made:
        failures += windows_build(Path(made))
    for failure in failures:
        print(f"FAIL {failure}")
    if failures:
        return 1
    print("core options: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
