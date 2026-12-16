/* Wrapped text in a column of one font (thea1200-frontend.md 1.2: the title and description on
   Details; the Reader): the lines from a first one on, as many as the block's height holds. */
#ifndef ARL_UI_WIDGET_TEXT_H
#define ARL_UI_WIDGET_TEXT_H

#include "ui/ui.h"

typedef struct {
    const char *text;
    const Font *font;
    Rect bounds; /* the width wraps; the height holds the lines shown */
    TextLine *lines;
    uint32_t count, top; /* lines of the text; the first one shown */
} TextBlock;

/* Wraps text into at most capacity lines (the last cut with "..." when text is left over) and
   shows them from the first. */
void text_set(TextBlock *block, const Font *font, const char *text, Rect bounds, TextLine *lines, uint32_t capacity);
/* Lines the height holds. */
uint32_t text_rows(const TextBlock *block);
/* The height of the lines shown. */
int text_height(const TextBlock *block);
/* Whether text was left out at the end. */
bool text_cut(const TextBlock *block);
/* Shows from line top, kept within the text; marks the block changed when it moved. */
void text_scroll(TextBlock *block, Ui *ui, int32_t top);
void text_draw(const TextBlock *block, Ui *ui, uint16_t colour);

#endif
