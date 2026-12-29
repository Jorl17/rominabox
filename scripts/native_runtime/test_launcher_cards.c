/* Paint into bitmaps only. No desktop, message loop, sound or game. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include "content_dialog.h"

int rominabox_launch_tells_person(void) { return 0; }
const UnpackLook *unpack_artwork(void) { return NULL; }

static const void *asset(int id, size_t *length) {
    HRSRC res = FindResourceW(NULL, MAKEINTRESOURCEW(id), MAKEINTRESOURCEW(10));
    if (!res)
        return NULL;
    *length = SizeofResource(NULL, res);
    return LockResource(LoadResource(NULL, res));
}

int wmain(int argc, wchar_t **argv) {
    wchar_t text[512];
    UnpackLook look = {.title = L"Star Quest"};
    Card ask = installation_card(4591437463ULL, text);
    Card move = transfer_card(1);
    CardState hover = {.hot = IDYES};
    CardState press = {.hot = IDYES, .down = IDYES};
    CardState focus = {.focus = IDNO};
    look.logo_png = asset(101, &look.logo_size);
    look.font_ttf = asset(102, &look.font_size);
    if (argc != 7 || !look.logo_png || !look.font_ttf)
        return 2;
    for (int i = 1; i < argc; ++i)
        if (GetFileAttributesW(argv[i]) != INVALID_FILE_ATTRIBUTES)
            return 3;
    return card_picture(&look, &ask, (CardState){0}, 96, argv[1])
        || card_picture(&look, &ask, hover, 96, argv[2])
        || card_picture(&look, &ask, press, 96, argv[3])
        || card_picture(&look, &ask, focus, 144, argv[4])
        || card_picture(&look, &move, (CardState){.hot = IDCANCEL, .done = 0.65}, 120, argv[5])
        || unpack_dialog_picture(&look, 0.65, 96, argv[6]);
}
