#include "ui/widget/grid.h"

#include "ui/widget/buttons.h"

#include <string.h>

/* The ring: 3 thick, 3 away from the tile (stick-catalog.md 7, shape 2). */
enum { RING = 6 };

/* What a tile shows. */
typedef struct {
    uint32_t slot; /* NONE32: none */
    const char *title;
    uint16_t glow;
    bool off; /* can't start on THEA1200 */
} Tile;

static Tile grid_tile_of(const Library *library, uint32_t index)
{
    const Catalog *catalog = library->catalog;
    Entry entry = library_entry(library, index);
    if (entry.kind == ENTRY_GAME) {
        const Game *game = &catalog->games[entry.index];
        return (Tile){game->tile, game->title, game->ambient ? game->ambient : COLOUR_TEXT_FAINT, game->launches == 0};
    }
    const Category *category = &catalog->categories[entry.index];
    if (entry.kind == ENTRY_ALL)
        return (Tile){category->all_tile, "All", COLOUR_TEXT_FAINT, false};
    return (Tile){category->tile, category->name, COLOUR_TEXT_FAINT, false};
}

Rect grid_area(void)
{
    return rect_make(0, GRID_Y - GLOW, 1280, GRID_BOTTOM - (GRID_Y - GLOW));
}

Rect grid_tile(const Grid *grid, uint32_t index)
{
    int row = (int)(index / COLUMNS) - (int)grid->top;
    return rect_make(GRID_X + (int)(index % COLUMNS) * PITCH_X, GRID_Y + row * PITCH_Y + grid->offset, TILE_W, TILE_H);
}

void grid_change(const Grid *grid, Ui *ui, uint32_t index)
{
    Rect r = grid_tile(grid, index);
    if (index == grid->focus)
        r = rect_make(r.x - GLOW, r.y - GLOW, r.w + 2 * GLOW, r.h + 2 * GLOW);
    canvas_change(ui->canvas, rect_cut(r, grid_area()));
}

void grid_set(Grid *grid, Ui *ui, uint32_t count, uint32_t focus)
{
    grid->count = count;
    grid->focus = focus < count ? focus : 0;
    uint32_t row = grid->focus / COLUMNS;
    grid->top = row > 0 ? row - 1 : 0;
    grid->offset = grid->from = 0;
    canvas_change(ui->canvas, grid_area());
}

uint32_t grid_target(const Grid *grid, uint8_t role)
{
    uint32_t focus = grid->focus, column = focus % COLUMNS, rows = (grid->count + COLUMNS - 1) / COLUMNS;
    switch (role) {
    case ROLE_LEFT:
        return column > 0 ? focus - 1 : focus;
    case ROLE_RIGHT:
        return column + 1 < COLUMNS && focus + 1 < grid->count ? focus + 1 : focus;
    case ROLE_UP:
        return focus >= COLUMNS ? focus - COLUMNS : NONE32;
    case ROLE_DOWN:
        /* Into a shorter last row: its last tile. */
        return focus + COLUMNS < grid->count ? focus + COLUMNS : focus / COLUMNS + 1 < rows ? grid->count - 1 : focus;
    default:
        return focus;
    }
}

bool grid_set_focus(Grid *grid, Ui *ui, uint32_t index, bool slide, uint32_t now)
{
    if (index >= grid->count || index == grid->focus)
        return false;
    uint32_t row = index / COLUMNS, from = grid->focus / COLUMNS, top = grid->top;
    grid->direction = row > from ? 1 : row < from ? -1 : grid->direction;
    if (row < top)
        top = row;
    else if (row > top + 1)
        top = row - 1;
    if (top == grid->top) {
        grid_change(grid, ui, grid->focus);
        grid->focus = index;
        grid_change(grid, ui, grid->focus);
        return false;
    }
    /* The rows start where they were and slide to their place; more than one row is a cut. */
    int moved = (int)top - (int)grid->top;
    grid->focus = index;
    grid->top = top;
    if (slide && (moved == 1 || moved == -1)) {
        int offset = moved * PITCH_Y + grid->offset;
        offset = offset > 2 * PITCH_Y ? 2 * PITCH_Y : offset < -2 * PITCH_Y ? -2 * PITCH_Y : offset;
        grid->from = grid->offset = (int16_t)offset;
        grid->started = grid->frame = now;
        grid->slides++;
    } else
        grid->offset = grid->from = 0;
    canvas_change(ui->canvas, grid_area());
    return true;
}

