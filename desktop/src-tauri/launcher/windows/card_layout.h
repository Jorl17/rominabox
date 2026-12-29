#ifndef RIB_CARD_LAYOUT_H
#define RIB_CARD_LAYOUT_H

/* Vertical distances from the top of the installation question. */
typedef struct {
    int text, actions, bottom;
} CardLayout;

static inline CardLayout card_layout(int text_height) {
    int text = 86;
    int actions = text + text_height + 18;
    return (CardLayout){text, actions, actions + 46 + 26};
}

#endif
