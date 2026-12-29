/* One launch per process. Stop after preparing the arguments for the
 * player and perform the requested menu action without opening a window. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>

#include "launch.h"
#include "content_dialog.h"
#include "supporting.h"
#include "unpack_dialog.h"
#include "rominabox_launch.h"

static const wchar_t *answer;
static int other_volume, full, cancel, copying;

void rominabox_launch_tell(const char *message) {
    fprintf(stderr, "%s\n", message);
}

int content_ask(uint64_t bytes) {
    printf("asked=%llu\n", (unsigned long long)bytes);
    if (!wcscmp(answer, L"yes"))
        return IDYES;
    if (!wcscmp(answer, L"no"))
        return IDNO;
    if (!wcscmp(answer, L"close"))
        return IDCANCEL;
    exit(2);
}

void content_progress_start(int installing) {
    copying = 1;
    printf("copy=%s\n", installing ? "install" : "portable");
}

int content_progress(uint64_t done, uint64_t total) {
    if (done > total)
        exit(3);
    if (copying && cancel && done) {
        puts("cancelled");
        return 0;
    }
    return 1;
}

void content_progress_end(void) {
    copying = 0;
    puts("end");
}

/* No unpacking in this test. We link unpack.c for its path and hash checks. */
UnpackDialog *unpack_dialog_open(const UnpackLook *look) { (void)look; exit(4); }
void unpack_dialog_progress(UnpackDialog *dialog, double done) { (void)dialog; (void)done; exit(4); }
void unpack_dialog_close(UnpackDialog *dialog) { (void)dialog; exit(4); }

/* Simulate a second volume on the first rename. Use Windows for the
 * copy, verification, final rename and removal, all in the test folder. */
typedef BOOL (WINAPI *Move)(LPCWSTR, LPCWSTR, DWORD);
typedef BOOL (WINAPI *Space)(LPCWSTR, PULARGE_INTEGER, PULARGE_INTEGER, PULARGE_INTEGER);
extern Move __real___imp_MoveFileExW;
extern Space __real___imp_GetDiskFreeSpaceExW;

static BOOL WINAPI move(LPCWSTR from, LPCWSTR to, DWORD flags) {
    if (other_volume) {
        other_volume = 0;
        SetLastError(ERROR_NOT_SAME_DEVICE);
        return FALSE;
    }
    return __real___imp_MoveFileExW(from, to, flags);
}

static BOOL WINAPI space(LPCWSTR path, PULARGE_INTEGER available, PULARGE_INTEGER total, PULARGE_INTEGER left) {
    BOOL ok = __real___imp_GetDiskFreeSpaceExW(path, available, total, left);
    if (ok && full && available)
        available->QuadPart = 0;
    return ok;
}

Move __wrap___imp_MoveFileExW = move;
Space __wrap___imp_GetDiskFreeSpaceExW = space;

int wmain(int argc, wchar_t **argv) {
    LaunchGame game;
    LaunchPlaces places = {0};
    Launch launch;
    char resources[LAUNCH_PATH_CAP], local[LAUNCH_PATH_CAP];
    wchar_t folder[LAUNCH_PATH_CAP], installed[8] = {0};
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    if (argc != 7 ||
        !WideCharToMultiByte(CP_UTF8, 0, argv[2], -1, resources, sizeof resources, NULL, NULL) ||
        !WideCharToMultiByte(CP_UTF8, 0, argv[3], -1, local, sizeof local, NULL, NULL))
        return 5;
    answer = argv[4];
    other_volume = wcscmp(argv[6], L"same") != 0;
    full = !wcscmp(argv[6], L"full");
    cancel = !wcscmp(argv[6], L"cancel");
    rominabox_read_game(resources, &game);
    SetEnvironmentVariableW(L"" RIB_ENV_INSTALLED, NULL);
    places.content_root = support_prepare(argv[1], resources, local, game.identity);
    if (places.content_root) {
        if (!MultiByteToWideChar(CP_UTF8, 0, places.content_root, -1, folder, LAUNCH_PATH_CAP))
            return 6;
        printf("grant=%d\n", support_can_grant(folder));
    }
    GetEnvironmentVariableW(L"" RIB_ENV_INSTALLED, installed, 8);
    printf("installed=%d\n", !wcscmp(installed, L"1"));
    places.resources = resources;
    places.user_data = local;
    places.core = "game-core.dll";
    /* Only the content move crosses volumes. The writable game data stays local. */
    {
        int pending = other_volume;
        other_volume = 0;
        rominabox_prepare_launch(&places, &launch);
        other_volume = pending;
    }
    if (launch.argument_count < 5)
        return 7;
    printf("disc=%s\n", launch.arguments[4]);
    if (!wcscmp(argv[5], L"portable"))
        support_portable();
    else if (!wcscmp(argv[5], L"uninstall"))
        support_uninstall();
    if (copying || other_volume)
        return 8;
    return 0;
}
