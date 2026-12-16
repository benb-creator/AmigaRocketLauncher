#define _XOPEN_SOURCE 700

#include "check.h"
#include "scripted.h"

#include "base/file.h"
#include "host/display_memory.h"
#include "ui/app.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Raw keys of the Amiga keyboard. */
enum { KEY_D = 0x22, TAB = 0x42, RETURN = 0x44, ESC = 0x45, UP = 0x4C, DOWN = 0x4D, RIGHT = 0x4E, LEFT = 0x4F, F4 = 0x53 };

static const DisplayKind *const memory[] = {&display_memory, NULL};

static void alert(const char *headline, const char *text, const char *button)
{
    (void)headline, (void)text, (void)button;
}

typedef struct {
    App *app;
    Mem mem;
    Script script;
    uint32_t at; /* time of the next key */
} Run;

static void run_open(Run *run, const char *folder)
{
    mem_init(&run->mem, UINT32_MAX);
    script_init(&run->script);
    run->at = 1000;
    run->app = calloc(1, sizeof *run->app);
    AppSetup setup = {memory, &run->script.source, folder, 10 << 20, "host", alert, stdout};
    CHECK(app_open(run->app, &run->mem, &setup));
}

static void run_close(Run *run)
{
    app_close(run->app);
    free(run->app);
    CHECK(run->mem.used == 0);
}

/* Presses and releases keys one after the other, then runs the loop until they are taken. */
static void run_keys(Run *run, const uint8_t *keys, uint32_t count)
{
    for (uint32_t i = 0; i < count; i++, run->at += 100) {
        script_key(&run->script, run->at, keys[i], true, keys[i] == KEY_D ? 'd' : 0, keys[i] == KEY_D ? QUALIFIER_CTRL : 0);
        script_key(&run->script, run->at + 50, keys[i], false, 0, 0);
    }
    for (int i = 0; i < 200 && run->app->running && run->script.next < run->script.count; i++)
        app_step(run->app, app_busy(run->app) ? 20 : 500);
}

/* The pointer at x, y; clicked when click. */
static void run_mouse(Run *run, int x, int y, bool click)
{
    script_add(&run->script, run->at, (RawEvent){RAW_MOVE, 0, 0, 0, (int16_t)x, (int16_t)y});
    if (click) {
        script_add(&run->script, run->at + 10, (RawEvent){RAW_BUTTON_DOWN, 0, 0, 0, (int16_t)x, (int16_t)y});
        script_add(&run->script, run->at + 20, (RawEvent){RAW_BUTTON_UP, 0, 0, 0, (int16_t)x, (int16_t)y});
    }
    run->at += 100;
    run_keys(run, NULL, 0);
}

void test_page_tabs_categories_and_back(void)
{
    Run run;
    run_open(&run, script_folder("page", false));
    LibraryScreen *page = &run.app->library_screen;
    Library *library = &run.app->library;
    CHECK(page->area == AREA_GRID && library->tree == 4 && page->tabs.current == 4 && page->grid.active);
    /* HOME to the current tree's tab, Left twice to Genres, A: its top level, focus on the first tile. */
    run_keys(&run, (const uint8_t[]){TAB, LEFT, LEFT, RETURN}, 4);
    CHECK(library->tree == 2 && page->area == AREA_GRID && page->grid.count == 4 && page->grid.focus == 0);
    CHECK(page->tabs.current == 2 && !page->tabs.active && !page->location.has_back);
    CHECK(strcmp(page->marquee.title, "Shooter") == 0 && strstr(page->marquee.facts, "2 games") != NULL
        && strstr(page->marquee.facts, "2 sub-categories") != NULL);
    /* A on Shooter: one level down, with the Back button. */
    run_keys(&run, (const uint8_t[]){RETURN}, 1);
    CHECK(library->category == 0 && page->grid.count == 3 && page->location.has_back && page->location.count == 2);
    /* Right to Horizontal, B: one level up, focus on Shooter. */
    run_keys(&run, (const uint8_t[]){RIGHT, ESC}, 2);
    CHECK(library->category == NONE16 && page->grid.focus == 0 && page->area == AREA_GRID);
    /* B at the top: to the tab; B again: back to the grid. */
    run_keys(&run, (const uint8_t[]){ESC}, 1);
    CHECK(page->area == AREA_TABS && page->tabs.focus == 2 && page->tabs.active);
    run_keys(&run, (const uint8_t[]){ESC}, 1);
    CHECK(page->area == AREA_GRID);
    /* Into Shooter, Up to the Back button straight above, A climbs; at the top the focus is in the
       grid again, on Shooter. */
    run_keys(&run, (const uint8_t[]){RETURN, UP}, 2);
    CHECK(page->area == AREA_LOCATION && page->location.focus == -1 && page->location.back.focused);
    run_keys(&run, (const uint8_t[]){RETURN}, 1);
    CHECK(library->category == NONE16 && page->area == AREA_GRID && page->grid.focus == 0);
    /* Up from the first row at the top level: the nearest tab; Down: back to the grid. */
    run_keys(&run, (const uint8_t[]){UP}, 1);
    CHECK(page->area == AREA_TABS && page->tabs.focus == 0);
    run_keys(&run, (const uint8_t[]){DOWN}, 1);
    CHECK(page->area == AREA_GRID);
    CHECK(run.app->times[TIME_OPEN].count >= 3 && run.app->times[TIME_FOCUS].count >= 1);
    run_close(&run);
}

