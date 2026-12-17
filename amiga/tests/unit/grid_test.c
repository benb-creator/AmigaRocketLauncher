#define _XOPEN_SOURCE 700

#include "check.h"
#include "scripted.h"

#include "ui/widget/grid.h"
#include "ui/widget/location.h"
#include "ui/widget/tabs.h"

#include <stdio.h>
#include <string.h>
#include <unistd.h>

static uint16_t pixels[1280 * 720];
static Canvas canvas;
static Fonts fonts;
static Mem mem;

/* The sample catalog with its library and state, and the widgets' Ui. */
typedef struct {
    Catalog catalog;
    State state;
    Library library;
    Ui ui;
    char folder[400];
} Sample;

static void sample_open(Sample *sample, const char *name)
{
    mem_init(&mem, UINT32_MAX);
    char path[450];
    snprintf(sample->folder, sizeof sample->folder, "%s", script_folder(name, false));
    snprintf(path, sizeof path, "%s/ui", sample->folder);
    CHECK(fonts_open(&fonts, &mem, path) == FONT_OK);
    canvas_init(&canvas, pixels, 1280, 720);
    sample->ui = (Ui){&canvas, &fonts, DEVICE_KEYBOARD};
    snprintf(path, sizeof path, "%s/catalog", sample->folder);
    CatalogFault fault;
    CHECK(catalog_open(&sample->catalog, &mem, path, &fault) == CATALOG_OK);
    snprintf(path, sizeof path, "%s/state", sample->folder);
    state_open(&sample->state, &mem, path, sample->catalog.created);
    CHECK(library_open(&sample->library, &sample->catalog, &sample->state, &mem));
}

static void sample_close(Sample *sample)
{
    library_close(&sample->library);
    state_close(&sample->state);
    catalog_close(&sample->catalog);
    fonts_close(&fonts);
    CHECK(mem.used == 0);
}

static Grid grid_of(Ui *ui, uint32_t count, uint32_t focus)
{
    Grid grid;
    memset(&grid, 0, sizeof grid);
    grid_set(&grid, ui, count, focus);
    return grid;
}

void test_grid_moves_within_its_edges(void)
{
    Ui ui = {&canvas, &fonts, DEVICE_KEYBOARD};
    canvas_init(&canvas, pixels, 1280, 720);
    Grid grid = grid_of(&ui, 50, 0);
    CHECK(grid.top == 0 && grid_target(&grid, ROLE_RIGHT) == 1 && grid_target(&grid, ROLE_DOWN) == 7);
    /* Left at the first column, Up from the first row (out of the grid), Right at the last column. */
    CHECK(grid_target(&grid, ROLE_LEFT) == 0 && grid_target(&grid, ROLE_UP) == NONE32);
    grid_set_focus(&grid, &ui, 6, true, 0);
    CHECK(grid_target(&grid, ROLE_RIGHT) == 6 && grid_target(&grid, ROLE_UP) == NONE32);
    /* Down into the shorter last row goes to its last tile; Down from the last row goes nowhere. */
    grid_set_focus(&grid, &ui, 45, false, 0);
    CHECK(grid_target(&grid, ROLE_DOWN) == 49 && grid_target(&grid, ROLE_UP) == 38);
    grid_set_focus(&grid, &ui, 49, false, 0);
    CHECK(grid_target(&grid, ROLE_DOWN) == 49 && grid_target(&grid, ROLE_RIGHT) == 49);
    Grid empty = grid_of(&ui, 0, 0);
    CHECK(grid_target(&empty, ROLE_DOWN) == 0 && grid_target(&empty, ROLE_RIGHT) == 0);
}

