#include "shipped_settings.h"

#include "portable_fs.h"
#include "../../../vendor/retroarch/rominabox_launch.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define OPTIONS_PATH_CAP 4096

typedef struct {
    char *key; /* NULL for a line that sets nothing */
    char *value;
    char *text;
} OptionLine;

typedef struct {
    OptionLine *lines;
    size_t count;
    size_t capacity;
    char *raw; /* the file as read; NULL when there is no file */
} OptionFile;

static char *copy_span(const char *start, size_t length) {
    char *copy = malloc(length + 1);
    if (!copy)
        return NULL;
    memcpy(copy, start, length);
    copy[length] = '\0';
    return copy;
}

static void line_free(OptionLine *line) {
    free(line->key);
    free(line->value);
    free(line->text);
}

static void options_free(OptionFile *file) {
    size_t index;
    for (index = 0; index < file->count; index++)
        line_free(&file->lines[index]);
    free(file->lines);
    free(file->raw);
    memset(file, 0, sizeof *file);
}

static int options_append(OptionFile *file, char *key, char *value, char *text) {
    if (file->count == file->capacity) {
        size_t capacity = file->capacity ? file->capacity * 2 : 32;
        OptionLine *lines = realloc(file->lines, capacity * sizeof *lines);
        if (!lines)
            return -1;
        file->lines = lines;
        file->capacity = capacity;
    }
    file->lines[file->count].key = key;
    file->lines[file->count].value = value;
    file->lines[file->count].text = text;
    file->count++;
    return 0;
}

static int is_blank(char c) {
    return c == ' ' || c == '\t';
}

/* key = "value", the form RetroArch uses. We keep a line in any other form
 * as text, and it sets nothing. */
static int parse_line(const char *start, const char *end, char **key, char **value) {
    const char *key_end;
    const char *value_start;
    const char *value_end;
    *key = NULL;
    *value = NULL;
    while (start < end && is_blank(*start))
        start++;
    if (start == end || *start == '#')
        return 0;
    key_end = start;
    while (key_end < end && !is_blank(*key_end) && *key_end != '=')
        key_end++;
    value_start = key_end;
    while (value_start < end && is_blank(*value_start))
        value_start++;
    if (key_end == start || value_start == end || *value_start != '=')
        return 0;
    value_start++;
    while (value_start < end && is_blank(*value_start))
        value_start++;
    if (value_start < end && *value_start == '"') {
        value_start++;
        value_end = memchr(value_start, '"', (size_t)(end - value_start));
        if (!value_end)
            value_end = end;
    } else {
        value_end = end;
        while (value_end > value_start && is_blank(value_end[-1]))
            value_end--;
    }
    *key = copy_span(start, (size_t)(key_end - start));
    *value = copy_span(value_start, (size_t)(value_end - value_start));
    if (*key && *value)
        return 0;
    free(*key);
    free(*value);
    *key = NULL;
    *value = NULL;
    return -1;
}

/* A missing file reads as an empty one. */
static int options_read(const char *path, OptionFile *file) {
    FILE *stream;
    long size;
    const char *cursor;
    memset(file, 0, sizeof *file);
    stream = fs_open(path, "rb");
    if (!stream)
        return errno == ENOENT ? 0 : -1;
    if (fseek(stream, 0, SEEK_END) != 0 || (size = ftell(stream)) < 0 || fseek(stream, 0, SEEK_SET) != 0) {
        fclose(stream);
        return -1;
    }
    file->raw = malloc((size_t)size + 1);
    if (!file->raw || fread(file->raw, 1, (size_t)size, stream) != (size_t)size) {
        fclose(stream);
        options_free(file);
        errno = EIO;
        return -1;
    }
    fclose(stream);
    file->raw[size] = '\0';
    for (cursor = file->raw; *cursor;) {
        const char *newline = strchr(cursor, '\n');
        const char *end = newline ? newline : cursor + strlen(cursor);
        char *key;
        char *value;
        char *text;
        if (end > cursor && end[-1] == '\r')
            end--;
        text = copy_span(cursor, (size_t)(end - cursor));
        if (!text || parse_line(cursor, end, &key, &value) != 0
            || options_append(file, key, value, text) != 0) {
            free(text);
            options_free(file);
            errno = ENOMEM;
            return -1;
        }
        if (!newline)
            break;
        cursor = newline + 1;
    }
    return 0;
}

static const char *options_get(const OptionFile *file, const char *key) {
    size_t index;
    for (index = 0; index < file->count; index++) {
        if (file->lines[index].key && strcmp(file->lines[index].key, key) == 0)
            return file->lines[index].value;
    }
    return NULL;
}

