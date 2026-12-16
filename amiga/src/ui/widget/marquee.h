/* The marquee of the Library (thea1200-frontend.md 1.2, 1.3; ux.md 2.1): the focused tile's title
   and one fact line, `year · genre path · publisher` for a game (first "Can't start on THEA1200"
   for one that can't), `n games · m sub-categories` for a category. */
#ifndef ARL_UI_WIDGET_MARQUEE_H
#define ARL_UI_WIDGET_MARQUEE_H

#include "logic/library.h"
#include "ui/ui.h"

enum { MARQUEE_Y = 119, MARQUEE_H = 62 };

typedef struct {
    const char *title;
    char facts[256];
} Marquee;

/* Shows the library's focused entry; nothing in an empty view. */
void marquee_set(Marquee *marquee, Ui *ui, const Library *library);
void marquee_draw(const Marquee *marquee, Ui *ui);

#endif