void test_grid_keeps_the_focus_in_the_first_two_rows(void)
{
    Ui ui = {&canvas, &fonts, DEVICE_KEYBOARD};
    canvas_init(&canvas, pixels, 1280, 720);
    Grid grid = grid_of(&ui, 50, 0);
    /* Within the first two rows nothing scrolls; the third row scrolls one row. */
    CHECK(!grid_set_focus(&grid, &ui, 7, false, 0) && grid.top == 0);
    CHECK(grid_set_focus(&grid, &ui, 14, false, 0) && grid.top == 1 && grid.offset == 0);
    CHECK(!grid_set_focus(&grid, &ui, 7, false, 0) && grid.top == 1);
    CHECK(grid_set_focus(&grid, &ui, 0, false, 0) && grid.top == 0);
    /* A jump far down: the focused row second; a new view at a tile: the same. */
    CHECK(grid_set_focus(&grid, &ui, 44, false, 0) && grid.top == 5);
    grid = grid_of(&ui, 50, 30);
    CHECK(grid.top == 3 && grid.focus == 30);
    grid = grid_of(&ui, 3, 9);
    CHECK(grid.focus == 0 && grid.top == 0);
}

void test_grid_slides_by_time_and_cuts_when_late(void)
{
    Ui ui = {&canvas, &fonts, DEVICE_KEYBOARD};
    canvas_init(&canvas, pixels, 1280, 720);
    Grid grid = grid_of(&ui, 50, 7);
    /* Down to the third row: the rows start a pitch lower and slide up in 120 ms. */
    CHECK(grid_set_focus(&grid, &ui, 14, true, 1000) && grid.offset == PITCH_Y && grid.slides == 1);
    canvas.change_count = 0;
    grid_tick(&grid, &ui, 1020);
    CHECK(grid.offset > 0 && grid.offset < PITCH_Y && canvas.change_count == 1);
    int16_t before = grid.offset;
    grid_tick(&grid, &ui, 1040);
    CHECK(grid.offset < before && grid.offset > 0);
    grid_tick(&grid, &ui, 1060);
    grid_tick(&grid, &ui, 1080);
    grid_tick(&grid, &ui, 1100);
    grid_tick(&grid, &ui, 1121);
    CHECK(grid.offset == 0 && grid.cuts == 0 && grid.frames == 5);
    /* Up: the rows start a pitch higher. A frame 41 ms after the last ends the slide at once. */
    CHECK(grid_set_focus(&grid, &ui, 0, true, 2000) && grid.offset == -PITCH_Y);
    grid_tick(&grid, &ui, 2041);
    CHECK(grid.offset == 0 && grid.cuts == 1);
    /* While a direction is held, a scroll is a cut. */
    CHECK(grid_set_focus(&grid, &ui, 14, false, 3000) && grid.offset == 0 && grid.slides == 2);
    /* Two scrolls in a row slide from where the rows are, at most two rows. */
    grid_set_focus(&grid, &ui, 21, true, 4000);
    grid_set_focus(&grid, &ui, 28, true, 4005);
    CHECK(grid.offset == 2 * PITCH_Y && grid.top == 3);
}

void test_grid_finds_the_tile_under_the_pointer(void)
{
    Ui ui = {&canvas, &fonts, DEVICE_KEYBOARD};
    canvas_init(&canvas, pixels, 1280, 720);
    Grid grid = grid_of(&ui, 50, 14);
    CHECK(grid.top == 1);
    Rect tile = grid_tile(&grid, 9);
    CHECK(tile.x == GRID_X + 2 * PITCH_X && tile.y == GRID_Y);
    CHECK(grid_at(&grid, tile.x + 5, tile.y + 5) == 9);
    /* The gaps, the margin, above the grid and the row that peeks under the second. */
    CHECK(grid_at(&grid, tile.x + TILE_W + 5, tile.y + 5) == NONE32);
    CHECK(grid_at(&grid, tile.x + 5, tile.y + TILE_H + 5) == NONE32);
    CHECK(grid_at(&grid, 10, tile.y + 5) == NONE32 && grid_at(&grid, tile.x + 5, GRID_TOP - 1) == NONE32);
    CHECK(grid_at(&grid, tile.x + 5, GRID_Y + 2 * PITCH_Y + 10) == 23);
    CHECK(grid_at(&grid, tile.x + 5, GRID_BOTTOM) == NONE32);
    /* Two rows and the top 46 of a third (thea1200-frontend.md 1.2). */
    CHECK(GRID_BOTTOM - (GRID_Y + 2 * PITCH_Y) == 46 && GRID_X + 6 * PITCH_X + TILE_W == 1280 - MARGIN_X);
}

