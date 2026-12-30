/* Exercise the same directory links and lifetime locks as a game, inside
 * a fresh directory supplied by test_game_data.py. */
#include "resource_map.h"
#include "launch.h"

#include <stdio.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #condition); return 1; \
} } while (0)
#define JOIN(path, base, tail) CHECK(!fs_join(path, sizeof path, base, tail))

static int has_sample(const char *dir) {
    char path[LAUNCH_PATH_CAP], bytes[7];
    FILE *in;
    int match;
    if (fs_join(path, sizeof path, dir, "sample.png") || !(in = fs_open(path, "rb")))
        return 0;
    match = fread(bytes, 1, sizeof bytes, in) == sizeof bytes && !memcmp(bytes, "texture", sizeof bytes);
    fclose(in);
    return match;
}

int main(int argc, char **argv) {
    const char *selected = "dc/textures";
    char data[LAUNCH_PATH_CAP], content[LAUNCH_PATH_CAP], source[LAUNCH_PATH_CAP], image[LAUNCH_PATH_CAP];
    char link[LAUNCH_PATH_CAP], moved[LAUNCH_PATH_CAP], relocated[LAUNCH_PATH_CAP], another[LAUNCH_PATH_CAP];
    char other[LAUNCH_PATH_CAP], parent[LAUNCH_PATH_CAP], foreign[LAUNCH_PATH_CAP];
    fs_lock owner = {0}, second = {0};
    CHECK(argc == 2 && fs_is_absolute(argv[1]));
    JOIN(data, argv[1], "private data");
    JOIN(content, argv[1], "Game Data");
    JOIN(source, content, "textures");
    JOIN(image, source, "sample.png");
    JOIN(link, data, "system/dc/textures");
    JOIN(parent, data, "system/dc");
    JOIN(other, data, "system/Mupen64plus/hires_texture");
    JOIN(moved, argv[1], "moved");
    JOIN(relocated, moved, "textures");
    JOIN(another, argv[1], "other");
    JOIN(foreign, another, "textures");
    CHECK(!fs_exists(data) && !fs_exists(content) && !fs_exists(moved) && !fs_exists(another));
    CHECK(!fs_make_directory(data) && !fs_make_directory(content) && !fs_make_directory(source));
    CHECK(!fs_make_directory(another));
    CHECK(!fs_write_file(image, "texture", 7));

    CHECK(rib_resource_begin(data, "../outside", &owner) < 0);
    CHECK(!rib_resource_begin(data, "", &owner) && !owner.handle);
    CHECK(!rib_resource_begin(data, selected, &owner));
    CHECK(!rib_resource_attach(data, selected, content, &owner));
    CHECK(has_sample(link));
    CHECK(rib_resource_begin(data, "", &second) == 1 && !second.handle);
    CHECK(rib_resource_begin(data, selected, &second) == 1 && has_sample(link));
    CHECK(!rib_resource_clear(data, &owner) && !fs_exists(link) && has_sample(source));
    CHECK(!rib_resource_attach(data, selected, content, &owner));
    /* Lose the lock as in an abrupt exit, with no cleanup callback. */
    fs_lock_release(&owner);
    CHECK(!fs_replace(content, moved));
    CHECK(!rib_resource_begin(data, selected, &owner) && !fs_exists(link));
    CHECK(!rib_resource_attach(data, selected, moved, &owner) && has_sample(link));
    fs_lock_release(&owner);
    /* A new plan may request a different directory or no pack at all. */
    CHECK(!rib_resource_begin(data, "Mupen64plus/hires_texture", &second) && !fs_exists(link));
    CHECK(!rib_resource_attach(data, "Mupen64plus/hires_texture", moved, &second) && has_sample(other));
    fs_lock_release(&second);
    CHECK(!rib_resource_begin(data, "", &owner) && !fs_exists(other) && has_sample(relocated));
    fs_lock_release(&owner);

    JOIN(other, data, "saves/User/Load/Textures");
    CHECK(!rib_resource_begin(data, "User/Load/Textures", &owner));
    CHECK(!rib_resource_attach(data, "User/Load/Textures", moved, &owner) && has_sample(other));
    CHECK(!rib_resource_clear(data, &owner) && !fs_exists(other));
    /* A game played without a pack creates its own texture directory.
     * Only the empty directory can give way to a pack on the next launch. */
    CHECK(!fs_link_directory(other, another));
    CHECK(rib_resource_attach(data, "User/Load/Textures", moved, &owner) < 0);
    CHECK(!fs_unlink_directory(other, another));
    CHECK(!fs_make_directory(other));
    JOIN(image, other, "sample.png");
    CHECK(!fs_write_file(image, "texture", 7));
    CHECK(rib_resource_attach(data, "User/Load/Textures", moved, &owner) < 0 && has_sample(other));
    CHECK(!fs_remove(image) && fs_is_directory(other));
    CHECK(!rib_resource_attach(data, "User/Load/Textures", moved, &owner) && has_sample(other));
    fs_lock_release(&owner);
    CHECK(!rib_resource_begin(data, selected, &owner) && !fs_exists(other) && has_sample(relocated));
    CHECK(!fs_make_directory(link));
    CHECK(rib_resource_attach(data, selected, moved, &owner) < 0 && fs_is_directory(link));
    CHECK(!fs_remove_directory(link));
    CHECK(!fs_link_directory(link, another));
    CHECK(rib_resource_attach(data, selected, moved, &owner) < 0 && fs_exists(link));
    CHECK(!fs_unlink_directory(link, another));
    CHECK(!fs_remove_directory(parent) && !fs_link_directory(parent, another));
    CHECK(rib_resource_attach(data, selected, moved, &owner) < 0 && !fs_exists(foreign));
    CHECK(!fs_unlink_directory(parent, another));
    CHECK(!fs_link_directory(foreign, relocated));
    CHECK(rib_resource_attach(data, selected, another, &owner) < 0);
    CHECK(!fs_unlink_directory(foreign, relocated));

    CHECK(!rib_resource_attach(data, selected, moved, &owner));
    CHECK(!fs_unlink_directory(link, relocated) && !fs_link_directory(link, another));
    CHECK(rib_resource_clear(data, &owner) < 0 && fs_exists(link));
    CHECK(!fs_unlink_directory(link, another));
    CHECK(!rib_resource_clear(data, &owner));
    fs_lock_release(&owner);
    CHECK(has_sample(relocated));
    puts("Game resources: concurrent launches, recovery, moves, pack changes and foreign paths passed.");
    return 0;
}