void grid_set_active(Grid *grid, Ui *ui, bool active)
{
    if (grid->active != active && grid->count)
        grid_change(grid, ui, grid->focus);
    grid->active = active;
}

void grid_tick(Grid *grid, Ui *ui, uint32_t now)
{
    if (grid->offset == 0)
        return;
    uint32_t t = now - grid->started;
    if (now - grid->frame > SLIDE_LATE) {
        grid->offset = 0;
        grid->cuts++;
    } else if (t >= SLIDE_MS)
        grid->offset = 0;
    else {
        /* out-cubic (ux.md 4): what is left of the way is (1 - t)³. */
        int32_t left = SLIDE_MS - (int32_t)t;
        grid->offset = (int16_t)((int64_t)grid->from * left * left * left / ((int32_t)SLIDE_MS * SLIDE_MS * SLIDE_MS));
    }
    grid->frame = now;
    grid->frames++;
    canvas_change(ui->canvas, grid_area());
}

uint32_t grid_at(const Grid *grid, int x, int y)
{
    if (x < GRID_X || y < GRID_TOP || y >= GRID_BOTTOM || grid->count == 0)
        return NONE32;
    int column = (x - GRID_X) / PITCH_X, row = (y - GRID_Y - grid->offset + PITCH_Y * (int)grid->top);
    if (column >= COLUMNS || row < 0 || (x - GRID_X) % PITCH_X >= TILE_W || row % PITCH_Y >= TILE_H)
        return NONE32;
    uint32_t index = (uint32_t)(row / PITCH_Y) * COLUMNS + (uint32_t)column;
    return index < grid->count ? index : NONE32;
}

/* The entries of the rows that touch the band from GRID_TOP to GRID_BOTTOM now: first and end. */
static void grid_shown(const Grid *grid, uint32_t *first, uint32_t *end)
{
    /* A slide is at most two rows from its place (grid_set_focus). */
    int top = (int)grid->top, rows = (int)((grid->count + COLUMNS - 1) / COLUMNS), from = top - 3, to = top + 4;
    while (from < to && GRID_Y + (from - top) * PITCH_Y + grid->offset + TILE_H <= GRID_TOP)
        from++;
    while (to > from && GRID_Y + (to - top) * PITCH_Y + grid->offset >= GRID_BOTTOM)
        to--;
    from = from < 0 ? 0 : from;
    to = to >= rows ? rows - 1 : to;
    *first = (uint32_t)from * COLUMNS;
    *end = to < from ? *first : (uint32_t)(to + 1) * COLUMNS < grid->count ? (uint32_t)(to + 1) * COLUMNS : grid->count;
}

bool grid_complete(const Grid *grid, const Library *library, const PictureCache *cache)
{
    uint32_t first, end;
    grid_shown(grid, &first, &end);
    for (uint32_t i = first; i < end; i++) {
        uint32_t slot = grid_tile_of(library, i).slot;
        if (slot != NONE32 && !cache_tile(cache, slot) && !cache_failed(cache, slot))
            return false;
    }
    return true;
}

void grid_change_slot(const Grid *grid, Ui *ui, const Library *library, uint32_t slot)
{
    uint32_t first, end;
    grid_shown(grid, &first, &end);
    for (uint32_t i = first; i < end; i++)
        if (grid_tile_of(library, i).slot == slot)
            grid_change(grid, ui, i);
}

void grid_want(const Grid *grid, const Library *library, PictureCache *cache)
{
    int top = (int)grid->top, ahead = grid->direction < 0 ? -1 : 3, behind = grid->direction < 0 ? 3 : -1;
    const int rows[] = {top, top + 1, top + 2, top + ahead, top + behind, top - 2, top + 4};
    uint32_t slots[7 * COLUMNS], count = 0;
    for (int r = 0; r < 7; r++)
        for (uint32_t i = (uint32_t)rows[r] * COLUMNS; rows[r] >= 0 && i < (uint32_t)(rows[r] + 1) * COLUMNS && i < grid->count; i++)
            slots[count++] = grid_tile_of(library, i).slot;
    cache_want(cache, slots, count);
}