void test_page_view_panel_browse_by(void)
{
    Run run;
    run_open(&run, script_folder("page-view", false));
    LibraryScreen *page = &run.app->library_screen;
    Library *library = &run.app->library;
    /* X: Browse by, every tree but Browse by itself, focus on the current one, All games. */
    run_keys(&run, (const uint8_t[]){F4}, 1);
    CHECK(app_top(run.app) == &page->view.screen && page->view.panel.count == 7 && page->view.panel.focus == 4);
    CHECK(page->view.panel.rows[4].flags & ROW_TICKED);
    /* Down to Years, A: its top level, the panel closed, focus in the grid. */
    run_keys(&run, (const uint8_t[]){DOWN, RETURN}, 2);
    CHECK(app_top(run.app) == &page->screen && library->tree == 6 && page->grid.count == 2 && page->area == AREA_GRID);
    /* Years has no tab: Browse by stands in. Its tab opens the panel, B closes it, the tab keeps the focus. */
    CHECK(page->tabs.current == 5);
    run_keys(&run, (const uint8_t[]){TAB, RETURN}, 2);
    CHECK(app_top(run.app) == &page->view.screen && page->view.panel.focus == 5);
    run_keys(&run, (const uint8_t[]){ESC}, 1);
    CHECK(app_top(run.app) == &page->screen && page->area == AREA_TABS && page->tabs.focus == 5 && library->tree == 6);
    run_close(&run);
}

void test_page_follows_the_mouse(void)
{
    Run run;
    run_open(&run, script_folder("page-mouse", false));
    LibraryScreen *page = &run.app->library_screen;
    Library *library = &run.app->library;
    Rect genres = page->tabs.bounds[2];
    run_mouse(&run, genres.x + 5, genres.y + 5, false);
    CHECK(page->area == AREA_TABS && page->tabs.focus == 2 && library->tree == 4);
    run_mouse(&run, genres.x + 5, genres.y + 5, true);
    CHECK(library->tree == 2 && page->area == AREA_GRID);
    /* Pointing at Racing focuses it; a click opens it: Hard Drivin', which can't start. */
    Rect racing = grid_tile(&page->grid, 1);
    run_mouse(&run, racing.x + 5, racing.y + 5, false);
    CHECK(page->grid.focus == 1 && strcmp(page->marquee.title, "Racing") == 0);
    run_mouse(&run, racing.x + 5, racing.y + 5, true);
    CHECK(library->category == 1 && strncmp(page->marquee.facts, "Can't start on THEA1200", 23) == 0);
    /* The Back button. */
    Rect back = page->location.back.bounds;
    run_mouse(&run, back.x + 3, back.y + 3, true);
    CHECK(library->category == NONE16 && page->grid.focus == 1 && page->area == AREA_GRID);
    run_close(&run);
}