void test_grid_reads_rows_shown_first(void)
{
    Sample sample;
    sample_open(&sample, "grid-want");
    PictureCache cache;
    char folder[450];
    snprintf(folder, sizeof folder, "%s/catalog", sample.folder);
    cache_open(&cache, &mem, &sample.catalog, folder);
    CHECK(cache_take_back(&cache, 1 << 20) == CACHE_OK);
    Grid grid = grid_of(&sample.ui, sample.library.count, 0);
    grid_want(&grid, &sample.library, &cache);
    /* All games: the sample's five games, of which Börje's Quest has no tile. */
    CHECK(sample.library.count == 5 && cache.wanted_count == 4);
    CHECK(!grid_complete(&grid, &sample.library, &cache));
    while (cache_busy(&cache))
        cache_step(&cache, 3);
    /* Agony, Cannon Fodder, Hard Drivin' and Zool have the slots 0, 1, 2, 4: 0 to 2 in one read. */
    CHECK(grid_complete(&grid, &sample.library, &cache) && cache.reads == 4 && cache.requests == 2);
    cache_close(&cache);
    sample_close(&sample);
}

static uint32_t heard_loaded, heard_unreadable;

static void heard(void *observer, int what, uint32_t slot)
{
    (void)observer, (void)slot;
    if (what == CACHE_LOADED)
        heard_loaded++;
    else
        heard_unreadable++;
}

void test_cache_reads_within_its_budget(void)
{
    Sample sample;
    sample_open(&sample, "cache");
    char folder[450];
    snprintf(folder, sizeof folder, "%s/catalog", sample.folder);
    PictureCache cache;
    uint32_t bytes = sample.catalog.tile_width * sample.catalog.tile_height * 2u;
    uint32_t used = mem.used;
    cache_open(&cache, &mem, &sample.catalog, folder);
    CHECK(cache_take_back(&cache, bytes * (CACHE_LEAST - 1)) == CACHE_NO_MEMORY && mem.used == used);
    CHECK(cache_take_back(&cache, bytes * 30) == CACHE_OK && cache.count == 30);
    listeners_add(&cache.listeners, (Listener){heard, NULL});
    heard_loaded = heard_unreadable = 0;
    /* 40 slots wanted, beyond the pack's: those can't be read; 30 are held, then reading stops. */
    uint32_t slots[40];
    for (uint32_t i = 0; i < 40; i++)
        slots[i] = i;
    cache_want(&cache, slots, 40);
    CHECK(cache_busy(&cache) && cache_step(&cache, 3) == 3 && heard_loaded == 3);
    /* Pixel (x, y) of the tile with key k is k × 256 + y × 16 + x; slot 0 has key 1. */
    const uint16_t *tile = cache_tile(&cache, 0);
    CHECK(tile && tile[0] == 256 && tile[1] == 257 && tile[sample.catalog.tile_width] == 256 + 16);
    while (cache_busy(&cache))
        cache_step(&cache, 3);
    CHECK(cache.reads == 30 && !cache_tile(&cache, 30) && !cache_failed(&cache, 30));
    CHECK(cache_failed(&cache, sample.catalog.tile_slots) && !cache_tile(&cache, sample.catalog.tile_slots));
    /* Other slots wanted: the tiles no longer wanted make room, the oldest first. */
    uint32_t again[] = {35, 0, 36};
    cache_want(&cache, again, 3);
    CHECK(cache_step(&cache, 3) == 2 && cache_tile(&cache, 0) && cache_failed(&cache, 35) && !cache_busy(&cache));
    /* Around a game: the memory goes, the wanted slots are read again after. */
    cache_give_back(&cache);
    CHECK(mem.used == used && !cache_tile(&cache, 0) && !cache_busy(&cache));
    CHECK(cache_take_back(&cache, bytes * 30) == CACHE_OK && cache_busy(&cache));
    while (cache_busy(&cache))
        cache_step(&cache, 3);
    CHECK(cache_tile(&cache, 0) && cache.reads == 35);
    /* The stick taken out: a read fails and the catalog is gone. */
    char path[500];
    snprintf(path, sizeof path, "%s/tiles.dat", folder);
    CHECK(truncate(path, 0) == 0);
    snprintf(path, sizeof path, "%s/catalog.hdr", folder);
    CHECK(remove(path) == 0);
    cache_want(&cache, slots + 1, 1);
    cache_step(&cache, 3);
    CHECK(heard_unreadable == 1 && cache_failed(&cache, 1) && !cache_busy(&cache));
    cache_close(&cache);
    sample_close(&sample);
}