/* A plate in surface-hi; with the title when there is no picture to come. */
static void grid_plate(Ui *ui, Rect r, const char *title)
{
    const Fonts *fonts = ui->fonts;
    canvas_round(ui->canvas, &fonts->shapes, SHAPE_ROUND_8, r, COLOUR_SURFACE_HI);
    if (!title)
        return;
    TextLine lines[5];
    uint32_t count = font_wrap(&fonts->meta, title, TILE_W - 24, lines, 5);
    int y = r.y + (TILE_H - (int)count * fonts->meta.line) / 2;
    static const char ellipsis[] = {(char)FONT_ELLIPSIS};
    for (uint32_t i = 0; i < count; i++, y += fonts->meta.line) {
        int width = (int)font_width(&fonts->meta, title + lines[i].start, lines[i].length)
            + (lines[i].cut ? fonts->meta.glyphs[FONT_ELLIPSIS].advance : 0);
        int end = canvas_text(ui->canvas, &fonts->meta, r.x + (TILE_W - width) / 2, y, title + lines[i].start,
            lines[i].length, COLOUR_TEXT_DIM);
        if (lines[i].cut)
            canvas_text(ui->canvas, &fonts->meta, end, y, ellipsis, 1, COLOUR_TEXT_DIM);
    }
}

static void grid_draw_tile(Ui *ui, Rect r, const Tile *tile, const PictureCache *cache)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    const uint16_t *pixels = tile->slot == NONE32 ? NULL : cache_tile(cache, tile->slot);
    if (pixels && cache->width == TILE_W && cache->height == TILE_H)
        canvas_picture(canvas, r.x, r.y, TILE_W, TILE_H, pixels);
    else {
        bool none = tile->slot == NONE32 || cache_failed(cache, tile->slot);
        grid_plate(ui, r, none ? tile->title : NULL);
        if (pixels) {
            /* A pack of another size: its pictures centred on the plate. */
            Rect clip = canvas->clip;
            canvas_set_clip(canvas, rect_cut(clip, r));
            canvas_picture(canvas, r.x + (TILE_W - cache->width) / 2, r.y + (TILE_H - cache->height) / 2, cache->width,
                cache->height, pixels);
            canvas_set_clip(canvas, clip);
        }
    }
    if (tile->off) {
        /* The play-off badge: disc 27, 5 inside the top right corner (thea1200-frontend.md 1.3). */
        Rect disc = rect_make(r.x + TILE_W - 5 - BACK_SIZE, r.y + 5, BACK_SIZE, BACK_SIZE);
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_14, disc, COLOUR_BG);
        int inset = (BACK_SIZE - fonts->icons19.line) / 2;
        canvas_mask(canvas, &fonts->icons19, ICON_PLAY_OFF, disc.x + inset, disc.y + inset, COLOUR_TEXT, 0);
    }
}

void grid_draw(const Grid *grid, Ui *ui, const Library *library, const PictureCache *cache)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    Rect clip = canvas->clip;
    if (grid->count == 0 || !rect_overlaps(clip, grid_area()))
        return;
    Rect focus = grid_tile(grid, grid->focus);
    if (grid->active) {
        canvas_set_clip(canvas, rect_cut(clip, grid_area()));
        canvas_mask(canvas, &fonts->shapes, SHAPE_GLOW, focus.x - GLOW, focus.y - GLOW,
            grid_tile_of(library, grid->focus).glow, 0);
    }
    canvas_set_clip(canvas, rect_cut(clip, rect_make(0, GRID_TOP, 1280, GRID_BOTTOM - GRID_TOP)));
    uint32_t first, end;
    grid_shown(grid, &first, &end);
    for (uint32_t i = first; i < end; i++) {
        Rect r = grid_tile(grid, i);
        if (!rect_overlaps(r, canvas->clip))
            continue;
        Tile tile = grid_tile_of(library, i);
        grid_draw_tile(ui, r, &tile, cache);
    }
    if (grid->active)
        canvas_mask(canvas, &fonts->shapes, SHAPE_RING, focus.x - RING, focus.y - RING, COLOUR_TEXT, 0);
    canvas_set_clip(canvas, clip);
}
