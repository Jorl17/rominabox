<p align="center">
  <a href="https://www.rominabox.app"><img src=".github/readme/hero.gif" alt="ROM-in-a-Box: turn any ROM into a standalone app" width="840"></a>
</p>

# ROM-in-a-Box

ROM-in-a-Box is an app that bundles a ROM with a custom version of RetroArch into a standalone app for macOS or Windows. In other words, turn any ROM into a standalone app.

**[Website](https://www.rominabox.app)** · **[Download](https://github.com/Jorl17/rominabox/releases/latest)**

## Features

- Drop a ROM, check its name, console and box art, choose a menu design, and export an app for Mac, Windows or both.
- Double-click the app to play. Press Esc for a menu with save slots, controls, shaders and settings.
- RetroAchievements, with the possibility of sharing one sign-in across every ROM-in-a-Box game.
- Any RetroArch-compatible shader, and controller remapping on a picture of each console's pad.
- ROM hacks in IPS, UPS, BPS, xdelta and PPF, applied when you export.
- Every game has its own settings and saves, and runs in a sandbox.

For the full list of features, see [rominabox.app](https://www.rominabox.app).

## Preparing a game

On **Menu and options**, choose a design or select **None** to leave out the game menu. Open **Visual enhancements** for picture filters and quality presets, **Controls** to change button assignments, or **Advanced** for startup and compatibility options. If the game needs a particular region, choose it under **Advanced → Compatibility → Region**. The choices depend on the console and the computers you want to play on. You can also go straight to **Next**.

For better compatibility, drop a PS2 BIOS file along with your game. If you skip it, the builder downloads [OpenPS2BIOS](https://github.com/TamaribaEmu/OpenPS2BIOS) when you export. You can make games for Windows x64 and Macs with Apple silicon. To sharpen 3D graphics, try **High** under **Visual enhancements**. Choose **Custom** to tune individual settings. If your edition includes **Widescreen 16:9** or **High-Res Mode**, the builder selects them by default.

Drop patch files with your game or add them under **Advanced → Patches**. On supported consoles, you can select individual emulator codes from RetroArch `.cht` files. RetroArch memory edits are unsupported.

For PlayStation 2, use PCSX2 `.pnach` files. **Use only my patch files** turns off the optional patches included with the emulator. This leaves automatic compatibility fixes unchanged.

Drop one or more HD texture packs with the game, or add them under **HD texture packs** on **Details**. Choose folders, ZIP or 7z archives without passwords. Keep the original image names. If two packs replace the same image, the lower pack in the list wins. Use the arrows to change the order.

For PlayStation 2, keep the original PNG or DDS names. You can also drop an Android pack for ARMSX2 (`.tar.zst`). We convert it automatically on export. If both versions are available, use the PCSX2 pack for the best image quality.

If a pack uses BC7, choose **Convert for wider compatibility** to use BC3 in the exported game. Some fine detail may be lost. The original pack stays unchanged.

For other consoles, choose a pack made for the game and emulator.

- **Dreamcast** uses Flycast packs with PNG or JPEG images.
- **Nintendo 64** uses Rice packs with PNG or BMP images. Choose the images instead of a texture cache.
- **GameCube** uses Dolphin packs with PNG or DDS images. Choose the folder for your edition of the game.

Choose **Copy settings from PCSX2** to combine global preferences with settings and patch files for this edition. To copy just the graphics, start in **Visual enhancements**. For compatibility settings alone, start in **Advanced**. You can also choose a portable installation, select a file or paste settings. Review the changes before applying them. Imported settings take priority. Remove them to restore your earlier choices.

### Moving a game

On Mac, move the whole `.app`. On Windows, double-click the `.exe`. Most Windows games fit in that one file. For a larger game you may also get a folder, for example `Adventure Data` beside `Adventure.exe`. Keep both together and leave the folder name unchanged.

By default, the first time you play on Windows you can move those game files to a fixed place on your PC. Then you can move just the `.exe` on that PC. If you decline, we remember your answer. To take an installed game to another computer, choose **Options → Make portable** in the game. After it closes, take the file and folder together. Saves stay on the original computer.

On the **Export** step, open **Advanced** to use a Data folder even for small games. For games with a folder, choose **Ask once**, **Install automatically** or **Keep beside the app**.

## Downloading

The [latest release](https://github.com/Jorl17/rominabox/releases/latest) has the builder for Macs with Apple silicon, for Intel Macs and for both, and an installer for Windows. Apple has notarized the Mac builders.

The Windows installer is not signed with a code-signing certificate, so Microsoft Defender SmartScreen may warn that it comes from an unknown publisher and call it dangerous. It is safe to run: choose **More info**, then **Run anyway**. A game made for Windows is not signed either, and someone who downloads it may see the same warning.

## Getting the source

RetroArch is in our fork, [rominabox-retroarch](https://github.com/Jorl17/rominabox-retroarch), included as a submodule:

```sh
git clone --recurse-submodules https://github.com/Jorl17/rominabox.git
```

## Building

You need [Node.js](https://nodejs.org), [Rust](https://www.rust-lang.org) with [Tauri's prerequisites](https://tauri.app/start/prerequisites/), and [uv](https://docs.astral.sh/uv/) for the scripts. To build the player (our RetroArch), you also need Git, CMake, Ninja, pkg-config and Xcode's command line tools on macOS, or MSYS2's UCRT64 toolchain on Windows.

To work on the builder's interface in a browser, without building RetroArch:

```sh
cd desktop
npm ci
npm run dev
```

Then open <http://127.0.0.1:1420/>.

To build the builder, build the player into a folder given as an absolute path, then the runtime kit from that build, then the builder, from the repository root. On Windows, leave out `--target macos-universal`. For a universal Mac kit, run `rustup target add aarch64-apple-darwin x86_64-apple-darwin` once to build the settings installer for both processors.

```sh
cd desktop && npm ci && cd ..
uv run python scripts/build_player.py --target macos-universal "$PWD/work/player"
uv run python scripts/build_kit.py "$PWD/work/player"
uv run python scripts/build_builder.py
```

The result is a signed `.app` on macOS and an installer on Windows. The builder includes [chdman](docs/build-chdman.md) for lossless disc compression. We compile it automatically for the computer running the builder, even when exporting for another platform. Neither the builder nor the games need Python to run.

The builder downloads each core on first use. For PlayStation 2 it checks the core and licence against the version pinned in this checkout. See [Building PCEE2](docs/build-pcee2.md) to use a local build or select a [PCEE2 release](https://github.com/Jorl17/pcee2-libretro/releases).

### Build Windows x64 on a Mac

Start with the Mac prerequisites above. From the repository root, set up the cross-compilers once and install the frontend dependencies.

```sh
brew install cmake ninja pkgconf mingw-w64 llvm@21 lld@21 makensis
rustup target add x86_64-pc-windows-msvc x86_64-pc-windows-gnu
npm --prefix desktop ci
```

The builder uses [cargo-xwin](https://github.com/rust-cross/cargo-xwin) to download and cache Microsoft's SDK and C runtime. Using it implies acceptance of the [Microsoft licence](https://go.microsoft.com/fwlink/?LinkId=2086102). To build just the player, launcher and runtime kit with MinGW, append `--runtime-only` to the command below. That path skips the Microsoft tools and the installer.

```sh
uv run --locked --group windows-cross python scripts/build_windows.py
```

Run the same command again for incremental builds. The Windows kit is in `work/windows-cross/player/builder-resources/runtime`. Pass that directory as `runtimeKit` with `"target": "windows"` to the Mac CLI to export a Windows game. The Mac renders the menu pictures locally and keeps its own builder resources separate.

The Windows builder and CLI are in `desktop/target/x86_64-pc-windows-msvc/release/`, with the installer under `bundle/nsis/`. If you set `CARGO_TARGET_DIR`, it replaces `desktop/target`. The builds run entirely on the Mac. Use Windows to test installation and gameplay.

To check the kit and inspect the installer on the Mac, install `sevenzip` with Homebrew and run `uv run python scripts/test.py windowscross`. The scope also exports a generated NES cartridge if the Windows Nestopia core is in the developer cache. To populate that cache, run `uv run python scripts/prepare_runtime.py --seed-core-cache --target windows-x86_64`.

For a clean rebuild, move `work/windows-cross/player` aside and run `cargo clean --manifest-path desktop/Cargo.toml --target x86_64-pc-windows-msvc --release` before rebuilding.

## Tests

```sh
uv run python scripts/test.py              # the fast scopes
uv run python scripts/test.py menu frontend # one or more scopes
uv run python scripts/test.py --all        # everything, including the slow scopes that start games
uv run python scripts/test.py --list       # what each scope covers, and what it leaves out
```

In most scopes we read the runtime kit, so build the player and the kit first, as in [Building](#building). You do not need the builder itself. In the slow scopes we start games with a hidden window.

**SLOW next to a scope.** Its run took more than twice as long as its last recorded time (`scripts/fixtures/scope-budgets.json`). It is a note about speed, not a failure.

**STALE files in the staging scope.** The kit's copies of the menu designs are older than the designs. Run `uv run python scripts/kit_assets.py` to copy them again.

**Skipped tests.** Some tests need a game or disc that the repository does not contain, and `scripts/fetch_test_content.py` downloads it. When the download is not possible, those tests are skipped, with the reason in the output.

## Menu designs

A menu design is a folder of RmlUi markup and stylesheets in `integrations/designs/`. To make one, follow [Writing a menu design](docs/design-authoring.md), and see [the screen contract](docs/screen-contract.md) for the elements every screen must have.

You can look at a design without starting a game:

- The Menu and options step of the builder shows a preview of the chosen design and palette.
- `rominabox-cli preview` draws a design's pause screen into a PNG, as described in [Checking a design](docs/design-authoring.md#checking-a-design).
- `uv run python scripts/menu_states.py work/menu-states` draws every state of every design in every palette.

## Command line

`rominabox-cli` does everything the builder does, through the same Rust code: identification, previews, projects and export. Commands read JSON on stdin and write JSON Lines on stdout. Run it with `--help`, or `schemas` for the full interface. In a built builder it is at `ROM-in-a-Box.app/Contents/Resources/bin/rominabox-cli` on macOS, and on the PATH after installing on Windows.

To see which options are available and preview the Windows layout, pass JSON on standard input. For example, from a shell on a Mac with a disc image in the current folder, run the following commands.

```sh
cli="/Applications/ROM-in-a-Box.app/Contents/Resources/bin/rominabox-cli"
echo '{"system":"ps2","target":"windows"}' | "$cli" enhancements
echo '{"rom":"Adventure.iso","title":"Adventure","system":"ps2","target":"windows","outputDir":"."}' | "$cli" expected-folder
```

See [game settings and saved projects](docs/project-archives.md) for examples of importing settings and exporting with a texture pack.

There is also a [skill for AI agents](plugin/skills/rominabox/SKILL.md) that describes how to use `rominabox-cli`. It is an idea from the early days of the project, and we have not kept it up to date.

## Things to know

- We build the Mac runtime kit on macOS and the Windows kit on Windows or [on a Mac](#build-windows-x64-on-a-mac). For exports to the other platform, we download a matching kit from this repository's releases when needed.
- Changes to RetroArch go into the fork first. Commit there, then commit the new submodule pointer here.
- Run every script with `uv run python`, so every machine uses the same Python and packages.
- Run `git config core.hooksPath .githooks` to use our hooks. With them, the whole test suite runs before every push.

## Project structure

- `desktop/`: the builder (Tauri and React) and, in `desktop/crates/rominabox-engine`, the Rust engine and the `rominabox-cli` command line.
- `vendor/retroarch/`: our RetroArch fork, with the in-game menu.
- `integrations/`: consoles, menu designs, shaders and controller profiles.
- `scripts/`: building, packaging and tests.
- `docs/`: guides to [menu designs](docs/design-authoring.md), [console packages](docs/console-packages.md), [menu sounds](docs/menu-sounds.md) and [the native runtime](docs/native-runtime.md).

## License

ROM-in-a-Box is licensed under the [GNU General Public License v3.0](LICENSE) or later.
Copyright (C) 2026 João Ricardo Lourenço.

The licences of third-party components are in [`licenses/`](licenses/).

ROM-in-a-Box does not include any games. Use it with games you own.