void test_tabs_follow_the_catalog_and_fit(void)
{
    Sample sample;
    sample_open(&sample, "tabs");
    Ui *ui = &sample.ui;
    Tabs tabs;
    memset(&tabs, 0, sizeof tabs);
    tabs_set(&tabs, ui, &sample.library);
    /* Recent · Favourites · Genres · Folders · All · Browse by, then Menu; All games is current. */
    CHECK(tabs.count == 6 && tabs.trees[0] == 0 && tabs.trees[5] == 5 && tabs.current == 4);
    CHECK(tabs.bounds[0].x == MARGIN_X && tabs.bounds[1].x == tabs.bounds[0].x + tabs.bounds[0].w);
    CHECK(tabs.bounds[5].x + tabs.bounds[5].w < tabs.bounds[6].x && tabs.bounds[6].x + tabs.bounds[6].w == 1216);
    CHECK(tabs_nearest(&tabs, 1200) == 6 && tabs_nearest(&tabs, 0) == 0);
    /* A tree without a tab: Browse by stands in. */
    library_open_tree(&sample.library, 6);
    tabs_set_current(&tabs, ui, &sample.library);
    CHECK(tabs.current == 5);
    /* Keys and the mouse. */
    InputEvent event = {ROLE_LEFT, DEVICE_KEYBOARD, false, 0, 0, 0};
    CHECK(tabs_input(&tabs, ui, &event) == TABS_TAKEN && tabs.focus == 0);
    event.role = ROLE_DOWN;
    CHECK(tabs_input(&tabs, ui, &event) == TABS_DOWN);
    event = (InputEvent){ROLE_A, DEVICE_MOUSE, false, 0, (int16_t)(tabs.bounds[2].x + 3), (int16_t)(TABS_Y + 3)};
    CHECK(tabs_input(&tabs, ui, &event) == TABS_CHOSEN && tabs.focus == 2);
    /* Words too long for the bar: the last tabs go, Browse by stays. */
    sample.catalog.trees[2].tab = "Genres with a name much too long for the top bar of the THEA1200, which ends before Menu";
    tabs_set(&tabs, ui, &sample.library);
    CHECK(tabs.count < 6 && sample.catalog.trees[tabs.trees[tabs.count - 1]].kind == TREE_BROWSE_BY);
    CHECK(tabs.trees[0] == 0 && tabs.bounds[tabs.count - 1].x + tabs.bounds[tabs.count - 1].w <= 1173 - 16);
    sample_close(&sample);
}

