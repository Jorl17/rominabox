#ifndef _WIN32
#error "windows/portable_fs.c is the Windows file layer; the launcher recipe names each platform's"
#endif

#include "../portable_fs.h"
#include "portable_fs_windows.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>

#include <windows.h>
#include <winioctl.h>
#include <stddef.h>
#include <fcntl.h>
#include <io.h>
#include <stdint.h>

/* We open every file so that another process can read, write, replace or
 * remove it while it is open, as on POSIX. Windows' own fopen does not allow
 * the last two, so a player could not sign out in one game while another game
 * reads the accounts folder. */
#define SHARE_ALL (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
/* How long we wait for a virus scanner to close the files we move, and how
 * often we try again meanwhile. */
#define MOVE_WAIT_MS 15000
#define MOVE_PAUSE_MS 50
/* The path separator on Windows, where `/` is also accepted. */
const char fs_separator = '\\';

static void set_errno_from_windows(void) {
    switch (GetLastError()) {
    case ERROR_FILE_NOT_FOUND:
    case ERROR_PATH_NOT_FOUND:
    case ERROR_INVALID_DRIVE:
        errno = ENOENT;
        break;
    case ERROR_ACCESS_DENIED:
    case ERROR_SHARING_VIOLATION:
    case ERROR_LOCK_VIOLATION:
        errno = EACCES;
        break;
    case ERROR_ALREADY_EXISTS:
    case ERROR_FILE_EXISTS:
        errno = EEXIST;
        break;
    case ERROR_NOT_ENOUGH_MEMORY:
    case ERROR_OUTOFMEMORY:
        errno = ENOMEM;
        break;
    case ERROR_FILENAME_EXCED_RANGE:
        errno = ENAMETOOLONG;
        break;
    default:
        errno = EIO;
        break;
    }
}

/* The long form of a path, in which Windows allows more than MAX_PATH
 * characters. */
#define LONG_FORM L"\\\\?\\"
#define LONG_FORM_LENGTH 4

/* A UTF-8 path as UTF-16, or NULL with errno set. The caller frees it. We
 * write an absolute path with a drive letter in the long form, so that a
 * game's data deep in its sandbox, under a long user name and with a long
 * game file name, stays within reach. Windows takes a path in the long form
 * as it is, so we first let GetFullPathNameW resolve `.` and `..` and write
 * the separators as backslashes, as Windows does for any other path. */
