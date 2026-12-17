#include "ui/screen/library.h"

#include "base/clock.h"
#include "ui/app.h"

#include <string.h>

/* Gives the focus to area; an empty grid leaves it on the current tree's tab. */
static void library_screen_set_area(LibraryScreen *page, uint8_t area)
{
    Ui *ui = app_ui(page->app);
    if (area == AREA_GRID && page->grid.count == 0) {
        area = AREA_TABS;
        tabs_set_focus(&page->tabs, ui, page->tabs.current < page->tabs.count ? page->tabs.current : 0);
    }
    page->area = area;
    tabs_set_active(&page->tabs, ui, area == AREA_TABS);
    location_set_active(&page->location, ui, area == AREA_LOCATION);
    grid_set_active(&page->grid, ui, area == AREA_GRID);
}

/* HOME, B at the top of a tree: the focus to the current tree's tab. */
static void library_screen_to_tab(LibraryScreen *page)
{
    tabs_set_focus(&page->tabs, app_ui(page->app), page->tabs.current < page->tabs.count ? page->tabs.current : 0);
    library_screen_set_area(page, AREA_TABS);
}

/* Records when the tiles of the view are all shown: the first time after start in the log, later
   as the time after opening (thea1200-frontend.md 1.5). */
static void library_screen_check_tiles(LibraryScreen *page)
{
    if (!page->opened || !grid_complete(&page->grid, page->library, page->cache))
        return;
    App *app = page->app;
    if (page->started)
        app_add_time(app, TIME_TILES, clock_ms() - page->opened);
    else {
        const PictureCache *cache = page->cache;
        log_add(&app->log, "library: tiles shown; %lu read in %lu reads of %lu ms, the longest %lu ms",
            (unsigned long)cache->reads, (unsigned long)cache->requests, (unsigned long)cache->read_ms,
            (unsigned long)cache->read_most);
    }
    page->opened = 0;
    page->started = true;
}

static void library_screen_heard(void *observer, int what, uint32_t index)
{
    LibraryScreen *page = observer;
    Ui *ui = app_ui(page->app);
    if (what == LIBRARY_ENTRY_CHANGED) {
        grid_change(&page->grid, ui, index);
        return;
    }
    tabs_set_current(&page->tabs, ui, page->library);
    location_set(&page->location, ui, page->library);
    grid_set(&page->grid, ui, page->library->count, index);
    marquee_set(&page->marquee, ui, page->library);
    grid_want(&page->grid, page->library, page->cache);
    page->moved = page->app->input.now;
    page->opened = clock_ms() | 1; /* never 0, which means shown */
    app_time(page->app, TIME_OPEN);
    if (page->area == AREA_GRID && page->grid.count == 0)
        library_screen_set_area(page, AREA_GRID);
}

static void library_screen_loaded(void *observer, int what, uint32_t slot)
{
    LibraryScreen *page = observer;
    if (what == CACHE_UNREADABLE) {
        app_show_message(page->app, MESSAGE_UNREADABLE, NULL, 0);
        return;
    }
    grid_change_slot(&page->grid, app_ui(page->app), page->library, slot);
    library_screen_check_tiles(page);
}

/* Focuses entry index of the grid; the Library and the marquee follow. */
static void library_screen_focus(LibraryScreen *page, uint32_t index, bool slide)
{
    App *app = page->app;
    Ui *ui = app_ui(app);
    if (index >= page->grid.count || index == page->grid.focus)
        return;
    bool scrolled = grid_set_focus(&page->grid, ui, index, slide, app->input.now);
    library_set_focus(page->library, index);
    marquee_set(&page->marquee, ui, page->library);
    if (scrolled)
        grid_want(&page->grid, page->library, page->cache);
    page->moved = app->input.now;
    app_time(app, !scrolled ? TIME_FOCUS : page->grid.offset ? TIME_FRAME : TIME_SCROLL);
}