void test_location_line_path_and_back(void)
{
    Sample sample;
    sample_open(&sample, "location");
    Ui *ui = &sample.ui;
    Library *library = &sample.library;
    LocationLine line;
    memset(&line, 0, sizeof line);
    line.focus = -1;
    /* All games, top level: the tree's name alone, no Back button, nothing to focus. */
    location_set(&line, ui, library);
    CHECK(line.count == 1 && !line.has_back && !location_has(&line, -1) && !location_has(&line, 0));
    CHECK(strstr(line.total, "5 games") != NULL);
    CHECK(location_above(&line, rect_make(GRID_X, GRID_Y, TILE_W, TILE_H)) == PATH_PARTS);
    /* Genres › Shooter › All: Back button, two focusable parts. */
    library_open_tree(library, 2);
    library_open_entry(library, 0);
    library_open_entry(library, 0);
    location_set(&line, ui, library);
    CHECK(line.has_back && line.count == 3 && strcmp(line.parts[2].text, "All") == 0);
    CHECK(line.parts[0].level == 0 && line.parts[1].level == 1 && location_has(&line, 1) && !location_has(&line, 2));
    CHECK(line.parts[0].bounds.x > line.back.bounds.x + line.back.bounds.w);
    CHECK(location_above(&line, rect_make(GRID_X, GRID_Y, TILE_W, TILE_H)) == -1);
    /* Keys: Right to the parts, not to the last one; A opens a level. */
    uint32_t level = 9;
    InputEvent event = {ROLE_RIGHT, DEVICE_KEYBOARD, false, 0, 0, 0};
    location_input(&line, ui, &event, &level);
    location_input(&line, ui, &event, &level);
    location_input(&line, ui, &event, &level);
    CHECK(line.focus == 1);
    event.role = ROLE_A;
    CHECK(location_input(&line, ui, &event, &level) == LOCATION_LEVEL && level == 1);
    event = (InputEvent){ROLE_A, DEVICE_MOUSE, false, 0, (int16_t)(line.back.bounds.x + 3), (int16_t)(LOCATION_Y + 3)};
    CHECK(location_input(&line, ui, &event, &level) == LOCATION_BACK && line.focus == -1);
    /* Too long: the parts next to the tree go behind "...", which opens the last level it hides. */
    sample.catalog.categories[0].name = "Shooters of every kind, horizontal and vertical, with a name far too long for "
                                        "the location line of the Library, which ends 32 before the count of games";
    location_set(&line, ui, library);
    CHECK(line.count == 3 && (uint8_t)line.parts[1].text[0] == FONT_ELLIPSIS && line.parts[1].level == 1);
    /* And the last part is cut when that is not enough. */
    library_back(library);
    location_set(&line, ui, library);
    CHECK(line.count == 2 && line.parts[1].bounds.x + line.parts[1].bounds.w <= 1216 - 32);
    sample_close(&sample);
}

void test_cache_reads_slots_that_follow_in_one_read(void)
{
    Sample sample;
    sample_open(&sample, "cache-run");
    char folder[450];
    snprintf(folder, sizeof folder, "%s/catalog", sample.folder);
    PictureCache cache;
    uint32_t bytes = sample.catalog.tile_width * sample.catalog.tile_height * 2u;
    cache_open(&cache, &mem, &sample.catalog, folder);
    CHECK(cache_take_back(&cache, bytes * (CACHE_MOST + CACHE_RUN)) == CACHE_OK && cache.run != NULL);
    uint32_t slots[] = {5, 6, 7, 8, 2, 9};
    cache_want(&cache, slots, 6);
    /* 5 to 7 at once, then 8 alone (2 does not follow it), 2 alone, 9 alone. */
    CHECK(cache_step(&cache, 3) == 3 && cache.requests == 1);
    CHECK(cache_step(&cache, 3) == 3 && cache.requests == 4);
    /* Each in its own tile: slot s has key s + 1. */
    for (uint32_t i = 0; i < 6; i++) {
        const uint16_t *tile = cache_tile(&cache, slots[i]);
        CHECK(tile && tile[0] == (slots[i] + 1) * 256 && tile[1] == (slots[i] + 1) * 256 + 1);
    }
    CHECK(!cache_busy(&cache));
    /* Without room for the run, one read per tile. */
    cache_close(&cache);
    cache_open(&cache, &mem, &sample.catalog, folder);
    CHECK(cache_take_back(&cache, bytes * CACHE_LEAST) == CACHE_OK && cache.run == NULL);
    cache_want(&cache, slots, 3);
    CHECK(cache_step(&cache, 3) == 3 && cache.requests == 3);
    cache_close(&cache);
    sample_close(&sample);
}
