/* The whole description of a game (thea1200-frontend.md 1.1; ux.md 2.5 Reader): one column of
   body text with its credit at the end, scrolled by lines and pages, and the Back button. */
#ifndef ARL_UI_SCREEN_READER_H
#define ARL_UI_SCREEN_READER_H

#include "ui/widget/buttons.h"
#include "ui/widget/text.h"

typedef struct {
    Screen screen; /* first */
    Mem *mem;
    const char *title;
    char *text;    /* the description with an empty line between paragraphs, then the credit */
    TextLine *lines;
    TextBlock block;
    BackButton back;
    char page[32];
} ReaderScreen;

struct App;
/* Pushes the Reader for text (the description) under title, with credit after it. */
void reader_open(ReaderScreen *reader, struct App *app, const char *title, const char *text, const char *credit);
/* Frees what reader_open took; also when ARL quits while the Reader is open. */
void reader_close(ReaderScreen *reader);

#endif