/* A on the focused tile: a category one level down, a game its Details. */
static void library_screen_open_focused(LibraryScreen *page)
{
    Library *library = page->library;
    if (library->count == 0)
        return;
    Entry entry = library_entry(library, library->focus);
    if (entry.kind == ENTRY_GAME)
        app_show_details(page->app, entry.index);
    else
        library_open_entry(library, library->focus);
}

/* The game with the focus, NONE32 for a category or none. */
static uint32_t library_screen_game(const LibraryScreen *page)
{
    const Library *library = page->library;
    Entry entry = library->count ? library_entry(library, library->focus) : (Entry){0, ENTRY_ALL};
    return entry.kind == ENTRY_GAME ? entry.index : NONE32;
}

/* A on an item of the top bar. */
static void library_screen_choose_tab(LibraryScreen *page, uint8_t item)
{
    if (item == page->tabs.count) {
        app_open_menu(page->app, library_screen_game(page));
        return;
    }
    uint16_t tree = page->tabs.trees[item];
    if (page->library->catalog->trees[tree].kind == TREE_BROWSE_BY)
        view_open(&page->view, page->app, page);
    else
        library_screen_open_tree(page, tree);
}

void library_screen_open_tree(LibraryScreen *page, uint16_t tree)
{
    library_open_tree(page->library, tree);
    library_screen_set_area(page, AREA_GRID);
}

/* One level up from the location line; the focus stays on its item while that is still there. */
static void library_screen_climb(LibraryScreen *page, bool back, uint32_t level)
{
    if (back && !library_back(page->library)) {
        library_screen_to_tab(page);
        return;
    }
    if (!back)
        library_open_level(page->library, level);
    if (!location_has(&page->location, page->location.focus))
        library_screen_set_area(page, AREA_GRID);
}

/* Up from the first row: the item of the location line straight above the tile, else the nearest
   item of the top bar (ux.md 2.1). */
static void library_screen_leave_grid(LibraryScreen *page)
{
    Ui *ui = app_ui(page->app);
    Rect tile = grid_tile(&page->grid, page->grid.focus);
    int item = location_above(&page->location, tile);
    if (item != PATH_PARTS) {
        location_set_focus(&page->location, ui, item);
        library_screen_set_area(page, AREA_LOCATION);
        return;
    }
    tabs_set_focus(&page->tabs, ui, tabs_nearest(&page->tabs, tile.x + tile.w / 2));
    library_screen_set_area(page, AREA_TABS);
}

/* Pointing focuses what is under the pointer, a click activates it. A tile of the row that only
   peeks focuses on a click, which scrolls it into view. */
static void library_screen_mouse(LibraryScreen *page, const InputEvent *event)
{
    Ui *ui = app_ui(page->app);
    TabsAction tab = tabs_input(&page->tabs, ui, event);
    if (tab != TABS_IGNORED) {
        library_screen_set_area(page, AREA_TABS);
        if (tab == TABS_CHOSEN)
            library_screen_choose_tab(page, page->tabs.focus);
        return;
    }
    uint32_t level;
    LocationAction at = location_input(&page->location, ui, event, &level);
    if (at != LOCATION_IGNORED) {
        library_screen_set_area(page, AREA_LOCATION);
        if (at == LOCATION_BACK || at == LOCATION_LEVEL)
            library_screen_climb(page, at == LOCATION_BACK, level);
        return;
    }
    uint32_t index = grid_at(&page->grid, event->x, event->y);
    if (index == NONE32)
        return;
    Rect tile = grid_tile(&page->grid, index);
    bool whole = tile.y >= GRID_TOP && tile.y + tile.h <= GRID_BOTTOM;
    if (!whole && event->role == ROLE_POINT)
        return;
    library_screen_set_area(page, AREA_GRID);
    library_screen_focus(page, index, true);
    if (whole && event->role == ROLE_A)
        library_screen_open_focused(page);
}

