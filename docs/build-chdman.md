# Building chdman for the builder

Use the [native build prerequisites](../README.md) for the builder platform.
We use CMake 3.21 or later, Ninja and a C++20 compiler from the Xcode
command line tools or MSYS2 UCRT64. To cross-compile for Windows x64 on
macOS, use MinGW-w64 as in the Windows build instructions.

To build and test just the converter for the current machine, run these
commands from the repository root.

```sh
uv run python scripts/build_chdman.py
uv run python scripts/test_chdman.py
```

For a different builder target, add the same `--target` to both commands.
Choose `macos-universal` for Intel and Apple Silicon, `macos-x86_64` or
`macos-arm64` for one processor, or `windows-x86_64` for Windows.
Pass a directory to both commands to replace the default
`work/authoring-tools/<target>`. To change the number of parallel compile
jobs, pass `--jobs N` to the build. The default is two.

On the first build we download the
[MAME 0.289 source archive](https://github.com/mamedev/mame/tree/mame0289)
to `work/downloads` and check its SHA-256 against the pin in
`scripts/build_chdman.py`. We compile only chdman and its dependencies in
`work/build-chdman`, with the codecs linked statically. We check the
architecture, linked libraries, notices and matching source archive in
`scripts/test_chdman.py`. On a compatible host we also convert, verify and
extract generated CD and DVD images and compare every byte.

## Distribution

With `scripts/build_builder.py` we compile chdman for the **builder**,
even when preparing games for another platform. We install the program
and `chdman-LICENSE.txt` in `authoring-tools/` beside `bin/`, under
`Contents/Resources/` on macOS and in the installation folder on Windows.
Both the app and the command line use this copy. No system installation
of chdman is necessary. We skip the converter with `--compile-only` and
keep it out of the player templates and exported games.

Distribute `work/build-chdman/chdman-0.289-<target>-source.zip` alongside
the corresponding builder release. It contains the source and headers
used for that target, the CMake recipe, rebuild instructions, upstream
credits and [licence texts](https://github.com/mamedev/mame/blob/mame0289/COPYING).
For a universal builder made with `--merge-universal`, include both
the `macos-arm64` and `macos-x86_64` source archives. We collect those
archives with the installers in the release workflow.

When updating the source pin, review the per-file licences and codec
notices and rebuild the converter for each platform.