void test_page_letters_and_favourites(void)
{
    Run run;
    run_open(&run, script_folder("page-letters", false));
    LibraryScreen *page = &run.app->library_screen;
    Library *library = &run.app->library;
    /* A letter key jumps to its section: H, Hard Drivin'. */
    script_key(&run.script, run.at, 0x25, true, 'h', 0);
    run.at += 100;
    run_keys(&run, NULL, 0);
    CHECK(page->grid.focus == 3 && strcmp(page->marquee.title, "Hard Drivin'") == 0);
    /* Favourites holds Cannon Fodder; Ctrl+D there takes it out: the empty list, the focus on its tab. */
    run_keys(&run, (const uint8_t[]){TAB, LEFT, LEFT, LEFT, RETURN}, 5);
    CHECK(library->tree == 1 && library->count == 1 && page->area == AREA_GRID);
    run_keys(&run, (const uint8_t[]){KEY_D}, 1);
    CHECK(library->count == 0 && page->area == AREA_TABS && page->tabs.focus == 1 && page->grid.count == 0);
    run_close(&run);
}

void test_page_saves_and_restores_the_session(void)
{
    Run run;
    const char *name = "page-session";
    run_open(&run, script_folder(name, false));
    /* Genres › Shooter, focus on Run and gun. */
    run_keys(&run, (const uint8_t[]){TAB, LEFT, LEFT, RETURN, RETURN, RIGHT, RIGHT}, 7);
    CHECK(run.app->library.category == 0 && run.app->library.focus == 2);
    /* Written when the focus has rested 5 s. */
    char path[400];
    snprintf(path, sizeof path, "%s/state.dat", run.app->state_folder);
    CHECK(!file_exists(path));
    for (int i = 0; i < 12; i++)
        app_step(run.app, 500);
    CHECK(file_exists(path) && run.app->state.session.tree == 2 && run.app->state.session.category == 0
        && run.app->state.session.focused_category == 5);
    run_close(&run);
    run_open(&run, script_folder(name, false));
    LibraryScreen *page = &run.app->library_screen;
    CHECK(run.app->library.tree == 2 && run.app->library.category == 0 && page->grid.focus == 2);
    CHECK(page->location.has_back && page->area == AREA_GRID && strcmp(page->marquee.title, "Run and gun") == 0);
    run_close(&run);
}

void test_page_stick_taken_out(void)
{
    Run run;
    const char *folder = script_folder("page-gone", false);
    char path[400];
    run_open(&run, folder);
    snprintf(path, sizeof path, "%s/catalog/tiles.dat", folder);
    CHECK(truncate(path, 0) == 0);
    snprintf(path, sizeof path, "%s/catalog/catalog.hdr", folder);
    CHECK(remove(path) == 0);
    app_step(run.app, 20);
    CHECK(app_top(run.app) == &run.app->message.screen && run.app->message.kind == MESSAGE_UNREADABLE);
    CHECK(!app_busy(run.app));
    /* Try again: still no stick. */
    run_keys(&run, (const uint8_t[]){RETURN}, 1);
    CHECK(app_top(run.app) == &run.app->message.screen && run.app->message.kind == MESSAGE_NO_CATALOG);
    run_close(&run);
}

void test_page_opens_details_and_takes_home_back(void)
{
    Run run;
    run_open(&run, script_folder("page-details", false));
    LibraryScreen *page = &run.app->library_screen;
    /* A on Agony: Details over the page; B: the Library as it was. */
    run_keys(&run, (const uint8_t[]){RETURN}, 1);
    CHECK(app_top(run.app) == &run.app->details.screen && run.app->details.game == 0);
    run_keys(&run, (const uint8_t[]){ESC}, 1);
    CHECK(app_top(run.app) == &page->screen && page->area == AREA_GRID && page->grid.focus == 0);
    /* HOME on Details: Details closes and the Library takes HOME, the focus on the current tree's tab. */
    run_keys(&run, (const uint8_t[]){RIGHT, RETURN, TAB}, 3);
    CHECK(app_top(run.app) == &page->screen && page->area == AREA_TABS && page->tabs.focus == page->tabs.current);
    CHECK(page->grid.focus == 1);
    run_close(&run);
}
