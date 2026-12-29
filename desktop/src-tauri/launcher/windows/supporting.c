/* Only the outer launcher may install or remove immutable game files. We
 * derive both destinations from the program, never from a player request. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>
#include <string.h>
#include "supporting.h"
#include "content_index.h"
#include "content_dialog.h"
#include "unpack.h"
#include "../launch.h"
#include "rominabox_launch.h"

static ContentIndex index_data;
static wchar_t *beside, *installed, *choice, *parent;
static char marker[128];
static char selected[LAUNCH_PATH_CAP];

static wchar_t *wide(const char *text) {
    int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, NULL, 0);
    wchar_t *buffer = length > 0 ? calloc(length, sizeof *buffer) : NULL;
    if (!buffer || !MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, buffer, length))
        rominabox_launch_refuse("We couldn't read the name of a game file.");
    return buffer;
}

static wchar_t *suffix(const wchar_t *path, const wchar_t *ending) {
    size_t n = wcslen(path) + wcslen(ending) + 1;
    wchar_t *out = calloc(n, sizeof *out);
    if (!out)
        rominabox_launch_die("out of memory");
    swprintf(out, n, L"%ls%ls", path, ending);
    return out;
}

/* Check parents individually. In particular, never enter a directory through
 * a junction to find out what to grant to the AppContainer. */
static int directory(const wchar_t *path, int create) {
    DWORD attr = GetFileAttributesW(path);
    if (create && attr == INVALID_FILE_ATTRIBUTES && GetLastError() == ERROR_FILE_NOT_FOUND) {
        if (!CreateDirectoryW(path, NULL) && GetLastError() != ERROR_ALREADY_EXISTS)
            return 0;
        attr = GetFileAttributesW(path);
    }
    return attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY) &&
           !(attr & FILE_ATTRIBUTE_REPARSE_POINT);
}

static int parents(wchar_t *path, size_t start, int create) {
    for (wchar_t *p = path + start; *p; ++p) {
        int ok;
        if (*p != L'\\')
            continue;
        *p = 0;
        ok = directory(path, create);
        *p = L'\\';
        if (!ok)
            return 0;
    }
    return 1;
}

static int absent(const wchar_t *path) {
    if (GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES)
        return 0;
    return GetLastError() == ERROR_PATH_NOT_FOUND || GetLastError() == ERROR_FILE_NOT_FOUND;
}

static int regular(const wchar_t *path) {
    DWORD attr = GetFileAttributesW(path);
    return attr != INVALID_FILE_ATTRIBUTES && !(attr & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT));
}

/* An inherited permission on a hard link also applies at its other names.
 * Check links only when we are about to propagate new permissions. */
static int single_link(const wchar_t *path) {
    BY_HANDLE_FILE_INFORMATION info;
    HANDLE file = CreateFileW(path, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, NULL,
                              OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    int ok;
    if (file == INVALID_HANDLE_VALUE)
        return 0;
    ok = GetFileInformationByHandle(file, &info) && info.nNumberOfLinks == 1
        && !(info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY));
    CloseHandle(file);
    return ok;
}

/* Small metadata files only. */
static char *read_text(const wchar_t *path, DWORD limit) {
    HANDLE file;
    LARGE_INTEGER size;
    DWORD got;
    char *text = NULL;
    if (!regular(path))
        return NULL;
    file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return NULL;
    if (GetFileSizeEx(file, &size) && size.QuadPart > 0 && size.QuadPart <= limit) {
        text = calloc((size_t)size.QuadPart + 1, 1);
        if (text && (!ReadFile(file, text, size.LowPart, &got, NULL)
            || got != size.LowPart || memchr(text, 0, got))) {
            free(text);
            text = NULL;
        }
    }
    CloseHandle(file);
    return text;
}

static int write_new(const wchar_t *path, const char *text) {
    DWORD count = (DWORD)strlen(text), wrote;
    int ok;
    HANDLE file = CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return 0;
    ok = WriteFile(file, text, count, &wrote, NULL) && wrote == count && FlushFileBuffers(file);
    CloseHandle(file);
    if (!ok)
        DeleteFileW(path);
    return ok;
}

static int marked(const wchar_t *folder) {
    wchar_t *path;
    char *text;
    int ok;
    if (!directory(folder, 0))
        return 0;
    path = unpack_join(folder, ".rominabox");
    text = read_text(path, sizeof marker);
    ok = text && !strcmp(text, marker);
    free(text);
    free(path);
    return ok;
}

static int mark(const wchar_t *folder) {
    wchar_t *path = unpack_join(folder, ".rominabox");
    int ok = write_new(path, marker);
    free(path);
    return ok;
}

/* Count only ordinary files and reject extra folders. Otherwise an inherited
 * access entry could also expose files unrelated to this game. */
