/* Exercise the same inventory reader and installation decisions as a Windows launch. */
#include <assert.h>
#include "../../desktop/src-tauri/launcher/windows/content_index.h"

#define GAME "0123456789abcdef01234567"
#define HASH "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
#define HEADER "RIBCONTENT1\t" GAME "\t" HASH "\t4294967303\tprompt\tMy Game Data\n"
#define DISC "4294967296\t" HASH "\t" HASH "\t"
#define PACK "7\t" HASH "\t" HASH "\ttextures/pack.zip\n"
#define VALID HEADER DISC "disc.iso\n" PACK

int main(void) {
    ContentIndex index = {0};
    char good[] = VALID, traversal[] = HEADER DISC "../other.iso\n" PACK;
    char wrong[] = VALID, truncated[] = HEADER DISC "disc.iso\n";
    char overflow[] = "18446744073709551616";
    uint64_t size;
    assert(content_parse(&index, good, GAME));
    assert(index.count == 2 && index.policy == INSTALL_PROMPT);
    assert(index.files[0].size == UINT64_C(4294967296));
    assert(!strcmp(index.files[1].relative, "textures/pack.zip"));
    free(index.files);
    assert(!content_parse(&index, wrong, "another game"));
    assert(!content_parse(&index, traversal, GAME));
    free(index.files);
    assert(!content_parse(&index, truncated, GAME));
    free(index.files);
    assert(!content_number(overflow, &size));
    assert(!content_name("C:/bad", 1) && !content_name("a/./b", 1));
    assert(!content_name("a/b", 0) && !content_name("a/.. /b", 1));
    for (int p = INSTALL_PROMPT; p <= INSTALL_OFF; ++p) {
        assert(content_action(p, 0, 0, 0, 0) == CONTENT_MISSING);
        assert(content_action(p, 0, 1, 0, 0) == PLAY_INSTALLED);
        assert(content_action(p, 1, 1, 0, 0) == PLAY_BESIDE);
        assert(content_action(p, 1, 0, 1, 0) == PLAY_BESIDE);
    }
    assert(content_action(INSTALL_PROMPT, 1, 0, 0, 1) == PLAY_BESIDE);
    assert(content_action(INSTALL_PROMPT, 1, 0, 0, 0) == ASK_INSTALL);
    assert(content_action(INSTALL_AUTOMATIC, 1, 0, 0, 0) == INSTALL_NOW);
    assert(content_action(INSTALL_OFF, 1, 0, 0, 0) == PLAY_BESIDE);
    return 0;
}
