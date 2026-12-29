"""Static libraries for the PCEE2 core, in build order.

We use the source revisions from pcee2-libretro/scripts/deps.versions,
with the commit of each release tag. The MinGW build differs from the
upstream Windows recipe, which requires the Visual Studio librarian.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Dependency:
    name: str
    repository: str
    revision: str
    notices: tuple[str, ...]
    options: tuple[str, ...] = ()
    project: str = "."


# Use the macOS SDK for zlib and the Windows SDK headers from DirectX-Headers
# for MinGW. Only the Windows renderer uses shaderc.
ZLIB = Dependency(
    "zlib", "madler/zlib", "da607da739fa6047df13e66a2af6b8bec7c2a498", ("LICENSE",),
    ("ZLIB_BUILD_SHARED=OFF", "ZLIB_BUILD_STATIC=ON", "ZLIB_BUILD_TESTING=OFF", "ZLIB_BUILD_MINIZIP=OFF"),
)

COMMON = (
    Dependency(
        "libpng", "pnggroup/libpng", "3061454d980de7d53608f594194cfac722721d2a", ("LICENSE",),
        ("PNG_SHARED=OFF", "PNG_STATIC=ON", "PNG_TESTS=OFF", "PNG_TOOLS=OFF", "PNG_FRAMEWORK=OFF"),
    ),
    Dependency(
        "libjpeg-turbo", "libjpeg-turbo/libjpeg-turbo", "9217719d3a58633923b096af4c1d50d304768a64",
        ("LICENSE.md", "README.ijg"), ("ENABLE_SHARED=OFF", "ENABLE_STATIC=ON", "WITH_SIMD=OFF", "WITH_TURBOJPEG=OFF"),
    ),
    Dependency(
        "libwebp", "webmproject/libwebp", "4fa21912338357f89e4fd51cf2368325b59e9bd9", ("COPYING", "PATENTS"),
        tuple(f"WEBP_BUILD_{tool}=OFF" for tool in (
            "ANIM_UTILS", "CWEBP", "DWEBP", "GIF2WEBP", "IMG2WEBP", "VWEBP", "WEBPINFO", "WEBPMUX", "EXTRAS",
        )),
    ),
    Dependency(
        "lz4", "lz4/lz4", "ebb370ca83af193212df4dcbadcc5d87bc0de2f0", ("lib/LICENSE",),
        ("LZ4_BUILD_CLI=OFF", "LZ4_BUILD_LEGACY_LZ4C=OFF"), "build/cmake",
    ),
    Dependency(
        "zstd", "facebook/zstd", "f8745da6ff1ad1e7bab384bd1f9d742439278e99", ("LICENSE",),
        ("ZSTD_BUILD_SHARED=OFF", "ZSTD_BUILD_STATIC=ON", "ZSTD_BUILD_PROGRAMS=OFF", "ZSTD_BUILD_TESTS=OFF"),
        "build/cmake",
    ),
    Dependency(
        "sdl3", "libsdl-org/SDL", "8e37db5e797b6167f3a00d697d816a684bd259c7", ("LICENSE.txt",),
        ("SDL_SHARED=OFF", "SDL_STATIC=ON", "SDL_TESTS=OFF", "SDL_EXAMPLES=OFF"),
    ),
    Dependency(
        "freetype", "freetype/freetype", "0a0221a1347e2f1e07c395263540026e9a0aa7c7", ("docs/FTL.TXT",),
        ("FT_DISABLE_BZIP2=ON", "FT_DISABLE_BROTLI=ON", "FT_DISABLE_HARFBUZZ=ON"),
    ),
    Dependency(
        "plutovg", "sammycage/plutovg", "5695a711dd1cff1f01fa6542f3fe6a15de082c63", ("LICENSE",),
        ("PLUTOVG_BUILD_EXAMPLES=OFF",),
    ),
    Dependency(
        "plutosvg", "sammycage/plutosvg", "31f7d2675416cd777c8e86220b035364873b2a8b", ("LICENSE",),
        ("PLUTOSVG_ENABLE_FREETYPE=ON", "PLUTOSVG_BUILD_EXAMPLES=OFF"),
    ),
    Dependency(
        "rapidyaml", "biojppm/rapidyaml", "b56567b0bd24e9ce7beb08d6950a5732f62f6e74",
        ("LICENSE.txt", "ext/c4core/LICENSE.txt", "ext/c4core/src/c4/ext/debugbreak/COPYING",
         "ext/c4core/src/c4/ext/fast_float/LICENSE-MIT"),
    ),
)

DIRECTX = Dependency(
    "DirectX-Headers", "microsoft/DirectX-Headers", "dde59d560da2760fec612d6634124edc2a26b82f", ("LICENSE",),
    ("DXHEADERS_BUILD_TEST=OFF", "DXHEADERS_BUILD_GOOGLE_TEST=OFF", "DXHEADERS_INSTALL=ON"),
)
SHADERC = Dependency(
    "shaderc", "google/shaderc", "2c8cae778eec0283b44acbe7ed1a386865d78799", ("LICENSE",),
    ("SHADERC_SKIP_TESTS=ON", "SHADERC_SKIP_EXAMPLES=ON", "SHADERC_SKIP_COPYRIGHT_CHECK=ON"),
)
# SPIR-V versions from shaderc DEPS, glslang from PCEE2.
SHADER_LIBS = (
    Dependency("glslang", "KhronosGroup/glslang", "90afccfbd49dff0349d86a41762e9de24e1df811", ("LICENSE.txt",)),
    Dependency("spirv-headers", "KhronosGroup/SPIRV-Headers", "29981f65241605e08b0ede4cfeb999fe3b723c6a", ("LICENSE",)),
    Dependency("spirv-tools", "KhronosGroup/SPIRV-Tools", "b707790a898e44038547df54580022fc1cf89c3d", ("LICENSE",)),
)

LIBRARIES = {
    "macos-arm64": COMMON,
    "windows-x86_64": (ZLIB, *COMMON, DIRECTX, SHADERC),
}