static wchar_t *wide(const char *path) {
    int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    int drive = ((path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z')) && path[1] == ':'
        && (path[2] == '\\' || path[2] == '/');
    wchar_t *result;
    wchar_t *full;
    DWORD needed;
    if (length <= 0) {
        errno = EINVAL;
        return NULL;
    }
    result = malloc((size_t)length * sizeof *result);
    if (!result) {
        errno = ENOMEM;
        return NULL;
    }
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, result, length);
    if (!drive)
        return result;
    needed = GetFullPathNameW(result, 0, NULL, NULL);
    full = needed ? malloc((LONG_FORM_LENGTH + (size_t)needed) * sizeof *full) : NULL;
    if (!full) {
        free(result);
        errno = needed ? ENOMEM : EINVAL;
        return NULL;
    }
    memcpy(full, LONG_FORM, LONG_FORM_LENGTH * sizeof *full);
    GetFullPathNameW(result, needed, full + LONG_FORM_LENGTH, NULL);
    free(result);
    return full;
}

static char *narrow(const wchar_t *name) {
    int length = WideCharToMultiByte(CP_UTF8, 0, name, -1, NULL, 0, NULL, NULL);
    char *result;
    if (length <= 0) {
        errno = EINVAL;
        return NULL;
    }
    result = malloc((size_t)length);
    if (!result) {
        errno = ENOMEM;
        return NULL;
    }
    WideCharToMultiByte(CP_UTF8, 0, name, -1, result, length, NULL, NULL);
    return result;
}

/* The attributes, or INVALID_FILE_ATTRIBUTES when absent or unreadable. */
static DWORD attributes(const char *path) {
    wchar_t *name = wide(path);
    DWORD found;
    if (!name)
        return INVALID_FILE_ATTRIBUTES;
    found = GetFileAttributesW(name);
    free(name);
    return found;
}

int fs_is_absolute(const char *path) {
    const int letter = (path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z');
    return (letter && path[1] == ':' && (path[2] == '\\' || path[2] == '/'))
        || ((path[0] == '\\' || path[0] == '/') && (path[1] == '\\' || path[1] == '/'));
}

/* "." and "..", which are in every listing. With `hidden` we also skip any
 * name that starts with '.'. */
static int skipped(const wchar_t *name, int hidden) {
    if (name[0] != L'.')
        return 0;
    return hidden || name[1] == L'\0' || (name[1] == L'.' && name[2] == L'\0');
}

static int list_names(const char *directory, int hidden, fs_visit visit, void *context) {
    size_t length = strlen(directory);
    char *pattern = malloc(length + 3);
    wchar_t *wide_pattern;
    WIN32_FIND_DATAW entry;
    HANDLE search;
    int result = 0;
    if (!pattern) {
        errno = ENOMEM;
        return -1;
    }
    memcpy(pattern, directory, length);
    memcpy(pattern + length, "/*", 3);
    wide_pattern = wide(pattern);
    free(pattern);
    if (!wide_pattern)
        return -1;
    search = FindFirstFileW(wide_pattern, &entry);
    free(wide_pattern);
    if (search == INVALID_HANDLE_VALUE) {
        set_errno_from_windows();
        return -1;
    }
    do {
        char *name;
        if (skipped(entry.cFileName, hidden))
            continue;
        name = narrow(entry.cFileName);
        if (!name) {
            result = -1;
            break;
        }
        result = visit(name, context);
        free(name);
    } while (result == 0 && FindNextFileW(search, &entry));
    if (result == 0 && GetLastError() != ERROR_NO_MORE_FILES) {
        set_errno_from_windows();
        result = -1;
    }
    FindClose(search);
    return result;
}

int fs_list(const char *directory, fs_visit visit, void *context) {
    return list_names(directory, 1, visit, context);
}

int fs_list_all(const char *directory, fs_visit visit, void *context) {
    return list_names(directory, 0, visit, context);
}

int fs_is_directory(const char *path) {
    DWORD found = attributes(path);
    return found != INVALID_FILE_ATTRIBUTES && (found & FILE_ATTRIBUTE_DIRECTORY)
        && !(found & FILE_ATTRIBUTE_REPARSE_POINT);
}

int fs_is_file(const char *path) {
    DWORD found = attributes(path);
    return found != INVALID_FILE_ATTRIBUTES && !(found & FILE_ATTRIBUTE_DIRECTORY)
        && !(found & FILE_ATTRIBUTE_REPARSE_POINT);
}

int fs_exists(const char *path) {
    return attributes(path) != INVALID_FILE_ATTRIBUTES;
}

int fs_make_directory(const char *path) {
    wchar_t *name = wide(path);
    BOOL made;
    if (!name)
        return -1;
    made = CreateDirectoryW(name, NULL);
    if (!made && GetLastError() == ERROR_ALREADY_EXISTS) {
        free(name);
        if (fs_is_directory(path))
            return 0;
        /* Something with that name exists, which is the result of POSIX's
         * mkdir for any existing path. We report the same for a folder that
         * this process may not inspect, such as C:\Users above a sandboxed
         * game's own folder, instead of the access error. */
        errno = EEXIST;
        return -1;
    }
    if (!made)
        set_errno_from_windows();
    free(name);
    return made ? 0 : -1;
}

int fs_copy_new(const char *from, const char *to) {
    wchar_t *source = wide(from);
    wchar_t *target = wide(to);
    BOOL copied = FALSE;
    DWORD error = ERROR_NOT_ENOUGH_MEMORY;
    if (source && target) {
        copied = CopyFileExW(source, target, NULL, NULL, NULL, COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_COPY_SYMLINK);
        error = copied ? ERROR_SUCCESS : GetLastError();
    }
    free(source);
    free(target);
    if (copied || error == ERROR_FILE_EXISTS || error == ERROR_ALREADY_EXISTS)
        return 0;
    SetLastError(error);
    set_errno_from_windows();
    return -1;
}

/* Rename with POSIX semantics, replacing a file that another process has
 * open (Windows 10 1809 and later, on NTFS). 0 when that is not available
 * here, so that the caller can fall back. */
static BOOL replace_posix(const wchar_t *source, const wchar_t *target) {
    const size_t length = wcslen(target) * sizeof(wchar_t);
    FILE_RENAME_INFO *info = malloc(sizeof *info + length);
    HANDLE file;
    BOOL renamed = FALSE;
    if (!info)
        return FALSE;
    file = CreateFileW(source, DELETE | SYNCHRONIZE, SHARE_ALL, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        memset(info, 0, sizeof *info);
        info->Flags = FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;
        info->FileNameLength = (DWORD)length;
        memcpy(info->FileName, target, length + sizeof(wchar_t));
        renamed = SetFileInformationByHandle(file, FileRenameInfoEx, info, (DWORD)(sizeof *info + length));
        CloseHandle(file);
    }
    free(info);
    return renamed;
}

BOOL fs_move_when_free(const wchar_t *source, const wchar_t *target, DWORD flags) {
    DWORD waited = 0;
    for (;;) {
        DWORD error;
        if (((flags & MOVEFILE_REPLACE_EXISTING) && replace_posix(source, target))
            || MoveFileExW(source, target, flags))
            return TRUE;
        error = GetLastError();
        if ((error != ERROR_ACCESS_DENIED && error != ERROR_SHARING_VIOLATION) || waited >= MOVE_WAIT_MS)
            return FALSE;
        Sleep(MOVE_PAUSE_MS);
        waited += MOVE_PAUSE_MS;
    }
}

int fs_replace(const char *from, const char *to) {
    wchar_t *source = wide(from);
    wchar_t *target = source ? wide(to) : NULL;
    BOOL moved = FALSE;
    if (source && target) {
        moved = fs_move_when_free(source, target, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
        if (!moved)
            set_errno_from_windows();
    }
    free(source);
    free(target);
    return moved ? 0 : -1;
}

int fs_remove(const char *path) {
    wchar_t *name = wide(path);
    BOOL removed;
    if (!name)
        return -1;
    removed = DeleteFileW(name);
    if (!removed) {
        DWORD error = GetLastError();
        free(name);
        if (error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND)
            return 0;
        set_errno_from_windows();
        return -1;
    }
    free(name);
    return 0;
}

/* "r" or "w", with "b" for bytes: the modes this layer's callers use. */
FILE *fs_open(const char *path, const char *mode) {
    const int reading = mode[0] == 'r';
    int flags = (reading ? _O_RDONLY : _O_WRONLY) | (strchr(mode, 'b') ? _O_BINARY : _O_TEXT);
    wchar_t *name;
    HANDLE file;
    int descriptor;
    FILE *stream;
    if ((mode[0] != 'r' && mode[0] != 'w') || strchr(mode, '+')) {
        errno = EINVAL;
        return NULL;
    }
    name = wide(path);
    if (!name)
        return NULL;
    file = CreateFileW(name, reading ? GENERIC_READ : GENERIC_WRITE, SHARE_ALL, NULL,
                       reading ? OPEN_EXISTING : CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    free(name);
    if (file == INVALID_HANDLE_VALUE) {
        set_errno_from_windows();
        return NULL;
    }
    descriptor = _open_osfhandle((intptr_t)file, flags);
    if (descriptor < 0) {
        CloseHandle(file);
        return NULL;
    }
    stream = _fdopen(descriptor, mode);
    if (!stream)
        _close(descriptor);
    return stream;
}

int fs_make_private_directory(const char *path) {
    return fs_make_directory(path);
}

int fs_remove_directory(const char *path) {
    wchar_t *name = wide(path);
    BOOL removed;
    if (!name)
        return -1;
    removed = RemoveDirectoryW(name);
    free(name);
    if (!removed) {
        DWORD error = GetLastError();
        if (error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND)
            return 0;
        set_errno_from_windows();
        return -1;
    }
    return 0;
}

long long fs_modified(const char *path) {
    WIN32_FILE_ATTRIBUTE_DATA data;
    wchar_t *name = wide(path);
    ULARGE_INTEGER time;
    BOOL found;
    if (!name)
        return -1;
    found = GetFileAttributesExW(name, GetFileExInfoStandard, &data);
    free(name);
    if (!found)
        return -1;
    time.LowPart = data.ftLastWriteTime.dwLowDateTime;
    time.HighPart = data.ftLastWriteTime.dwHighDateTime;
    /* 100 ns steps since 1601, as seconds since 1970. */
    return (long long)(time.QuadPart / 10000000ULL) - 11644473600LL;
}

int fs_write_file(const char *path, const void *data, size_t size) {
    static LONG counter;
    size_t capacity = strlen(path) + 48;
    char *temporary;
    wchar_t *name;
    HANDLE file;
    DWORD wrote = 0;
    BOOL written;
    if (size > MAXDWORD) {
        errno = EFBIG;
        return -1;
    }
    temporary = malloc(capacity);
    if (!temporary) {
        errno = ENOMEM;
        return -1;
    }
    snprintf(temporary, capacity, "%s.%lu-%ld.rominabox-new", path,
             (unsigned long)GetCurrentProcessId(), (long)InterlockedIncrement(&counter));
    name = wide(temporary);
    if (!name) {
        free(temporary);
        return -1;
    }
    file = CreateFileW(name, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
    free(name);
    if (file == INVALID_HANDLE_VALUE) {
        set_errno_from_windows();
        free(temporary);
        return -1;
    }
    written = WriteFile(file, data, (DWORD)size, &wrote, NULL) && wrote == size
        && FlushFileBuffers(file);
    if (!written)
        set_errno_from_windows();
    CloseHandle(file);
    if (written && fs_replace(temporary, path) == 0) {
        free(temporary);
        return 0;
    }
    fs_remove(temporary);
    free(temporary);
    return -1;
}

static int lock_file(const char *path, fs_lock *lock, DWORD flags) {
    OVERLAPPED whole;
    wchar_t *name = wide(path);
    HANDLE file;
    if (!name)
        return -1;
    file = CreateFileW(name, GENERIC_READ | GENERIC_WRITE,
                       FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                       OPEN_ALWAYS, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    free(name);
    if (file == INVALID_HANDLE_VALUE) {
        set_errno_from_windows();
        return -1;
    }
    memset(&whole, 0, sizeof whole);
    if (!LockFileEx(file, LOCKFILE_EXCLUSIVE_LOCK | flags, 0, MAXDWORD, MAXDWORD, &whole)) {
        set_errno_from_windows();
        CloseHandle(file);
        return -1;
    }
    lock->handle = (long long)(intptr_t)file;
    return 0;
}

int fs_lock_acquire(const char *path, fs_lock *lock) {
    return lock_file(path, lock, 0);
}

int fs_lock_try(const char *path, fs_lock *lock) {
    return lock_file(path, lock, LOCKFILE_FAIL_IMMEDIATELY);
}

void fs_lock_release(fs_lock *lock) {
    OVERLAPPED whole;
    if (!lock->handle)
        return;
    memset(&whole, 0, sizeof whole);
    UnlockFileEx((HANDLE)(intptr_t)lock->handle, 0, MAXDWORD, MAXDWORD, &whole);
    CloseHandle((HANDLE)(intptr_t)lock->handle);
    lock->handle = 0;
}

/* The mount point form of REPARSE_DATA_BUFFER. Both names are byte
 * ranges in names. The kernel uses the NT path, Explorer the display path. */
typedef struct {
    DWORD tag;
    WORD length, reserved;
    WORD substitute, substitute_size, display, display_size;
    WCHAR names[(MAXIMUM_REPARSE_DATA_BUFFER_SIZE - 16) / sizeof(WCHAR)];
} Junction;

static DWORD junction_data(Junction *point, const wchar_t *target) {
    size_t count = wcslen(target);
    size_t bytes = count * sizeof(WCHAR);
    /* Junctions require a local volume. wide() normalized its absolute
     * path and prefixed it with \\?\; the NT namespace uses \??\. */
    if (count < 7 || wcsncmp(target, LONG_FORM, LONG_FORM_LENGTH) || target[5] != L':'
        || 2 * bytes + 2 * sizeof(WCHAR) > sizeof point->names)
        return 0;
    memset(point, 0, sizeof *point);
    point->tag = IO_REPARSE_TAG_MOUNT_POINT;
    point->substitute_size = (WORD)bytes;
    point->display = (WORD)(bytes + sizeof(WCHAR));
    point->display_size = (WORD)(bytes - LONG_FORM_LENGTH * sizeof(WCHAR));
    memcpy(point->names, target, bytes);
    point->names[1] = L'?';
    memcpy(point->names + count + 1, target + LONG_FORM_LENGTH, point->display_size);
    point->length = (WORD)(8 + point->display + point->display_size + sizeof(WCHAR));
    return point->length + 8;
}

static int directory_junction(const char *path, const char *target, int create) {
    Junction expected, actual;
    wchar_t *name = wide(path);
    wchar_t *source = wide(target);
    DWORD length = source ? junction_data(&expected, source) : 0;
    DWORD returned = 0;
    HANDLE handle;
    FILE_DISPOSITION_INFO remove = {TRUE};
    int result = -1;
    free(source);
    if (!name || !length) {
        free(name);
        errno = EINVAL;
        return -1;
    }
    if (create && !CreateDirectoryW(name, NULL)) {
        set_errno_from_windows();
        free(name);
        return -1;
    }
    /* Deny deletion while we check the entry and remove it through
     * the same handle. Never open its target. */
    handle = CreateFileW(name, DELETE | GENERIC_READ | (create ? GENERIC_WRITE : 0),
                         FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING,
                         FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (handle != INVALID_HANDLE_VALUE) {
        if (create) {
            if (DeviceIoControl(handle, FSCTL_SET_REPARSE_POINT, &expected, length, NULL, 0, &returned, NULL))
                result = 0;
            else
                SetFileInformationByHandle(handle, FileDispositionInfo, &remove, sizeof remove);
        } else if (DeviceIoControl(handle, FSCTL_GET_REPARSE_POINT, NULL, 0, &actual, sizeof actual, &returned, NULL)
                   && returned == length && !memcmp(&actual, &expected, length)
                   && SetFileInformationByHandle(handle, FileDispositionInfo, &remove, sizeof remove))
            result = 0;
        CloseHandle(handle);
    }
    free(name);
    if (result)
        errno = EACCES;
    return result;
}

int fs_link_directory(const char *path, const char *target) {
    return directory_junction(path, target, 1);
}

int fs_unlink_directory(const char *path, const char *target) {
    return directory_junction(path, target, 0);
}