static int count_tree(const wchar_t *folder, size_t *count, unsigned depth) {
    WIN32_FIND_DATAW entry;
    wchar_t *pattern = unpack_join(folder, "*");
    HANDLE find = FindFirstFileW(pattern, &entry);
    size_t before = *count;
    int ok = 1;
    free(pattern);
    if (find == INVALID_HANDLE_VALUE)
        return 0;
    do {
        if (!wcscmp(entry.cFileName, L".") || !wcscmp(entry.cFileName, L".."))
            continue;
        if (entry.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) {
            ok = 0;
            break;
        }
        if (entry.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) {
            wchar_t *sub = suffix(folder, L"\\");
            wchar_t *path = suffix(sub, entry.cFileName);
            ok = depth < 128 && count_tree(path, count, depth + 1);
            free(path);
            free(sub);
            if (!ok)
                break;
        } else if (++*count > index_data.count + 1) {
            ok = 0;
            break;
        }
    } while (FindNextFileW(find, &entry));
    ok = ok && GetLastError() == ERROR_NO_MORE_FILES && *count > before;
    FindClose(find);
    return ok;
}

static int matches(const wchar_t *folder, int full) {
    size_t count = 0;
    uint64_t done = 0;
    if (!marked(folder) || !count_tree(folder, &count, 0) || count != index_data.count + 1)
        return 0;
    for (size_t i = 0; i < index_data.count; i++) {
        const GameFile *file = &index_data.files[i];
        wchar_t *path = unpack_join(folder, file->relative);
        WIN32_FILE_ATTRIBUTE_DATA attr;
        int ok = GetFileAttributesExW(path, GetFileExInfoStandard, &attr)
            && !(attr.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT))
            && (((uint64_t)attr.nFileSizeHigh << 32) | attr.nFileSizeLow) == file->size;
        /* Avoid opening every small image in a loose texture pack. */
        if (ok && (full || index_data.count < 128 || file->size >= (1u << 20)))
            ok = unpack_verify(path, file->size, full, full ? file->whole : file->ends,
                               full ? content_progress : NULL, done, index_data.bytes);
        done += file->size;
        free(path);
        if (!ok)
            return 0;
    }
    return 1;
}

int support_can_grant(const wchar_t *folder) {
    for (size_t i = 0; i <= index_data.count; ++i) {
        const char *name = i < index_data.count ? index_data.files[i].relative : ".rominabox";
        wchar_t *path = unpack_join(folder, name);
        int safe = parents(path, wcslen(folder) + 1, 0) && single_link(path);
        free(path);
        if (!safe)
            return 0;
    }
    return 1;
}

typedef enum { CHOICE_NONE, CHOICE_DECLINED, CHOICE_PORTABLE } SavedChoice;

static SavedChoice saved_choice(void) {
    char *text = read_text(choice, 16);
    SavedChoice value = CHOICE_NONE;
    if (text && !strcmp(text, "declined"))
        value = CHOICE_DECLINED;
    else if (text && !strcmp(text, "portable"))
        value = CHOICE_PORTABLE;
    free(text);
    return value;
}

static int remember_decline(void) {
    return parents(choice, wcslen(parent) + 1, 1)
        && (saved_choice() == CHOICE_DECLINED || write_new(choice, "declined"));
}

static void remove_parents(wchar_t *path, size_t start) {
    wchar_t *last;
    while ((last = wcsrchr(path, L'\\')) && last > path + start) {
        *last = 0;
        if (!RemoveDirectoryW(path))
            break;
    }
}

/* Remove only the exact files listed in this game. Leave unexpected entries,
 * parent directories shared with another game and the portable game alone. */
static int remove_verified(const wchar_t *folder) {
    wchar_t *path;
    int ok;
    if (!marked(folder))
        return 0;
    for (size_t i = 0; i < index_data.count; i++) {
        path = unpack_join(folder, index_data.files[i].relative);
        ok = parents(path, wcslen(folder) + 1, 0) && regular(path) && DeleteFileW(path);
        if (ok)
            remove_parents(path, wcslen(folder));
        free(path);
        if (!ok)
            return 0;
    }
    path = unpack_join(folder, ".rominabox");
    ok = DeleteFileW(path) && RemoveDirectoryW(folder);
    free(path);
    return ok;
}

typedef struct {
    uint64_t completed;
    int cancelled;
} Transfer;

static DWORD CALLBACK copy_progress(LARGE_INTEGER size, LARGE_INTEGER done, LARGE_INTEGER stream_size,
        LARGE_INTEGER stream_done, DWORD stream, DWORD reason, HANDLE source, HANDLE target, LPVOID context) {
    Transfer *transfer = context;
    (void)size; (void)stream_size; (void)stream_done; (void)stream; (void)reason; (void)source; (void)target;
    transfer->cancelled = !content_progress(transfer->completed + done.QuadPart, index_data.bytes);
    return transfer->cancelled ? PROGRESS_CANCEL : PROGRESS_CONTINUE;
}

