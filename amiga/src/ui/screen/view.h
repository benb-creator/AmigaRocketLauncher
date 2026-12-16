/* The View panel (thea1200-frontend.md 1.1; ux.md 2.3): in version 1 its list "Browse by" alone,
   every tree of the catalog but Browse by itself; the current one ticked. A tree opens its top
   level and closes the panel. */
#ifndef ARL_UI_SCREEN_VIEW_H
#define ARL_UI_SCREEN_VIEW_H

#include "logic/library.h"
#include "ui/widget/panel.h"

struct App;
struct LibraryScreen;

typedef struct {
    Screen screen; /* first: the overlay on the App's stack */
    Panel panel;
    uint16_t trees[PANEL_ROWS];
    struct LibraryScreen *owner;
} ViewPanel;

/* Opens the panel over the Library page owner, focus on the current tree. */
void view_open(ViewPanel *view, struct App *app, struct LibraryScreen *owner);

#endif