static int options_set(OptionFile *file, const char *key, const char *value) {
    size_t index;
    size_t length = strlen(key) + strlen(value) + sizeof " = \"\"";
    int found = 0;
    for (index = 0; index < file->count; index++) {
        OptionLine *line = &file->lines[index];
        char *text;
        char *copy;
        if (!line->key || strcmp(line->key, key) != 0)
            continue;
        text = malloc(length);
        copy = strdup(value);
        if (!text || !copy) {
            free(text);
            free(copy);
            return -1;
        }
        snprintf(text, length, "%s = \"%s\"", key, value);
        free(line->text);
        free(line->value);
        line->text = text;
        line->value = copy;
        found = 1;
    }
    if (!found) {
        char *text = malloc(length);
        char *key_copy = strdup(key);
        char *value_copy = strdup(value);
        if (!text || !key_copy || !value_copy
            || (snprintf(text, length, "%s = \"%s\"", key, value),
                options_append(file, key_copy, value_copy, text) != 0)) {
            free(text);
            free(key_copy);
            free(value_copy);
            return -1;
        }
    }
    return 0;
}

static void options_remove(OptionFile *file, const char *key) {
    size_t from;
    size_t to = 0;
    for (from = 0; from < file->count; from++) {
        OptionLine *line = &file->lines[from];
        if (line->key && strcmp(line->key, key) == 0) {
            line_free(line);
            continue;
        }
        file->lines[to++] = *line;
    }
    file->count = to;
}

static int options_write(const OptionFile *file, const char *path) {
    size_t length = 0;
    size_t index;
    char *text;
    char *cursor;
    int result;
    for (index = 0; index < file->count; index++)
        length += strlen(file->lines[index].text) + 1;
    text = malloc(length + 1);
    if (!text)
        return -1;
    cursor = text;
    for (index = 0; index < file->count; index++) {
        size_t line_length = strlen(file->lines[index].text);
        memcpy(cursor, file->lines[index].text, line_length);
        cursor += line_length;
        *cursor++ = '\n';
    }
    result = fs_write_file(path, text, length);
    free(text);
    return result;
}

static int make_directory(const char *path) {
    return fs_make_directory(path);
}

static int fail(const char *path, char *failed, size_t failed_cap) {
    int saved = errno;
    if (failed && failed_cap)
        snprintf(failed, failed_cap, "%s", path);
    errno = saved;
    return -1;
}

static int apply_file(
    const char *shipped_path,
    const char *game_root,
    const char *game_dir,
    const char *game_path,
    const char *applied_root,
    const char *applied_dir,
    const char *applied_path,
    char *failed,
    size_t failed_cap) {
    OptionFile shipped;
    OptionFile game;
    OptionFile applied;
    const char *where = shipped_path;
    int changed = 0;
    int result = -1;
    size_t index;
    memset(&game, 0, sizeof game);
    memset(&applied, 0, sizeof applied);
    /* No shipped file, so this export sets nothing here. Below we undo what
     * an earlier export applied. */
    if (options_read(shipped_path, &shipped) != 0)
        goto done;
    where = game_path;
    if (options_read(game_path, &game) != 0)
        goto done;
    where = applied_path;
    if (options_read(applied_path, &applied) != 0)
        goto done;

    /* For a game with no file of its own, we use the shipped one as it is. */
    if (!game.raw && shipped.raw) {
        where = game_dir;
        if (make_directory(game_root) != 0 || make_directory(game_dir) != 0)
            goto done;
        where = game_path;
        if (fs_write_file(game_path, shipped.raw, strlen(shipped.raw)) != 0)
            goto done;
    }
    else for (index = 0; index < shipped.count; index++) {
        const OptionLine *want = &shipped.lines[index];
        const char *have;
        const char *last;
        if (!want->key)
            continue;
        have = options_get(&game, want->key);
        last = options_get(&applied, want->key);
        if (have && strcmp(have, want->value) == 0)
            continue;
        /* Changed since we applied it at a launch, so the player chose it. */
        if (have && last && strcmp(have, last) != 0)
            continue;
        where = game_path;
        if (options_set(&game, want->key, want->value) != 0)
            goto done;
        changed = 1;
    }
    for (index = 0; index < applied.count; index++) {
        const OptionLine *old = &applied.lines[index];
        const char *have;
        if (!old->key || options_get(&shipped, old->key))
            continue;
        have = options_get(&game, old->key);
        if (have && strcmp(have, old->value) == 0) {
            options_remove(&game, old->key);
            changed = 1;
        }
    }

    if (changed) {
        where = game_dir;
        if (make_directory(game_root) != 0 || make_directory(game_dir) != 0)
            goto done;
        where = game_path;
        if (options_write(&game, game_path) != 0)
            goto done;
    }
    if (!shipped.raw) {
        where = applied_path;
        if (fs_remove(applied_path) != 0)
            goto done;
    } else if (!applied.raw || strcmp(applied.raw, shipped.raw) != 0) {
        where = applied_dir;
        if (make_directory(applied_root) != 0 || make_directory(applied_dir) != 0)
            goto done;
        where = applied_path;
        if (fs_write_file(applied_path, shipped.raw, strlen(shipped.raw)) != 0)
            goto done;
    }
    result = 0;
done:
    if (result != 0)
        fail(where, failed, failed_cap);
    {
        int saved = errno;
        options_free(&shipped);
        options_free(&game);
        options_free(&applied);
        errno = saved;
    }
    return result;
}

