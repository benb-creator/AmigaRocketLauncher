/* The top bar of the Library (thea1200-frontend.md 1.2; ux.md 2.1, 2.2): the tree tabs in the
   catalog's order and words, the last one "Browse by" with a chevron, and the Menu button at the
   right. The current tree's tab has its label and a bar in accent; Browse by stands in for a tree
   without a tab. */
#ifndef ARL_UI_WIDGET_TABS_H
#define ARL_UI_WIDGET_TABS_H

#include "logic/library.h"
#include "ui/ui.h"

enum { TABS = 8, TABS_Y = 36, TABS_H = 43 };

typedef enum {
    TABS_IGNORED,
    TABS_TAKEN,  /* the focus moved */
    TABS_CHOSEN, /* A on the item Tabs.focus */
    TABS_DOWN,   /* Down: the focus leaves the top bar */
} TabsAction;

typedef struct {
    uint16_t trees[TABS];
    Rect bounds[TABS + 1]; /* the tabs, then Menu */
    uint8_t count;         /* tabs; the item count is Menu */
    uint8_t current;       /* the tab of the current tree; count when none is */
    uint8_t focus;
    bool active;           /* the top bar has the page's focus */
} Tabs;

/* The tabs of library that fit before Menu; those that don't go, the last first, but Browse by
   stays (ux.md 2.1). Marks the current one. */
void tabs_set(Tabs *tabs, Ui *ui, const Library *library);
/* After the tree changed. */
void tabs_set_current(Tabs *tabs, Ui *ui, const Library *library);
void tabs_set_focus(Tabs *tabs, Ui *ui, uint8_t item);
void tabs_set_active(Tabs *tabs, Ui *ui, bool active);
/* The item whose middle is nearest to x, for Up from the grid. */
uint8_t tabs_nearest(const Tabs *tabs, int x);
/* Left / Right between the items, Down, A; pointing focuses, a click chooses. */
TabsAction tabs_input(Tabs *tabs, Ui *ui, const InputEvent *event);
void tabs_draw(const Tabs *tabs, Ui *ui, const Library *library);

#endif
