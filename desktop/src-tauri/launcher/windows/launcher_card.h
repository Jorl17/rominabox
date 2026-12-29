#ifndef RIB_LAUNCHER_CARD_H
#define RIB_LAUNCHER_CARD_H

#include "unpack_dialog.h"
#include <windows.h>

/* The same layered card for unpacking, questions and cancellable transfers.
 * Supply a body for a question, or leave it empty for a progress bar.
 * The first action is primary when there are two. */
typedef struct {
    const wchar_t *title;
    const wchar_t *body;
    const wchar_t *primary;
    const wchar_t *secondary;
} Card;
typedef struct {
    int hot, down, focus;
    double done;
} CardState;

UnpackDialog *card_open(const UnpackLook *look, const Card *card);
int card_progress_changed(const UnpackDialog *dialog, double done);
void card_draw(UnpackDialog *dialog, CardState state);
HWND card_window(UnpackDialog *dialog);
RECT card_bounds(UnpackDialog *dialog, int id);
int card_picture(const UnpackLook *look, const Card *card, CardState state, unsigned dpi, const wchar_t *png);

#endif