/* The three roots, and whether we visit in a walk only the files that this
 * export no longer ships. */
typedef struct {
    const char *shipped;
    const char *game;
    const char *applied;
    int unshipped_only;
    char *failed;
    size_t failed_cap;
    int recorded; /* `failed` holds the path that failed */
} Roots;

static int record(Roots *roots, const char *path) {
    roots->recorded = 1;
    return fail(path, roots->failed, roots->failed_cap);
}

/* One <core> directory under the walked root, and the root it is in. */
typedef struct {
    Roots *roots;
    const char *walked;
    char walked_dir[OPTIONS_PATH_CAP];
    char shipped_dir[OPTIONS_PATH_CAP];
    char game_dir[OPTIONS_PATH_CAP];
    char applied_dir[OPTIONS_PATH_CAP];
} CoreWalk;

static int apply_one(const char *name, void *context) {
    const CoreWalk *core = context;
    Roots *roots = core->roots;
    char walked_path[OPTIONS_PATH_CAP];
    char shipped_path[OPTIONS_PATH_CAP];
    char game_path[OPTIONS_PATH_CAP];
    char applied_path[OPTIONS_PATH_CAP];
    if (fs_join(walked_path, sizeof walked_path, core->walked_dir, name) != 0
        || fs_join(shipped_path, sizeof shipped_path, core->shipped_dir, name) != 0
        || fs_join(game_path, sizeof game_path, core->game_dir, name) != 0
        || fs_join(applied_path, sizeof applied_path, core->applied_dir, name) != 0)
        return record(roots, core->walked_dir);
    if (!fs_is_file(walked_path))
        return 0;
    if (roots->unshipped_only && fs_exists(shipped_path))
        return 0;
    if (apply_file(
            shipped_path, roots->game, core->game_dir, game_path,
            roots->applied, core->applied_dir, applied_path,
            roots->failed, roots->failed_cap) != 0) {
        roots->recorded = 1;
        return -1;
    }
    return 0;
}

static int apply_core(const char *name, void *context) {
    CoreWalk *core = context;
    Roots *roots = core->roots;
    if (fs_join(core->walked_dir, sizeof core->walked_dir, core->walked, name) != 0
        || fs_join(core->shipped_dir, sizeof core->shipped_dir, roots->shipped, name) != 0
        || fs_join(core->game_dir, sizeof core->game_dir, roots->game, name) != 0
        || fs_join(core->applied_dir, sizeof core->applied_dir, roots->applied, name) != 0)
        return record(roots, core->walked);
    if (!fs_is_directory(core->walked_dir))
        return 0;
    if (fs_list(core->walked_dir, apply_one, core) != 0)
        return roots->recorded ? -1 : record(roots, core->walked_dir);
    return 0;
}

/* Apply every <core>/<file> under `walked`. */
static int apply_tree(const char *walked, Roots *roots) {
    CoreWalk core;
    core.roots = roots;
    core.walked = walked;
    if (fs_list(walked, apply_core, &core) == 0)
        return 0;
    if (roots->recorded)
        return -1;
    /* There is nothing to apply from a root that does not exist. */
    if (errno == ENOENT && !fs_exists(walked))
        return 0;
    return record(roots, walked);
}

int rominabox_apply_shipped_settings(
    const char *shipped,
    const char *game,
    const char *applied,
    char *failed,
    size_t failed_cap) {
    Roots roots = {shipped, game, applied, 0, failed, failed_cap, 0};
    /* What this export ships, then what an earlier one applied and this one
     * no longer ships at all. */
    if (apply_tree(shipped, &roots) != 0)
        return -1;
    roots.unshipped_only = 1;
    return apply_tree(applied, &roots);
}

