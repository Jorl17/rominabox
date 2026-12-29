/* Keep the gap above the buttons independent of the number of lines. */
#include <stdio.h>
#include "../../desktop/src-tauri/launcher/windows/card_layout.h"

int main(void) {
    CardLayout short_copy = card_layout(52);
    int gap = short_copy.actions - short_copy.text - 52;
    for (int height = 60; height <= 240; height += 20) {
        CardLayout card = card_layout(height);
        int actual = card.actions - card.text - height;
        if (actual != gap || actual <= 0 || card.bottom - card.actions != short_copy.bottom - short_copy.actions) {
            fprintf(stderr, "Changing the text height from 52 to %d changed the button gap from %d to %d.\n",
                    height, gap, actual);
            return 1;
        }
    }
    return 0;
}
