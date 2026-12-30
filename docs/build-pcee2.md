# Build the PlayStation 2 core

Run these commands from the repository root on an Apple Silicon Mac. This is a developer build. The builder and exported games run without Python or a compiler.

Use Git, uv, Xcode with the Metal toolchain, CMake, Ninja and pkg-config. For the Windows target also install MinGW-w64. See the [Mac build setup](../README.md#build-windows-x64-on-a-mac) for the other Windows tools. Building the core alone needs neither the Microsoft SDK nor the Windows installer tools.

```sh
brew install cmake ninja pkgconf mingw-w64
xcrun --find metal
xcrun --find metallib
uv run python scripts/build_pcee2.py --target macos-arm64
uv run python scripts/build_pcee2.py --target windows-x86_64
```

If either Xcode lookup fails, install the Metal Toolchain in Xcode Settings under Components before building for macOS. Run only the command for the target you need. Use `--jobs 2` to limit parallel work. The default is three tasks.

On the first build we fetch the pinned sources, then compile the dependencies and core. Run the same command again for an incremental build. The targets share sources under `work/pcee2`, so build them in sequence. For a clean build or a different source revision, pass a fresh directory with `--work`. You can discard that build directory after checking the cached files.

| Target | Core in the developer cache |
| --- | --- |
| Apple Silicon | `work/core-cache/macos-arm64/cores/pcee2_libretro.dylib` |
| Windows x64 | `work/core-cache/windows-x86_64/cores/pcee2_libretro.dll` |

We also write `licenses/pcee2.txt` under the same target directory. Always keep the core and its notices together.

The core includes the game database, fonts, shaders and [PCSX2 patches](https://github.com/PCSX2/pcsx2_patches) pinned by the source submodule. On macOS we compile and embed the Metal shader library. On Windows we use MinGW with static runtime libraries and OpenGL support. No BIOS, game files or texture packs belong in the core cache.

## Use the local build

The builder and CLI download the patched core for the target computer on first export. Each download contains the core and its notices. We check both SHA-256 digests against [the release pin](../desktop/patched-cores.json) before installation and on reuse. A local build in the target cache takes precedence. Keep both files together. The exported game includes everything the player needs.

### From a checkout

[Clone with submodules](../README.md#getting-the-source) or run `git submodule update --init --recursive` in an existing checkout. Follow [Building](../README.md#building) to prepare the builder and runtime kit for each intended target. From the repository root, build the cores above. Then set the developer cache in the shell from which you run the builder or CLI.

```sh
export ROMINABOX_CORE_SOURCE="$PWD/work/core-cache/macos-arm64"
cargo run --manifest-path desktop/Cargo.toml -p rominabox-engine --bin rominabox-cli -- places
```

Check `result.coreCache`. For a Windows export on a Mac we use the sibling folder `windows-x86_64`. Keep the target directory names even when building only one core. This variable selects the cache for all consoles, including downloads and updates for other cores. Use `unset ROMINABOX_CORE_SOURCE` to return to the normal cache. For a single CLI export you can instead set `coreCache` in the request to the absolute path of the target directory.

### For an installed builder

With the variable unset, run the [installed CLI](../README.md#command-line) with `places` to see the normal cache directory for this computer. The standard installation uses these roots, with one folder per export target.

| Builder computer | Cache root |
| --- | --- |
| macOS | `~/Library/Application Support/com.rominabox.desktop/core-cache` |
| Windows | `%LOCALAPPDATA%\com.rominabox.desktop\core-cache` |

On a Mac you can install directly by adding `--cache` to the build command.

```sh
cache="$HOME/Library/Application Support/com.rominabox.desktop/core-cache"
uv run python scripts/build_pcee2.py --target macos-arm64 --cache "$cache/macos-arm64"
uv run python scripts/build_pcee2.py --target windows-x86_64 --cache "$cache/windows-x86_64"
```

To prepare an installed Windows builder, copy these two files from the same verified Windows build to the cache root on that computer. Keep the relative paths. For an Apple Silicon export from Windows also copy the corresponding macOS pair.

```text
windows-x86_64/cores/pcee2_libretro.dll
windows-x86_64/licenses/pcee2.txt
macos-arm64/cores/pcee2_libretro.dylib
macos-arm64/licenses/pcee2.txt
```

Check the DLL after copying it. Compare the SHA-256 with the one printed by the build. Do the same for the dylib when copying the Mac pair.

```powershell
$cache = Join-Path $env:LOCALAPPDATA 'com.rominabox.desktop\core-cache'
Get-FileHash (Join-Path $cache 'windows-x86_64\cores\pcee2_libretro.dll') -Algorithm SHA256
```

To update an installed game with a different build of PCEE2, replace both cached files and use the core update command. We compare the prepared core with the installed one and skip the replacement when the bytes match. Updating the player alone keeps the existing core and its notices. To return to the pinned release, move the local pair out of the cache.

## Verify the build

Before installation we check the architecture, required libretro exports, system imports and, on macOS, the embedded Metal library. The final output includes the core's SHA-256 digest. Different compiler or SDK versions can produce different bytes.

To test the toolchains with small libraries, run `uv run python scripts/test_pcee2_build.py`. After a build, check the source tree, dependency revisions, notices and installed binary offline with the following command. Substitute `macos-arm64` for both occurrences of `windows-x86_64` to test that target instead.

```sh
uv run python scripts/test_pcee2_build.py --target windows-x86_64 \
  --source work/pcee2/source --libraries work/pcee2/libraries \
  --cache work/core-cache/windows-x86_64
```

These checks do not load a core or test gameplay.

## Prepare a release

Build and verify both targets first. From the repository root, run

```sh
uv run python scripts/pack_pcee2.py --pin
uv run python scripts/pack_pcee2.py --check
```

The first command writes two archives under `work/core-releases` and updates `desktop/patched-cores.json`. The second checks both archives against that file. Commit the pin before building the builder. Keep the corresponding source and notices with the release.

For an offline check, set `ROMINABOX_CORE_ARCHIVES` to the absolute path of `work/core-releases` and export with an empty target cache. The builder checks the same filenames and digests as for a download. Unset the variable to use GitHub again.

Publish both archives as assets of the tag printed by `--check` before shipping a builder that uses the pin. Create the release at the commit with the pin, with the latest-release flag off. The download URLs have the form `releases/download/<tag>/pcee2-<target>.zip`. A changed binary or licence needs a new pin and release. The release workflow checks both downloads before publishing installers.

## Source and notices

We apply the patches in [scripts/pcee2](../scripts/pcee2/) to a [pinned PCEE2 revision](https://github.com/WizzardSK/pcee2-libretro/tree/2724c75bbb64f495753d163339048d716c07a8d2). The build uses the patched tree directly. Git HEAD still identifies the upstream base. The licence file lists the base, integration revision and exact resulting Git tree, followed by the GPL, upstream third-party notices and the notices for the linked dependencies.

When updating PCEE2, regenerate the patches with `git diff --full-index -U0` between the base and integration revisions. Use `common` and `pcsx2` for `graphics.patch`, the libretro adapter for `frontend.patch`, and the tests, README and changelog for `verification.patch`. Update `BASE`, `INTEGRATION` and `TREE` in [build_pcee2.py](../scripts/build_pcee2.py). Use `git rev-parse 'HEAD^{tree}'` in the clean integration checkout for the tree ID. Check the [dependency pins and notices](../scripts/pcee2/dependencies.py) against the new upstream dependency versions. Regenerate the patch index with `uv run python scripts/pcee2/patch_groups.py work/pcee2/source/3rdparty/pcsx2_patches/patches`. Rebuild both targets in a new directory before distributing binaries with their matching sources and notices.