void quality_finished(const char *data) {
    char marker[OPTIONS_PATH_CAP];
    if (!fs_join(marker, sizeof marker, data, RIB_STARTUP_MARKER))
        fs_remove(marker);
}

/* Only the immutable recipe names the library and the affected keys. The
 * marker records their values, so another launch or edit invalidates it. */
static int startup_quality(const char *resources, const char *data, int (*ask)(void)) {
    char path[OPTIONS_PATH_CAP], marker[OPTIONS_PATH_CAP], relative[OPTIONS_PATH_CAP];
    OptionFile recipe = {0}, current = {0}, snapshot = {0};
    const char *lib;
    size_t i;
    int length, changed = 0, retry = 0;
    if (fs_join(marker, sizeof marker, data, RIB_STARTUP_MARKER))
        return 0;
    if (ask && (!fs_is_file(marker) || options_read(marker, &snapshot)))
        return 0;
    if (fs_remove(marker) || fs_join(path, sizeof path, resources, "startup-quality.cfg")
        || !fs_is_file(path) || options_read(path, &recipe))
        goto done;
    lib = options_get(&recipe, "library");
    if (!lib || !*lib || strpbrk(lib, "/\\:") || !strcmp(lib, ".") || !strcmp(lib, ".."))
        goto done;
    length = snprintf(relative, sizeof relative, "config/%s/%s.opt", lib, lib);
    if (length < 0 || (size_t)length >= sizeof relative ||
        fs_join(path, sizeof path, data, relative) || !fs_is_file(path) || options_read(path, &current))
        goto done;
    for (i = 0; i < recipe.count; ++i) {
        const OptionLine *entry = recipe.lines + i;
        const char *value, *previous;
        if (!entry->key)
            continue;
        value = !strcmp(entry->key, "library") ? lib : options_get(&current, entry->key);
        if (!value)
            value = "";
        if (ask) {
            previous = options_get(&snapshot, entry->key);
            if (!previous || strcmp(value, previous))
                goto done;
        } else if (options_set(&snapshot, entry->key, value))
            goto done;
        if (strcmp(value, entry->value)) {
            if (ask && options_set(&current, entry->key, entry->value))
                goto done;
            changed = 1;
        }
    }
    if (changed && !ask)
        options_write(&snapshot, marker);
    else if (changed && ask && ask())
        retry = !options_write(&current, path);
done:
    options_free(&recipe);
    options_free(&current);
    options_free(&snapshot);
    return retry;
}

void quality_starting(const char *resources, const char *data) {
    startup_quality(resources, data, NULL);
}

int quality_retry(const char *resources, const char *data, int (*ask)(void)) {
    return ask && startup_quality(resources, data, ask);
}

/* Only change keys already in the freshly shipped INI. A backup may contain
 * extra keys, invalid values or entries from another version of the core. */
int rominabox_apply_player_ini(const char *data) {
#define RIB_INI_FILE(name, path) static const char name[] = path;
#include "launch_contract.inc"
    OptionFile values = {0}, ini = {0};
    char path[OPTIONS_PATH_CAP], section[256] = "", key[512];
    int changed = 0, result = -1;
    size_t i;
    if (fs_join(path, sizeof path, data, PlayerIni))
        return -1;
    if (!fs_is_file(path))
        return 0;
    if (options_read(path, &values) || fs_join(path, sizeof path, data, CoreIni))
        goto done;
    if (!fs_is_file(path)) {
        result = 0;
        goto done;
    }
    if (options_read(path, &ini))
        goto done;
    for (i = 0; i < ini.count; ++i) {
        OptionLine *line = ini.lines + i;
        const char *value;
        int n;
        char *replacement;
        if (line->text[0] == '[') {
            section[0] = '\0';
            sscanf(line->text, "[%255[^]]", section);
            continue;
        }
        if (!line->key || !section[0])
            continue;
        n = snprintf(key, sizeof key, "%s/%s", section, line->key);
        if (n < 0 || (size_t)n >= sizeof key)
            continue;
        value = options_get(&values, key);
        if (!value || !strcmp(value, line->value) ||
            (strcmp(value, "true") && strcmp(value, "false")) ||
            (strcmp(line->value, "true") && strcmp(line->value, "false")))
            continue;
        n = (int)strlen(line->key) + 10;
        replacement = malloc(n);
        if (!replacement)
            goto done;
        snprintf(replacement, n, "%s = %s", line->key, value);
        free(line->text);
        line->text = replacement;
        changed = 1;
    }
    result = changed ? options_write(&ini, path) : 0;
done:
    options_free(&values);
    options_free(&ini);
    return result;
}
