/* Exercise the public launch sequence against real per-game files. */
#include "shipped_settings.h"
#include "portable_fs.h"
#include "rominabox_launch.h"

#include <assert.h>
#include <string.h>

static int prompts;
static int accept(void) { prompts++; return 1; }
static int decline(void) { prompts++; return 0; }

#define WRITE(path, text) assert(fs_write_file(path, text, sizeof(text) - 1) == 0)
#define OPT "config/Test/Test.opt"
#define HIGH "scale = \"6\"\nregion = \"europe\"\n"
#define LOW "scale = \"1\"\nregion = \"europe\"\n"

int main(void) {
    char text[256] = {0};
    FILE *file;
    assert(!fs_make_directory("config"));
    assert(!fs_make_directory("config/Test"));
    WRITE(OPT, HIGH);
    quality_starting(".", ".");
    assert(!fs_exists(RIB_STARTUP_MARKER));
    WRITE("startup-quality.cfg", "library = \"Test\"\nscale = \"1\"\n");
    quality_starting(".", ".");
    assert(fs_is_file(RIB_STARTUP_MARKER));
    quality_finished(".");
    assert(!quality_retry(".", ".", accept));
    quality_starting(".", ".");
    WRITE(OPT, "scale = \"3\"\n");
    assert(!quality_retry(".", ".", accept));
    assert(prompts == 0);
    WRITE(OPT, HIGH);
    quality_starting(".", ".");
    assert(!quality_retry(".", ".", decline));
    assert(!quality_retry(".", ".", accept));
    assert(prompts == 1);
    quality_starting(".", ".");
    assert(quality_retry(".", ".", accept));
    file = fs_open(OPT, "rb");
    assert(file && fread(text, 1, sizeof text, file) == strlen(LOW));
    assert(!strcmp(text, LOW));
    fclose(file);
    quality_starting(".", ".");
    assert(!fs_exists(RIB_STARTUP_MARKER));
    assert(!quality_retry(".", ".", accept));
    assert(prompts == 2);
    assert(!fs_make_directory("config/ROM-in-a-Box"));
    assert(!fs_make_directory("system"));
    assert(!fs_make_directory("system/pcsx2"));
    assert(!fs_make_directory("system/pcsx2/inis"));
    WRITE("config/ROM-in-a-Box/ini.cfg", "EmuCore/EnableGameFixes = \"false\"\n");
    WRITE("system/pcsx2/inis/PCSX2.ini", "[EmuCore]\nEnableGameFixes = true\n[Other]\nEnableGameFixes = true\n");
    assert(!rominabox_apply_player_ini("."));
    file = fs_open("system/pcsx2/inis/PCSX2.ini", "rb");
    memset(text, 0, sizeof text);
    assert(file && fread(text, 1, sizeof text, file));
    assert(!strcmp(text, "[EmuCore]\nEnableGameFixes = false\n[Other]\nEnableGameFixes = true\n"));
    fclose(file);
    return 0;
}
