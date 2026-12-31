"""Build the small on-demand settings installer in the platform runtime kit."""
import os
import plistlib
import shutil
import subprocess
from pathlib import Path

import built
import native_build

ROOT = native_build.ROOT
PACKAGE = "rominabox-editor-install"


def compile_helper(triple: str, licenses: Path) -> Path:
    env = os.environ.copy()
    if triple == "x86_64-pc-windows-gnu":
        cc = "x86_64-w64-mingw32-gcc"
        env.update(CC_x86_64_pc_windows_gnu=cc, AR_x86_64_pc_windows_gnu="x86_64-w64-mingw32-ar",
                   CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=cc)
    common = ["--locked", "-p", PACKAGE, "--target", triple]
    subprocess.run(["cargo", "build", "--profile", "editor", *common], cwd=ROOT / "desktop", env=env, check=True)
    tree = subprocess.check_output(["cargo", "tree", *common, "--prefix", "none", "-e", "normal"],
                                   cwd=ROOT / "desktop", text=True)
    licenses.mkdir(parents=True, exist_ok=True)
    for line in set(tree.splitlines()):
        name, version, *_ = line.split()
        if name != PACKAGE:
            source = ROOT / "licenses/crates" / f"{name}-{version.removeprefix('v')}.txt"
            shutil.copyfile(source, licenses / source.name)
    suffix = ".exe" if "windows" in triple else ""
    return built.target_dir() / triple / "editor" / (PACKAGE + suffix)


def stage(kit: Path, target: str) -> None:
    folder = kit / "editor"
    licenses = folder / "licenses"
    if target == "windows-x86_64":
        triple = "x86_64-pc-windows-gnu" if native_build.cross_windows(target) else "x86_64-pc-windows-msvc"
        shutil.copyfile(compile_helper(triple, licenses), folder / "editor-install.exe")
        return
    if target != "macos-universal":
        raise ValueError(f"No settings installer for {target}")
    binaries = [compile_helper(triple, licenses) for triple in ("aarch64-apple-darwin", "x86_64-apple-darwin")]
    app = folder / "Editor Install.app"
    binary = app / "Contents/MacOS/EditorInstall"
    binary.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["lipo", "-create", *binaries, "-output", binary], check=True)
    info = dict(CFBundleExecutable=binary.name, CFBundleName="ROM-in-a-Box", CFBundlePackageType="APPL",
                CFBundleIdentifier="com.rominabox.editor-install", CFBundleVersion="1", LSUIElement=True,
                CFBundleDocumentTypes=[dict(CFBundleTypeExtensions=["ribsettings"], CFBundleTypeRole="Viewer",
                                            CFBundleTypeName="Game settings", LSHandlerRank="None")])
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
