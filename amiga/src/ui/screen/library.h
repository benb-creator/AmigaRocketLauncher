/* The Library page (thea1200-frontend.md 1.1, 1.2, 2; ux.md 2.1, 2.2, 5): the top bar with the tree
   tabs and Menu, the location line, the marquee and the grid of the Library's view, and the View
   panel over it. The focus is in the top bar, the location line or the grid. The page listens to
   the Library and the PictureCache; it saves the session when the focus has rested 5 s. */
#ifndef ARL_UI_SCREEN_LIBRARY_H
#define ARL_UI_SCREEN_LIBRARY_H

#include "ui/screen/view.h"
#include "ui/widget/grid.h"
#include "ui/widget/location.h"
#include "ui/widget/marquee.h"
#include "ui/widget/tabs.h"

enum { AREA_TABS, AREA_LOCATION, AREA_GRID };

typedef struct LibraryScreen {
    Screen screen; /* first: the page on the App's stack */
    struct App *app;
    Library *library;
    PictureCache *cache;
    Tabs tabs;
    LocationLine location;
    Marquee marquee;
    Grid grid;
    ViewPanel view;
    uint8_t area;
    Session saved;   /* the session as last written */
    uint32_t moved;  /* when the place or the focus last changed */
    uint32_t opened; /* clock_ms when the view was replaced, until its tiles are shown; 0 then */
    bool started;    /* the tiles of the first view were shown */
} LibraryScreen;

/* The page for app's Library and cache, as the Library is now; listens until closed. */
void library_screen_open(LibraryScreen *page, struct App *app);
void library_screen_close(LibraryScreen *page);
/* The top of tree, focus on its first tile (the View panel). */
void library_screen_open_tree(LibraryScreen *page, uint16_t tree);

#endif
