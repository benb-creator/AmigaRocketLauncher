/* The location line of the Library (thea1200-frontend.md 1.2, 2; ux.md 2.2): inside a category the
   visible "<" Back button, then the path from the tree's name down to where the grid is, and right
   the number of games. The parts before the last are focusable and open their level. */
#ifndef ARL_UI_WIDGET_LOCATION_H
#define ARL_UI_WIDGET_LOCATION_H

#include "logic/library.h"
#include "ui/widget/buttons.h"

enum { PATH_PARTS = 10, LOCATION_Y = 84, LOCATION_H = 29 };

typedef enum {
    LOCATION_IGNORED,
    LOCATION_TAKEN, /* the focus moved */
    LOCATION_BACK,  /* A on the Back button: one level up */
    LOCATION_LEVEL, /* A on a part: its level, in *level */
    LOCATION_UP,    /* Up: to the tabs */
    LOCATION_DOWN,  /* Down: to the grid */
} LocationAction;

typedef struct {
    const char *text;
    Rect bounds;   /* of its text */
    uint32_t level; /* for library_open_level */
} PathPart;

typedef struct {
    BackButton back;
    bool has_back; /* inside a category */
    PathPart parts[PATH_PARTS];
    uint8_t count; /* the last is where the grid is, not focusable */
    int8_t focus;  /* -1 the Back button, else a part */
    bool active;   /* the line has the page's focus */
    char total[32];
} LocationLine;

/* The path of the library's place; parts that don't fit become one "...", those next to the tree's
   name first, then the last part is cut. The focus stays on its item if that is still there. */
void location_set(LocationLine *line, Ui *ui, const Library *library);
/* Whether item (-1 the Back button, else a part) is there and can have the focus. */
bool location_has(const LocationLine *line, int item);
/* The leftmost item straight above tile, or PATH_PARTS for none. */
int location_above(const LocationLine *line, Rect tile);
void location_set_focus(LocationLine *line, Ui *ui, int item);
void location_set_active(LocationLine *line, Ui *ui, bool active);
/* Left / Right between the items, Up, Down, A; pointing focuses, a click chooses. */
LocationAction location_input(LocationLine *line, Ui *ui, const InputEvent *event, uint32_t *level);
void location_draw(const LocationLine *line, Ui *ui);

#endif
