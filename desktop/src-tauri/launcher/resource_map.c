#include "resource_map.h"
#include "launch.h"

#include <errno.h>
#include <string.h>

typedef struct {
    const char *source;
    const char *directory;
    enum { Native, NativeCreatesDirectory, Vfs } access;
    const char *root;
} Resource;

#define RIB_SHIPPED_FILES(name, app, data) static const char root_##name[] = data;
#define RIB_PLAYER_FOLDER(name, data) static const char root_##name[] = data;
#include "launch_contract.inc"

static const Resource resources[] = {
#define RIB_RESOURCE(name, source, directory, access, root) {source, directory, access, root_##root},
#include "launch_contract.inc"
};

#define CAP LAUNCH_PATH_CAP
#define RECORD ".rib-resource"
#define LOCK ".rib-resource.lock"
#define VERSION "ROM-in-a-Box resource 1\n"

static const Resource *lookup(const char *directory) {
    size_t i;
    for (i = 0; i < sizeof resources / sizeof resources[0]; i++)
        if (!strcmp(resources[i].directory, directory))
            return &resources[i];
    return NULL;
}

/* Check each component below the trusted root before visiting its
 * children. Never create missing parents while removing an old mapping. */
static int location(char *path, const char *data, const Resource *resource, int create) {
    char parent[CAP], *cursor;
    if (!fs_is_directory(data) || fs_join(parent, CAP, data, resource->root) ||
        fs_join(path, CAP, parent, resource->directory))
        return -1;
    for (cursor = path + strlen(data) + 1; *cursor; ++cursor) {
        if (*cursor == fs_separator) {
            int ok;
            *cursor = 0;
            ok = create ? fs_make_directory(path) == 0 : fs_is_directory(path);
            if (!ok)
                return !create && !fs_exists(path) ? 1 : -1;
            *cursor = fs_separator;
        }
    }
    return 0;
}

int rib_resource_clear(const char *data, const fs_lock *lock) {
    char record[CAP], link[CAP], text[CAP + 256], *directory, *target;
    const Resource *resource;
    FILE *file;
    size_t length;
    int status;
    if (!lock->handle)
        return 0;
    if (!fs_is_directory(data) || fs_join(record, CAP, data, RECORD))
        return -1;
    if (!fs_exists(record))
        return 0;
    if (!fs_is_file(record) || !(file = fs_open(record, "rb")))
        return -1;
    length = fread(text, 1, sizeof text, file);
    status = ferror(file);
    fclose(file);
    if (status || length >= sizeof text || length <= strlen(VERSION) ||
        memchr(text, 0, length) || memcmp(text, VERSION, strlen(VERSION)))
        return -1;
    text[length] = 0;
    directory = text + strlen(VERSION);
    target = strchr(directory, '\n');
    if (!target)
        return -1;
    *target++ = 0;
    resource = lookup(directory);
    if (!resource || !fs_is_absolute(target))
        return -1;
    status = location(link, data, resource, 0);
    if (status < 0 || (!status && fs_exists(link) && fs_unlink_directory(link, target)))
        return -1;
    return fs_remove(record);
}

int rib_resource_begin(const char *data, const char *directory, fs_lock *lock) {
    char path[CAP], record[CAP];
    lock->handle = 0;
    if ((*directory && !lookup(directory)) || fs_join(path, CAP, data, LOCK) || fs_join(record, CAP, data, RECORD))
        return -1;
    if (!*directory && !fs_exists(path) && !fs_exists(record))
        return 0;
    if (!fs_is_directory(data) || (fs_exists(path) && !fs_is_file(path)))
        return -1;
    if (fs_lock_try(path, lock))
        return errno == EAGAIN || errno == EACCES ? 1 : -1;
    if (rib_resource_clear(data, lock)) {
        fs_lock_release(lock);
        return -1;
    }
    return 0;
}

int rib_resource_uses_vfs(const char *directory) {
    const Resource *resource = lookup(directory);
    return resource && resource->access == Vfs;
}

static int prepare_paths(const char *data, const char *directory, const char *content,
                         char *link, char *target, int attaching) {
    const Resource *resource = lookup(directory);
    if (!resource || !fs_is_absolute(content) || !fs_is_directory(content) ||
        fs_join(target, CAP, content, resource->source) || !fs_is_directory(target) ||
        location(link, data, resource, 1))
        return -1;
    if (!fs_exists(link))
        return 0;
    /* A core may create its texture folder even with replacements off.
     * Only accept a real directory at that declared location. A single
     * rmdir refuses any contents, including files added during startup. */
    if (!attaching || resource->access != NativeCreatesDirectory || !fs_is_directory(link))
        return -1;
    return fs_remove_directory(link);
}

int rib_resource_paths(const char *data, const char *directory, const char *content, char *link, char *target) {
    return prepare_paths(data, directory, content, link, target, 0);
}

int rib_resource_attach(const char *data, const char *directory, const char *content, const fs_lock *lock) {
    char record[CAP], target[CAP], link[CAP], text[CAP + 256];
    int length;
    if (!*directory)
        return 0;
    if (!lock->handle || fs_join(record, CAP, data, RECORD) || fs_exists(record) ||
        prepare_paths(data, directory, content, link, target, 1))
        return -1;
    /* Write the record first so we can recover after a crash on either
     * side of link creation. We never follow the saved path. */
    length = snprintf(text, sizeof text, VERSION "%s\n%s", directory, target);
    if (length < 0 || (size_t)length >= sizeof text || fs_write_file(record, text, (size_t)length))
        return -1;
    if (fs_link_directory(link, target)) {
        fs_remove(record);
        return -1;
    }
    return 0;
}
