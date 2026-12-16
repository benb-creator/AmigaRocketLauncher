/* The cover grid of the Library (thea1200-frontend.md 1.2, 1.3; ux.md 2.1): the tiles of the
   Library's view in 7 columns, the focused one with ring and glow. Rows scroll whole, so that the
   focused row is the first or second shown; a scroll slides, unless a direction is held, and a late
   frame ends the slide at once. Pictures come from the PictureCache; a tile not read yet is a plate. */
#ifndef ARL_UI_WIDGET_GRID_H
#define ARL_UI_WIDGET_GRID_H

#include "logic/library.h"
#include "ui/cache.h"
#include "ui/ui.h"

enum {
    TILE_W = 144, TILE_H = 180, COLUMNS = 7, PITCH_X = 168, PITCH_Y = 209,
    GRID_X = 64, GRID_Y = 196,
    GRID_TOP = 180,    /* tiles are cut here, so rows scrolled away vanish above */
    GRID_BOTTOM = 660, /* the grid ends here: two rows and 46 of a third */
    GLOW = 32,         /* around the focused tile; not cut at the top, it lies under the marquee */
};
/* The slide of a row scroll and the gap between frames that ends it (1.3). */
enum { SLIDE_MS = 120, SLIDE_LATE = 40 };

typedef struct {
    uint32_t count, focus;
    uint32_t top;         /* the first row shown */
    bool active;          /* the grid has the page's focus: ring and glow */
    int8_t direction;     /* of the last move up (-1) or down (1): that row is read first */
    int16_t offset, from; /* the slide: pixels the rows still are below their place, and at its start */
    uint32_t started, frame;
    uint32_t slides, cuts, frames; /* for the log: slides, those a late frame ended, their frames */
} Grid;

/* The part of the screen the grid draws: tiles and the glow above the first row. */
Rect grid_area(void);
/* A new view of count entries, focus on focus; no slide. */
void grid_set(Grid *grid, Ui *ui, uint32_t count, uint32_t focus);
/* The entry a direction leads to: the focus itself where nothing is (edges), NONE32 for Up from
   the first row, where the focus leaves the grid. */
uint32_t grid_target(const Grid *grid, uint8_t role);
/* Focuses index; returns whether the rows scrolled. slide: the scroll may slide (not while a
   direction is held). */
bool grid_set_focus(Grid *grid, Ui *ui, uint32_t index, bool slide, uint32_t now);
void grid_set_active(Grid *grid, Ui *ui, bool active);
/* Moves a running slide on; a frame more than SLIDE_LATE after the last ends it. */
void grid_tick(Grid *grid, Ui *ui, uint32_t now);
/* Where the tile of entry index is now (also when it is not shown). */
Rect grid_tile(const Grid *grid, uint32_t index);
/* The entry whose tile is shown at x, y; NONE32 for none. */
uint32_t grid_at(const Grid *grid, int x, int y);
/* Whether every tile shown is read, or can't be. */
bool grid_complete(const Grid *grid, const Library *library, const PictureCache *cache);
/* Marks the tile of entry index to be drawn again, with its glow when focused. */
void grid_change(const Grid *grid, Ui *ui, uint32_t index);
/* Marks the tiles shown with the picture of slot. */
void grid_change_slot(const Grid *grid, Ui *ui, const Library *library, uint32_t slot);
/* Tells the cache the slots to read: rows shown, then the row in the direction of the last move,
   then two rows either way. */
void grid_want(const Grid *grid, const Library *library, PictureCache *cache);
void grid_draw(const Grid *grid, Ui *ui, const Library *library, const PictureCache *cache);

#endif
