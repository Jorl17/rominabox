#ifndef RIB_CARD_LAYOUT_H
#define RIB_CARD_LAYOUT_H

/* Vertical distances from the top of the installation question. */
typedef struct {
    int text, actions, bottom;
} CardLayout;

static inline CardLayout card_layout(int text_height) {
    (void)text_height;
    return (CardLayout){12, 96, 126};
}

#endif