static void library_screen_input(Screen *screen, App *app, const InputEvent *event)
{
    LibraryScreen *page = (LibraryScreen *)screen;
    Library *library = page->library;
    Ui *ui = app_ui(app);
    uint32_t game = library_screen_game(page), level;
    switch (event->role) {
    case ROLE_X:
        view_open(&page->view, app, page);
        return;
    case ROLE_MENU:
        app_open_menu(app, game);
        return;
    case ROLE_HOME:
        if (page->area == AREA_TABS && page->tabs.focus == page->tabs.current)
            library_screen_set_area(page, AREA_GRID);
        else
            library_screen_to_tab(page);
        return;
    case ROLE_FAVOURITE:
        if (game != NONE32)
            app_toggle_favourite(app, game);
        return;
    case ROLE_L:
    case ROLE_R:
    case ROLE_LETTER:
        if (library->count == 0)
            return;
        library_screen_set_area(page, AREA_GRID);
        library_screen_focus(page, event->role == ROLE_LETTER ? library_letter(library, event->letter)
            : library_jump(library, library->focus, event->role == ROLE_R ? 1 : -1), !event->repeat);
        return;
    case ROLE_WHEEL: {
        int32_t target = (int32_t)page->grid.focus + event->y * COLUMNS;
        if (library->count == 0)
            return;
        library_screen_set_area(page, AREA_GRID);
        library_screen_focus(page, target < 0 ? page->grid.focus % COLUMNS
            : (uint32_t)target >= library->count ? library->count - 1 : (uint32_t)target, true);
        return;
    }
    case ROLE_B:
        if (page->area == AREA_TABS)
            library_screen_set_area(page, AREA_GRID);
        else if (page->area == AREA_LOCATION)
            library_screen_climb(page, true, 0);
        else if (!library_back(library))
            library_screen_to_tab(page);
        return;
    default:
        break;
    }
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        library_screen_mouse(page, event);
        return;
    }
    if (page->area == AREA_TABS) {
        TabsAction action = tabs_input(&page->tabs, ui, event);
        if (action == TABS_CHOSEN)
            library_screen_choose_tab(page, page->tabs.focus);
        else if (action == TABS_DOWN)
            library_screen_set_area(page, AREA_GRID);
    } else if (page->area == AREA_LOCATION) {
        switch (location_input(&page->location, ui, event, &level)) {
        case LOCATION_BACK:
        case LOCATION_LEVEL:
            library_screen_climb(page, page->location.focus == -1, level);
            break;
        case LOCATION_UP:
            library_screen_to_tab(page);
            break;
        case LOCATION_DOWN:
            library_screen_set_area(page, AREA_GRID);
            break;
        default:
            break;
        }
    } else if (event->role == ROLE_A)
        library_screen_open_focused(page);
    else if (event->role >= ROLE_UP && event->role <= ROLE_RIGHT) {
        uint32_t target = grid_target(&page->grid, event->role);
        if (target == NONE32)
            library_screen_leave_grid(page);
        else
            library_screen_focus(page, target, !event->repeat);
    }
}

/* What an empty view shows in the grid's place (thea1200-frontend.md 1.1). */
static void library_screen_empty(const LibraryScreen *page, Ui *ui)
{
    const Library *library = page->library;
    const Fonts *fonts = ui->fonts;
    uint8_t kind = library->tree == NONE16 ? TREE_BROWSE_BY : library->catalog->trees[library->tree].kind;
    const char *headline = kind == TREE_FAVOURITES ? "No favourites yet" : kind == TREE_RECENT ? "Nothing played yet"
        : "No games here";
    const char *text = kind == TREE_FAVOURITES ? "Mark a game with the star on its page" : "";
    int y = 330;
    const Font *font = &fonts->title;
    for (int i = 0; i < 2; i++, y += fonts->title.line + 12, font = &fonts->body, headline = text) {
        int width = (int)font_width(font, headline, (uint32_t)strlen(headline));
        width = width < 1280 - 2 * MARGIN_X ? width : 1280 - 2 * MARGIN_X;
        canvas_text_fit(ui->canvas, font, (1280 - width) / 2, y, headline, width, i ? COLOUR_TEXT_DIM : COLOUR_TEXT);
    }
}

