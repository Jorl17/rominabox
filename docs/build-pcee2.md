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

We also write `licenses/pcee2.txt` under the same target directory. Keep both files together. To use a different cache, pass its target directory with `--cache`. For a local export set `ROMINABOX_CORE_SOURCE` to the directory containing `cores/` and `licenses/` for the chosen target.

The core includes the game database, fonts, shaders and [PCSX2 patches](https://github.com/PCSX2/pcsx2_patches) pinned by the source submodule. On macOS we compile and embed the Metal shader library. On Windows we use MinGW with static runtime libraries and OpenGL support. No BIOS, game files or texture packs belong in the core cache.

## Verify the build

Before installation we check the architecture, required libretro exports, system imports and, on macOS, the embedded Metal library. The final output includes the core's SHA-256 digest. Different compiler or SDK versions can produce different bytes.

To test the toolchains with small libraries, run `uv run python scripts/test_pcee2_build.py`. After a build, check the source tree, dependency revisions, notices and installed binary offline with the following command. Substitute `macos-arm64` for both occurrences of `windows-x86_64` to test that target instead.

```sh
uv run python scripts/test_pcee2_build.py --target windows-x86_64 \
  --source work/pcee2/source --libraries work/pcee2/libraries \
  --cache work/core-cache/windows-x86_64
```

These checks do not load a core or test gameplay.

## Source and notices

We apply the patches in [scripts/pcee2](../scripts/pcee2/) to a [pinned PCEE2 revision](https://github.com/WizzardSK/pcee2-libretro/tree/2724c75bbb64f495753d163339048d716c07a8d2). The build uses the patched tree directly. Git HEAD still identifies the upstream base. The licence file lists the base, integration revision and exact resulting Git tree, followed by the GPL, upstream third-party notices and the notices for the linked dependencies.

When updating PCEE2, regenerate the patches with `git diff --full-index -U0` between the base and integration revisions. Use `common` and `pcsx2` for `graphics.patch`, the libretro adapter for `frontend.patch`, and the tests, README and changelog for `verification.patch`. Update `BASE`, `INTEGRATION` and `TREE` in [build_pcee2.py](../scripts/build_pcee2.py). Use `git rev-parse 'HEAD^{tree}'` in the clean integration checkout for the tree ID. Check the [dependency pins and notices](../scripts/pcee2/dependencies.py) against the new upstream dependency versions. Rebuild both targets in a new directory before distributing binaries with their matching sources and notices.