/* A system shutdown can interrupt a copy in the middle of a file. Only
 * discard an unfinished prefix inside the marked staging folder when it
 * matches the original byte for byte. */
static int restart_prefix(const wchar_t *source, const wchar_t *target, uint64_t size) {
    HANDLE a, b;
    LARGE_INTEGER length;
    unsigned char first[16384], second[16384];
    int ok;
    if (!single_link(target))
        return 0;
    a = CreateFileW(source, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    b = CreateFileW(target, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    ok = a != INVALID_HANDLE_VALUE && b != INVALID_HANDLE_VALUE && GetFileSizeEx(b, &length)
        && (uint64_t)length.QuadPart < size;
    while (ok && length.QuadPart) {
        DWORD n = (uint64_t)length.QuadPart < sizeof first ? (DWORD)length.QuadPart : sizeof first;
        DWORD x, y;
        ok = ReadFile(a, first, n, &x, NULL) && x == n && ReadFile(b, second, n, &y, NULL) && y == n
            && !memcmp(first, second, n) && content_progress(size - length.QuadPart, size);
        length.QuadPart -= n;
    }
    if (a != INVALID_HANDLE_VALUE)
        CloseHandle(a);
    if (b != INVALID_HANDLE_VALUE)
        CloseHandle(b);
    return ok && DeleteFileW(target);
}

/* Across volumes keep the original until the entire copy has been verified.
 * A matching partial folder may contain verified files from an interrupted
 * copy. Never replace a file in a pre-existing directory. */
static int transfer_files(const wchar_t *source, const wchar_t *target, Transfer *progress) {
    wchar_t *partial = suffix(target, L".partial");
    ULARGE_INTEGER available;
    uint64_t needed = index_data.bytes;
    int ok = 0;
    if (CreateDirectoryW(partial, NULL)) {
        if (!mark(partial)) {
            RemoveDirectoryW(partial);
            goto end;
        }
    } else if (!marked(partial))
        goto end;
    for (size_t i = 0; i < index_data.count; i++) {
        const GameFile *file = &index_data.files[i];
        wchar_t *to = unpack_join(partial, file->relative);
        int safe = parents(to, wcslen(partial) + 1, 1);
        if (safe && !absent(to)) {
            safe = unpack_verify(to, file->size, 1, file->whole, content_progress,
                                 index_data.bytes - needed, index_data.bytes);
            if (safe)
                needed -= file->size;
            else {
                wchar_t *from = unpack_join(source, file->relative);
                safe = parents(from, wcslen(source) + 1, 0) && regular(from)
                    && restart_prefix(from, to, file->size);
                free(from);
            }
        }
        free(to);
        if (!safe)
            goto end;
    }
    if (!GetDiskFreeSpaceExW(partial, &available, NULL, NULL) || available.QuadPart < needed) {
        rominabox_launch_tell("There isn't enough free space to move the game files. The originals are still in place.");
        goto end;
    }
    for (size_t i = 0; i < index_data.count; i++) {
        const GameFile *file = &index_data.files[i];
        wchar_t *from = unpack_join(source, file->relative);
        wchar_t *to = unpack_join(partial, file->relative);
        int copied = parents(from, wcslen(source) + 1, 0) && regular(from)
            && parents(to, wcslen(partial) + 1, 0)
            && (!absent(to) || CopyFileExW(from, to, copy_progress, progress, NULL, COPY_FILE_FAIL_IF_EXISTS));
        free(from);
        free(to);
        if (!copied)
            goto end;
        progress->completed += file->size;
        if (!content_progress(progress->completed, index_data.bytes)) {
            progress->cancelled = 1;
            goto end;
        }
    }
    if (matches(partial, 1) && content_progress(index_data.bytes, index_data.bytes)
        && MoveFileExW(partial, target, MOVEFILE_WRITE_THROUGH)) {
        ok = 1;
        if (!matches(source, 0) || !remove_verified(source))
            rominabox_launch_tell("The copy is complete. Some original game files couldn't be removed.");
    }
end:
    free(partial);
    return ok;
}

static int move_game(const wchar_t *source, const wchar_t *target, int installing) {
    Transfer progress = {0};
    int ok;
    if (!absent(target) || !matches(source, 0))
        return 0;
    if (MoveFileExW(source, target, MOVEFILE_WRITE_THROUGH))
        return 1;
    if (GetLastError() != ERROR_NOT_SAME_DEVICE && GetLastError() != ERROR_ACCESS_DENIED
        && GetLastError() != ERROR_WRITE_PROTECT)
        return 0;
    content_progress_start(installing);
    ok = transfer_files(source, target, &progress);
    content_progress_end();
    return ok;
}

static void missing(void) {
    char message[1024];
    snprintf(message, sizeof message, "We couldn't find the matching game files. Put the original “%s” folder beside this program and try again.", index_data.name);
    rominabox_launch_refuse(message);
}

const char *support_prepare(const wchar_t *program, const char *resources, const char *local, const char *identity) {
    wchar_t *directory_path = wide(resources);
    wchar_t *path = unpack_join(directory_path, "Content.index");
    wchar_t *root, *game_dir, *last;
    const wchar_t *play;
    char *text;
    SavedChoice prior;
    int sibling_ok, installed_ok, ready;
    ContentAction action;
    free(directory_path);
    if (absent(path)) {
        free(path);
        return NULL;
    }
    text = read_text(path, 64 << 20);
    free(path);
    if (!text || !content_parse(&index_data, text, identity))
        rominabox_launch_refuse("We couldn't read the list of game files. Restore the original game and try again.");
    snprintf(marker, sizeof marker, "RIBCONTENT1\t%s\t%s", index_data.game, index_data.revision);

    directory_path = _wcsdup(program);
    last = directory_path ? wcsrchr(directory_path, L'\\') : NULL;
    if (!last)
        rominabox_launch_die("could not locate the game program");
    *last = 0;
    beside = unpack_join(directory_path, index_data.name);
    free(directory_path);
    parent = wide(local);
    root = unpack_join(parent, "ROM-in-a-Box/Content");
    game_dir = unpack_join(root, identity);
    installed = unpack_join(game_dir, index_data.revision);
    choice = suffix(installed, L".choice");
    free(root);
    free(game_dir);

    sibling_ok = matches(beside, 0);
    ready = parents(installed, wcslen(parent) + 1, 0);
    installed_ok = ready && matches(installed, 0);
    prior = ready ? saved_choice() : CHOICE_NONE;
    action = content_action(index_data.policy, sibling_ok, installed_ok,
                            prior == CHOICE_PORTABLE, prior == CHOICE_DECLINED);
    if (action == CONTENT_MISSING)
        missing();
    play = action == PLAY_INSTALLED ? installed : beside;
    if (action == ASK_INSTALL) {
        int answer = content_ask(index_data.bytes);
        if (answer == IDYES)
            action = INSTALL_NOW;
        else if (answer == IDNO && !remember_decline())
            rominabox_launch_tell("We couldn't save your choice. The game files will stay here.");
        else if (answer == -1)
            rominabox_launch_refuse("We couldn't open the installation question. Please try again.");
    }
    if (action == INSTALL_NOW && rominabox_launch_tells_person()) {
        if (parents(installed, wcslen(parent) + 1, 1) && move_game(beside, installed, 1))
            play = installed;
        else {
            if (index_data.policy == INSTALL_PROMPT)
                remember_decline();
            rominabox_launch_tell("The game files couldn't be moved. You can play with the Data folder here.");
        }
    }
    if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, play, -1, selected, sizeof selected, NULL, NULL))
        rominabox_launch_refuse("Move the game to a folder with a shorter name and try again.");
    if (play == installed)
        SetEnvironmentVariableW(L"" RIB_ENV_INSTALLED, L"1");
    return selected;
}