static void library_screen_draw(Screen *screen, Ui *ui)
{
    LibraryScreen *page = (LibraryScreen *)screen;
    grid_draw(&page->grid, ui, page->library, page->cache);
    if (page->grid.count == 0 && rect_overlaps(ui->canvas->clip, grid_area()))
        library_screen_empty(page, ui);
    marquee_draw(&page->marquee, ui);
    location_draw(&page->location, ui);
    tabs_draw(&page->tabs, ui, page->library);
}

static uint32_t library_screen_hints(Screen *screen, Hint *hints)
{
    LibraryScreen *page = (LibraryScreen *)screen;
    const Library *library = page->library;
    uint32_t count = 0;
    if (page->area == AREA_GRID)
        hints[count++] = (Hint){ROLE_A, 0, library_screen_game(page) != NONE32 ? "Details" : "Open"};
    else if (page->area == AREA_LOCATION)
        hints[count++] = (Hint){ROLE_A, 0, page->location.focus == -1 ? "Back" : "Open"};
    else
        hints[count++] = (Hint){ROLE_A, 0, page->tabs.focus == page->tabs.count ? "Menu" : "Open"};
    if (library->category != NONE16 && page->area != AREA_TABS)
        hints[count++] = (Hint){ROLE_B, 0, "Back"};
    hints[count++] = (Hint){ROLE_X, 0, "Browse by"};
    if (page->area == AREA_GRID && library->section_count > 1)
        hints[count++] = (Hint){ROLE_L, ROLE_R, "Jump"};
    hints[count++] = (Hint){ROLE_MENU, 0, "Menu"};
    return count;
}

static void library_screen_tick(Screen *screen, App *app, uint32_t now)
{
    LibraryScreen *page = (LibraryScreen *)screen;
    if (page->grid.offset) {
        grid_tick(&page->grid, app_ui(app), now);
        app_time(app, TIME_FRAME);
        app->animating = page->grid.offset != 0;
    }
    library_screen_check_tiles(page);
    /* The session is written when the focus has rested 5 s elsewhere (3.7). */
    Session session = library_session(page->library);
    const Session *saved = &page->saved;
    if (now - page->moved >= 5000 && (session.tree != saved->tree || session.category != saved->category
        || session.all != saved->all || session.focused_category != saved->focused_category
        || session.focused_game != saved->focused_game)) {
        state_set_session(page->library->state, &session);
        state_save(page->library->state);
        page->saved = session;
    }
}

static const ScreenKind library_kind = {library_screen_input, library_screen_draw, library_screen_hints,
    library_screen_tick, NULL, 0};

void library_screen_open(LibraryScreen *page, App *app)
{
    memset(page, 0, sizeof *page);
    page->screen.kind = &library_kind;
    page->screen.bounds = rect_make(0, 0, 1280, 720);
    page->app = app;
    page->library = &app->library;
    page->cache = &app->cache;
    Ui *ui = app_ui(app);
    Library *library = page->library;
    tabs_set(&page->tabs, ui, library);
    location_set(&page->location, ui, library);
    grid_set(&page->grid, ui, library->count, library->focus);
    marquee_set(&page->marquee, ui, library);
    grid_want(&page->grid, library, page->cache);
    library_screen_set_area(page, AREA_GRID);
    listeners_add(&library->listeners, (Listener){library_screen_heard, page});
    listeners_add(&page->cache->listeners, (Listener){library_screen_loaded, page});
    page->saved = library_session(library);
    page->moved = app->input.now;
    page->opened = clock_ms() | 1;
}

void library_screen_close(LibraryScreen *page)
{
    listeners_remove(&page->library->listeners, page);
    listeners_remove(&page->cache->listeners, page);
}
