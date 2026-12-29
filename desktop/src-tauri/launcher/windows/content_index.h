#ifndef RIB_CONTENT_INDEX_H
#define RIB_CONTENT_INDEX_H

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/* Parse the inventory from the executable in place. The strings remain valid
 * until we release the buffer. Only these relative names may be moved. */
typedef enum { INSTALL_PROMPT, INSTALL_AUTOMATIC, INSTALL_OFF } InstallPolicy;
typedef enum { CONTENT_MISSING, PLAY_BESIDE, PLAY_INSTALLED, ASK_INSTALL, INSTALL_NOW } ContentAction;

typedef struct {
    char *relative;
    uint64_t size;
    unsigned char whole[32];
    unsigned char ends[32];
} GameFile;

typedef struct {
    char *game;
    char *revision;
    char *name;
    uint64_t bytes;
    InstallPolicy policy;
    GameFile *files;
    size_t count;
} ContentIndex;

static ContentAction content_action(InstallPolicy policy, int beside, int installed, int portable, int declined) {
    if (!beside)
        return installed ? PLAY_INSTALLED : CONTENT_MISSING;
    if (installed || portable || policy == INSTALL_OFF)
        return PLAY_BESIDE;
    if (policy == INSTALL_AUTOMATIC)
        return INSTALL_NOW;
    return declined ? PLAY_BESIDE : ASK_INSTALL;
}

static char *content_field(char **next, char end) {
    char *value = *next;
    char *stop = value ? strchr(value, end) : NULL;
    if (!stop || stop == value)
        return NULL;
    *stop = 0;
    *next = stop + 1;
    return value;
}

static int content_number(const char *text, uint64_t *value) {
    *value = 0;
    if (!text || !*text)
        return 0;
    while (*text) {
        unsigned digit = (unsigned)(*text++ - '0');
        if (digit > 9 || *value > (UINT64_MAX - digit) / 10)
            return 0;
        *value = *value * 10 + digit;
    }
    return 1;
}

static int content_hex(const char *text, unsigned char *out, size_t length) {
    const char *digits = "0123456789abcdef";
    if (!text || strlen(text) != length * 2)
        return 0;
    for (size_t i = 0; i < length; ++i) {
        const char *high = strchr(digits, text[2*i]);
        const char *low = strchr(digits, text[2*i+1]);
        if (!high || !low)
            return 0;
        out[i] = (unsigned char)((high - digits) * 16 + (low - digits));
    }
    return 1;
}

static int content_name(const char *path, int nested) {
    if (!path || !*path || strpbrk(path, "\\:<>\"|?*"))
        return 0;
    for (const char *p = path; ; ++p) {
        if (*p == '/' || !*p) {
            if (p == path || p[-1] == '.' || p[-1] == ' ')
                return 0;
            if (!*p)
                return 1;
            if (!nested)
                return 0;
            path = p + 1;
        } else if ((unsigned char)*p < 32)
            return 0;
    }
}

static int content_parse(ContentIndex *index, char *text, const char *game) {
    unsigned char digest[32];
    uint64_t total = 0;
    char *version = content_field(&text, '\t');
    char *policy;
    size_t count = 0;
    if (!version || strcmp(version, "RIBCONTENT1"))
        return 0;
    index->game = content_field(&text, '\t');
    index->revision = content_field(&text, '\t');
    if (!content_hex(index->game, digest, 12) || strcmp(index->game, game)
        || !content_hex(index->revision, digest, 32)
        || !content_number(content_field(&text, '\t'), &index->bytes))
        return 0;
    policy = content_field(&text, '\t');
    index->name = content_field(&text, '\n');
    if (!policy || !content_name(index->name, 0))
        return 0;
    if (!strcmp(policy, "automatic"))
        index->policy = INSTALL_AUTOMATIC;
    else if (!strcmp(policy, "prompt"))
        index->policy = INSTALL_PROMPT;
    else if (!strcmp(policy, "off"))
        index->policy = INSTALL_OFF;
    else
        return 0;
    for (const char *p = text; *p; ++p)
        count += *p == '\n';
    if (!count || count > strlen(text) / 134)
        return 0;
    index->files = calloc(count, sizeof(GameFile));
    if (!index->files)
        return 0;
    for (size_t i = 0; i < count; ++i) {
        GameFile *file = &index->files[i];
        if (!content_number(content_field(&text, '\t'), &file->size)
            || !content_hex(content_field(&text, '\t'), file->whole, 32)
            || !content_hex(content_field(&text, '\t'), file->ends, 32))
            return 0;
        file->relative = content_field(&text, '\n');
        if (!content_name(file->relative, 1) || file->size > UINT64_MAX - total
            || (i && strcmp(index->files[i-1].relative, file->relative) >= 0))
            return 0;
        total += file->size;
    }
    index->count = count;
    return !*text && total == index->bytes;
}
#endif