/* Save the preference before moving the folder so that we can leave the
 * installation intact if we cannot save it. On cancellation or failure
 * undo only the change we made for this move. */
static int make_portable(void) {
    SavedChoice prior = saved_choice();
    int reserved;
    if (prior == CHOICE_DECLINED && !DeleteFileW(choice))
        return 0;
    reserved = prior != CHOICE_PORTABLE && write_new(choice, "portable");
    if ((prior == CHOICE_PORTABLE || reserved) && (matches(beside, 0) || move_game(installed, beside, 0)))
        return 1;
    if (reserved && saved_choice() == CHOICE_PORTABLE)
        DeleteFileW(choice);
    if (prior == CHOICE_DECLINED)
        remember_decline();
    return 0;
}

void support_portable(void) {
    if (!installed || !parents(installed, wcslen(parent) + 1, 0))
        return;
    if (!make_portable())
        rominabox_launch_tell("We couldn't make this game portable. Check that you can write beside the program and that the Data folder name is free.");
    else
        rominabox_launch_tell("The game is portable. Keep the Data folder beside the program when you move it.");
}

void support_uninstall(void) {
    if (!installed || !parents(installed, wcslen(parent) + 1, 0))
        return;
    if (!absent(installed) && (!matches(installed, 1) || !remove_verified(installed)))
        rominabox_launch_tell("Some installed game files didn't match or couldn't be removed. We left them in place.");
    if (saved_choice() != CHOICE_NONE)
        DeleteFileW(choice);
}
