# Compile the disc utility and the libraries it uses from the same
# unmodified source tree. No emulator, video or audio drivers.
cmake_minimum_required(VERSION 3.21)
project(chdman LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_C_STANDARD 11)
set(src "${MAME_SOURCE}/src")
set(deps "${MAME_SOURCE}/3rdparty")
set(flac "${deps}/flac/src/libFLAC")

file(GLOB flac_intrinsics "${flac}/*_intrin_*.c")
add_library(flac STATIC ${flac_intrinsics})
foreach(unit bitmath bitreader bitwriter cpu crc fixed float format lpc md5
             memory stream_decoder stream_encoder stream_encoder_framing window)
    target_sources(flac PRIVATE "${flac}/${unit}.c")
endforeach()
target_include_directories(flac PRIVATE "${flac}/include" PUBLIC "${deps}/flac/include")
target_compile_definitions(flac PUBLIC FLAC__NO_DLL PRIVATE
    HAVE_CONFIG_H ENABLE_64_BIT_WORDS=1 OGG_FOUND=0 FLAC__HAS_OGG=0 HAVE_LROUND=1
    HAVE_INTTYPES_H HAVE_STDBOOL_H HAVE_STDINT_H HAVE_STDIO_H HAVE_STDLIB_H HAVE_STRING_H
    _FILE_OFFSET_BITS=64 _LARGEFILE_SOURCE CPU_IS_BIG_ENDIAN=0 CPU_IS_LITTLE_ENDIAN=1
    WORDS_BIGENDIAN=0 HAVE_FSEEKO)

file(GLOB zstd_sources "${deps}/zstd/lib/common/*.c" "${deps}/zstd/lib/compress/*.c"
                      "${deps}/zstd/lib/decompress/*.c")
add_library(codecs STATIC ${zstd_sources} "${deps}/utf8proc/utf8proc.c")
foreach(unit adler32 compress crc32 deflate inffast inflate infback inftrees trees uncompr zutil)
    target_sources(codecs PRIVATE "${deps}/zlib/${unit}.c")
endforeach()
foreach(unit CpuArch LzFind LzFindOpt LzmaDec LzmaEnc)
    target_sources(codecs PRIVATE "${deps}/lzma/C/${unit}.c")
endforeach()
target_include_directories(codecs PUBLIC "${deps}/zstd/lib" "${deps}/zlib" "${deps}/utf8proc")
target_compile_definitions(codecs PUBLIC UTF8PROC_STATIC Z7_ST PRIVATE ZSTD_DISABLE_ASM)

file(CONFIGURE OUTPUT version.cpp CONTENT "extern const char build_version[] = \"@MAME_VERSION@\";\n")
add_executable(chdman "${src}/tools/chdman.cpp" "${CMAKE_CURRENT_BINARY_DIR}/version.cpp"
    "${src}/osd/osdcore.cpp" "${src}/osd/osdsync.cpp" "${src}/osd/strconv.cpp")
foreach(unit avhuff aviio bitmap cdrom chd chdcodec corefile corestr flac hashing
             huffman ioprocs md5 palette path strformat unicode vbiparse vecstream)
    target_sources(chdman PRIVATE "${src}/lib/util/${unit}.cpp")
endforeach()
target_include_directories(chdman PRIVATE "${src}/lib" "${src}/lib/util" "${src}/osd" "${deps}")
target_compile_definitions(chdman PRIVATE LSB_FIRST PTR64)
target_link_libraries(chdman PRIVATE codecs flac)

if(APPLE)
    set(file_prefix posix)
    target_sources(chdman PRIVATE "${src}/osd/modules/lib/osdlib_macosx.cpp")
    target_compile_definitions(chdman PRIVATE CRLF=2 SDLMAME_MACOSX SDLMAME_DARWIN)
    target_compile_definitions(flac PRIVATE FLAC__SYS_DARWIN)
    target_link_libraries(chdman PRIVATE "-framework Carbon")
    target_link_options(chdman PRIVATE -Wl,-dead_strip)
elseif(MINGW)
    set(file_prefix win)
    target_sources(chdman PRIVATE "${src}/lib/util/timeconv.cpp" "${src}/osd/modules/lib/osdlib_win32.cpp"
        "${src}/osd/windows/winutf8.cpp" "${src}/osd/windows/winutil.cpp")
    target_include_directories(chdman PRIVATE "${src}/osd/windows")
    target_compile_definitions(chdman PRIVATE CRLF=3 OSD_WINDOWS X64_WINDOWS_ABI UNICODE _UNICODE)
    target_sources(flac PRIVATE "${deps}/flac/src/share/win_utf8_io/win_utf8_io.c")
    target_link_libraries(chdman PRIVATE winmm shlwapi ws2_32 psapi iphlpapi userenv)
    # With GCC at -Os, keep separate constructors because the shared
    # string constructor (C4) can be absent from static libstdc++.
    target_compile_options(chdman PRIVATE -fno-declone-ctor-dtor)
    target_link_options(chdman PRIVATE -static -s)
else()
    message(FATAL_ERROR "Build chdman on macOS or with MinGW-w64.")
endif()
foreach(unit dir file ptty socket)
    target_sources(chdman PRIVATE "${src}/osd/modules/file/${file_prefix}${unit}.cpp")
endforeach()
