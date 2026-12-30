#include "launch_resources.h"
#include "resource_map.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static fs_lock active;
static char folder[LAUNCH_PATH_CAP];
static int attached;

void launch_resources_finish(void) {
    if (attached && rib_resource_clear(folder, &active))
        fprintf(stderr, ROMINABOX_NAME ": could not release the game resources\n");
    fs_lock_release(&active);
    attached = 0;
}

void launch_resources_detach(void) {
    if (attached && rib_resource_clear(folder, &active))
        rominabox_launch_refuse("We couldn’t release the HD textures. The game files haven’t moved.");
    attached = 0;
}

int launch_resources_begin(const LaunchGame *game, const char *user_data) {
    char *cursor;
    int status;
    if (!game->sandbox || !user_data ||
        rominabox_game_folder_to_forget(game, user_data, folder, sizeof folder)) {
        if (*game->resource)
            rominabox_launch_die("The game has no private folder for its HD textures.");
        return 0;
    }
    /* Only the sandbox's own Games/<identity> may contain a link. */
    if (strcmp(strrchr(folder, fs_separator) + 1, game->identity)) {
        if (*game->resource)
            rominabox_launch_die("The game files belong to another game.");
        return 0;
    }
    for (cursor = folder + strlen(user_data) + 1; ; cursor++) {
        char saved = *cursor;
        if (saved && saved != fs_separator)
            continue;
        *cursor = 0;
        if (!fs_is_directory(folder)) {
            if (!*game->resource && !fs_exists(folder))
                return 0;
            if (fs_make_directory(folder))
                rominabox_launch_die("We couldn’t open this game’s data folder.");
        }
        *cursor = saved;
        if (!saved)
            break;
    }
    status = rib_resource_begin(folder, game->resource, &active);
    if (status < 0)
        rominabox_launch_refuse("We couldn’t prepare this game’s HD textures. Check its data folder and try again.");
    return status;
}

void launch_resources_attach(const LaunchGame *game, const char *resources, const char *content) {
    char embedded[LAUNCH_PATH_CAP];
    if (!active.handle)
        return;
    if (atexit(launch_resources_finish) != 0)
        rominabox_launch_die("We couldn’t register cleanup for the HD textures.");
    if (rib_resource_uses_vfs(game->resource))
        return;
    if (!content) {
        rominabox_launch_join(embedded, sizeof embedded, resources, "content");
        content = embedded;
    }
    if (rib_resource_attach(folder, game->resource, content, &active))
        rominabox_launch_refuse("We couldn’t open this game’s HD textures. Check that the game files are complete.");
    attached = *game->resource != 0;
}

void launch_resources_view(const char *directory, const char *data, const LaunchPlaces *places,
                           char *path, char *source) {
    char embedded[LAUNCH_PATH_CAP];
    const char *content = places->content_root;
    *path = *source = 0;
    if (!rib_resource_uses_vfs(directory))
        return;
    if (!content) {
        rominabox_launch_join(embedded, sizeof embedded, places->resources, "content");
        content = embedded;
    }
    if (rib_resource_paths(data, directory, content, path, source))
        rominabox_launch_refuse("We couldn’t open this game’s HD textures. Check that the game files are complete.");
}
