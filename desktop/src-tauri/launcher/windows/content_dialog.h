#ifndef RIB_CONTENT_DIALOG_H
#define RIB_CONTENT_DIALOG_H
#include <stdint.h>
#include <windows.h>
#include "launcher_card.h"

Card installation_card(uint64_t bytes, wchar_t text[512]);
Card transfer_card(int installing);

/* IDYES, IDNO or IDCANCEL. Closing the dialog leaves the choice open. */
int quality_ask(void);
int content_ask(uint64_t bytes);
void content_progress_start(int installing);
int content_progress(uint64_t done, uint64_t total);
void content_progress_end(void);
#endif
