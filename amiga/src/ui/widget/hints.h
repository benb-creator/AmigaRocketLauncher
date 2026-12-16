/* The hint bar (ux.md 1.7, thea1200-frontend.md 2): glyph and word per action of the top screen,
   with the glyphs of the device used last. For the mouse each hint is a button. */
#ifndef ARL_UI_WIDGET_HINTS_H
#define ARL_UI_WIDGET_HINTS_H

#include "ui/ui.h"

typedef struct {
    Hint items[HINTS];
    Rect bounds[HINTS];
    uint8_t count, device;
    int8_t pointed; /* the hint under the pointer, -1 for none */
} HintBar;

/* Takes the top screen's hints; marks the bar changed when they or the device differ. */
void hints_set(HintBar *bar, Ui *ui, const Hint *hints, uint32_t count);
/* The pointer over a hint lights it; a click on one gives its role (of two, the second), else
   ROLE_NONE. *taken: the event was the bar's. */
uint8_t hints_input(HintBar *bar, Ui *ui, const InputEvent *event, bool *taken);
void hints_draw(const HintBar *bar, Ui *ui);

#endif
