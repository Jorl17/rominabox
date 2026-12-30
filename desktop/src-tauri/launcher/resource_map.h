#ifndef ROMINABOX_RESOURCE_MAP_H
#define ROMINABOX_RESOURCE_MAP_H
#include "portable_fs.h"

/* One mapped resource tree per game. Keep the lock from before any
 * relocation through player exit. An empty directory selects maintenance
 * only, including a new export that no longer uses mapped resources.
 * Return 0 on success, 1 for a busy game and -1 for an unsafe or failed
 * operation. No files are needed for games that never used a mapping. */
int rib_resource_begin(const char *data, const char *directory, fs_lock *lock);

/* Validate the two paths before exposing a read-only view or creating a
 * native link. Each output buffer holds LAUNCH_PATH_CAP bytes. */
int rib_resource_uses_vfs(const char *directory);
int rib_resource_paths(const char *data, const char *directory, const char *content, char *link, char *target);

/* After locating the game files, use only a declared mapping. Never
 * take a target path from the launch plan. */
int rib_resource_attach(const char *data, const char *directory, const char *content, const fs_lock *lock);

/* Reconcile while still locked, before moving game files or uninstalling.
 * Release the lock with fs_lock_release when maintenance is finished. */
int rib_resource_clear(const char *data, const fs_lock *lock);
#endif
