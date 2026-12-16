#define _POSIX_C_SOURCE 200809L

#include "check.h"

#include "logic/library.h"

#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

/* The samples of stick-catalog.md 9. Games: 0 Agony (101), 1 Börje's Quest (102), 2 Cannon
   Fodder (103, favourite, recent rank 1), 3 Hard Drivin' (104), 4 Lodz Demo (105, recent rank
   2), 5 Zool (106). Trees: 0 Recent, 1 Favourites, 2 Genres, 3 Folders, 4 All games, 5 Browse
   by, 6 Years, 7 Can't start. Categories: 0 Shooter (4 Horizontal, 5 Run and gun), 1 Racing,
   2 Platform, 3 Genre not known; 6 Games (8 A, 9 B, 10 C, 11 H; own: Zool), 7 Demos; 12 1980s
   (14 1989), 13 1990s (15 1992, 16 1993). */
#define SAMPLE "tests/fixtures/catalog"
#define STATE "tests/fixtures/state/state.dat"

typedef struct {
    Mem mem;
    Catalog catalog;
    State state;
    Library library;
    uint32_t calls, what, index; /* the last listener call */
} Fixture;

static void fixture_heard(void *observer, int what, uint32_t index)
{
    Fixture *fixture = observer;
    fixture->calls++;
    fixture->what = (uint32_t)what;
    fixture->index = index;
}

/* The sample catalog with the sample state (with_state) or an empty one, in folder name. */
static void fixture_open(Fixture *fixture, const char *name, bool with_state)
{
    memset(fixture, 0, sizeof *fixture);
    mem_init(&fixture->mem, 1 << 22);
    CatalogFault fault;
    CHECK(catalog_open(&fixture->catalog, &fixture->mem, SAMPLE, &fault) == CATALOG_OK);
    char dir[512];
    snprintf(dir, sizeof dir, "%s", test_path(name));
    mkdir(dir, 0755);
    if (with_state) {
        char path[600];
        uint8_t data[256];
        FILE *from = fopen(STATE, "rb");
        snprintf(path, sizeof path, "%s/state.dat", dir);
        FILE *to = fopen(path, "wb");
        CHECK(from && to);
        if (from && to)
            fwrite(data, 1, fread(data, 1, sizeof data, from), to);
        if (from)
            fclose(from);
        if (to)
            fclose(to);
    }
    state_open(&fixture->state, &fixture->mem, dir, fixture->catalog.created);
    CHECK(library_open(&fixture->library, &fixture->catalog, &fixture->state, &fixture->mem));
    listeners_add(&fixture->library.listeners, (Listener){fixture_heard, fixture});
}

static void fixture_close(Fixture *fixture)
{
    library_close(&fixture->library);
    state_close(&fixture->state);
    catalog_close(&fixture->catalog);
    CHECK(fixture->mem.used == 0);
}

/* Whether entry i of the view is of kind with index. */
static bool is(const Library *library, uint32_t i, uint8_t kind, uint32_t index)
{
    Entry entry = library_entry(library, i);
    return i < library->count && entry.kind == kind && entry.index == index;
}

void test_library_trees_tabs_and_browse_by(void)
{
    Fixture f;
    fixture_open(&f, "library-trees", false);
    Library *l = &f.library;
    /* Recent, Favourites, Genres, Folders, All, Browse by. */
    CHECK(l->tab_count == 6 && l->tabs[0] == 0 && l->tabs[4] == 4 && l->tabs[5] == 5);
    /* Every tree but Browse by. */
    CHECK(l->list_count == 7 && l->listed[4] == 4 && l->listed[5] == 6 && l->listed[6] == 7);
    /* The first start is in All games: games in title order, Lodz Demo is no game. */
    CHECK(l->tree == 4 && l->category == NONE16 && l->count == 5 && l->focus == 0);
    CHECK(is(l, 0, ENTRY_GAME, 0) && is(l, 3, ENTRY_GAME, 3) && is(l, 4, ENTRY_GAME, 5));
    CHECK(library_game_total(l) == 5);
    /* Browse by is no tree to open. */
    CHECK(!library_open_tree(l, 5) && !library_open_tree(l, 8) && l->tree == 4);
    CHECK(f.calls == 0);
    fixture_close(&f);
}

void test_library_order_of_a_node(void)
{
    Fixture f;
    fixture_open(&f, "library-order", false);
    Library *l = &f.library;
    /* The top of a tree: its categories, no "All" tile. */
    CHECK(library_open_tree(l, 2));
    CHECK(f.calls == 1 && f.what == LIBRARY_VIEW_REPLACED && f.index == 0);
    CHECK(l->count == 4 && is(l, 0, ENTRY_CATEGORY, 0) && is(l, 3, ENTRY_CATEGORY, 3));
    CHECK(library_game_total(l) == 5);
    /* Folders > Games: "All", the letters, then its own game. */
    CHECK(library_open_tree(l, 3) && library_open_entry(l, 0));
    CHECK(l->category == 6 && l->count == 6 && l->focus == 0);
    CHECK(is(l, 0, ENTRY_ALL, 6) && is(l, 1, ENTRY_CATEGORY, 8) && is(l, 4, ENTRY_CATEGORY, 11));
    CHECK(is(l, 5, ENTRY_GAME, 5));
    CHECK(library_game_total(l) == 5);
    /* Inside its "All" tile: every game below it. */
    CHECK(library_open_entry(l, 0) && l->all && l->count == 5);
    CHECK(is(l, 0, ENTRY_GAME, 0) && is(l, 4, ENTRY_GAME, 5));
    /* A game opens nothing. */
    CHECK(!library_open_entry(l, 2) && !library_open_entry(l, 99));
    /* A category without children: its games, no "All". */
    CHECK(library_open_tree(l, 6) && library_open_entry(l, 1) && library_open_entry(l, 2));
    CHECK(l->category == 16 && l->count == 1 && is(l, 0, ENTRY_GAME, 2));
    CHECK(library_game_total(l) == 1);
    fixture_close(&f);
}

void test_library_back_and_the_path(void)
{
    Fixture f;
    fixture_open(&f, "library-back", false);
    Library *l = &f.library;
    uint16_t path[8];
    CHECK(library_open_tree(l, 2) && library_open_entry(l, 0)); /* Shooter */
    CHECK(library_open_entry(l, 2));                            /* Run and gun */
    CHECK(library_path(l, path, 8) == 2 && path[0] == 0 && path[1] == 5);
    /* Only the deepest when the room is short. */
    CHECK(library_path(l, path, 1) == 1 && path[0] == 5);
    /* Back: the focus is on the tile the way down went through. */
    CHECK(library_back(l) && l->category == 0 && l->focus == 2 && is(l, 2, ENTRY_CATEGORY, 5));
    CHECK(f.index == 2);
    CHECK(library_open_entry(l, 0) && l->all);
    CHECK(library_path(l, path, 8) == 1 && path[0] == 0);
    CHECK(library_back(l) && !l->all && l->focus == 0 && is(l, 0, ENTRY_ALL, 0));
    CHECK(library_back(l) && l->category == NONE16 && l->focus == 0 && is(l, 0, ENTRY_CATEGORY, 0));
    CHECK(library_path(l, path, 8) == 0);
    /* At the top only the tabs are above. */
    uint32_t calls = f.calls;
    CHECK(!library_back(l) && f.calls == calls);
    /* A part of the path: Years > 1990s > 1992, then the tree's name. */
    CHECK(library_open_tree(l, 6) && library_open_entry(l, 1) && library_open_entry(l, 1));
    CHECK(library_path(l, path, 8) == 2 && path[0] == 13 && path[1] == 15);
    library_open_level(l, 0);
    CHECK(l->category == NONE16 && l->focus == 1 && is(l, 1, ENTRY_CATEGORY, 13));
    /* Level 1 from inside an "All" tile is the category itself. */
    CHECK(library_open_entry(l, 1) && library_open_entry(l, 0) && l->all);
    calls = f.calls;
    library_open_level(l, 2);
    CHECK(f.calls == calls && l->all);
    library_open_level(l, 1);
    CHECK(!l->all && l->category == 13 && l->focus == 0 && f.calls == calls + 1);
    fixture_close(&f);
}

void test_library_recent_and_favourites_from_catalog_and_state(void)
{
    Fixture f;
    /* Without a state: the catalog's ranks and flags. */
    fixture_open(&f, "library-lists-empty", false);
    Library *l = &f.library;
    CHECK(library_open_tree(l, 0));
    CHECK(l->count == 2 && is(l, 0, ENTRY_GAME, 2) && is(l, 1, ENTRY_GAME, 4));
    CHECK(library_open_tree(l, 1));
    CHECK(l->count == 1 && is(l, 0, ENTRY_GAME, 2));
    CHECK(library_favourite(l, 2) && !library_favourite(l, 0));
    fixture_close(&f);

    /* With the sample state: started here are Cannon Fodder (start 3) and Zool (start 1), then
       Lodz Demo by its rank; Cannon Fodder is no favourite any more, Agony is one. */
    fixture_open(&f, "library-lists", true);
    l = &f.library;
    CHECK(library_open_tree(l, 0));
    CHECK(l->count == 3 && is(l, 0, ENTRY_GAME, 2) && is(l, 1, ENTRY_GAME, 5) && is(l, 2, ENTRY_GAME, 4));
    CHECK(l->section_count == 0);
    /* A start puts the game first; the focus stays on the game it was on. */
    library_set_focus(l, 1);
    CHECK(library_add_start(l, 0, 0));
    CHECK(l->count == 4 && is(l, 0, ENTRY_GAME, 0) && l->focus == 2 && is(l, 2, ENTRY_GAME, 5));
    CHECK(f.what == LIBRARY_VIEW_REPLACED && f.index == 2);
    CHECK(state_game(&f.state, 101).last_start == 4);

    CHECK(library_open_tree(l, 1));
    CHECK(l->count == 1 && is(l, 0, ENTRY_GAME, 0));
    CHECK(!library_favourite(l, 2) && library_favourite(l, 0));
    /* In Favourites a change shows at once. */
    CHECK(library_set_favourite(l, 5, true));
    CHECK(l->count == 2 && is(l, 1, ENTRY_GAME, 5) && f.what == LIBRARY_VIEW_REPLACED);
    library_set_focus(l, 1);
    CHECK(library_set_favourite(l, 5, false));
    CHECK(l->count == 1 && l->focus == 0);
    /* Elsewhere the tile changes. */
    CHECK(library_open_tree(l, 4));
    CHECK(library_set_favourite(l, 3, true));
    CHECK(f.what == LIBRARY_ENTRY_CHANGED && f.index == 3 && library_favourite(l, 3));
    fixture_close(&f);
}

void test_library_index_letters(void)
{
    Fixture f;
    fixture_open(&f, "library-letters", false);
    Library *l = &f.library;
    /* All games: A B C H Z. */
    CHECK(l->section_count == 5 && l->sections[0].letter == 'A' && l->sections[3].letter == 'H');
    CHECK(l->sections[4].first == 4 && l->sections[4].letter == 'Z');
    CHECK(library_jump(l, 0, 1) == 1 && library_jump(l, 3, 1) == 4 && library_jump(l, 4, 1) == 4);
    CHECK(library_jump(l, 4, -1) == 3 && library_jump(l, 0, -1) == 0);
    CHECK(library_letter(l, 'C') == 2 && library_letter(l, 'd') == 3 && library_letter(l, '#') == 0);
    CHECK(library_letter(l, 'Y') == 4 && library_letter(l, 'Z') == 4);
    /* Folders > Games: the sections count after the "All" and category tiles. */
    CHECK(library_open_tree(l, 3) && library_open_entry(l, 0));
    CHECK(l->section_count == 1 && l->sections[0].first == 5 && l->sections[0].letter == 'Z');
    CHECK(library_jump(l, 1, 1) == 5 && library_jump(l, 1, -1) == 1);
    /* A view without games has none. */
    CHECK(library_open_tree(l, 2) && l->section_count == 0 && library_jump(l, 2, 1) == 2);
    fixture_close(&f);
}

void test_library_session_and_restore(void)
{
    Fixture f;
    /* The sample state: Genres > Horizontal, focus on Cannon Fodder, which is not there. */
    fixture_open(&f, "library-session", true);
    Library *l = &f.library;
    library_restore(l);
    CHECK(l->tree == 2 && l->category == 4 && !l->all && l->count == 1 && l->focus == 0);
    CHECK(f.calls == 1 && f.what == LIBRARY_VIEW_REPLACED);
    /* Where the user is goes into the session, and comes back. */
    CHECK(library_back(l) && library_open_entry(l, 2)); /* Shooter > Run and gun: Cannon Fodder */
    Session session = library_session(l);
    CHECK(session.tree == 2 && session.category == 5 && session.focused_game == 103);
    CHECK(session.focused_category == NONE16 && session.screen == SCREEN_LIBRARY);
    library_back(l);
    session = library_session(l);
    CHECK(session.category == 0 && session.focused_category == 5 && session.focused_game == 0);
    library_set_focus(l, 0);
    session = library_session(l);
    CHECK(session.focused_category == 0 && session.all == 0);
    state_set_session(&f.state, &session);
    library_open_tree(l, 4);
    library_restore(l);
    CHECK(l->tree == 2 && l->category == 0 && l->focus == 0 && is(l, 0, ENTRY_ALL, 0));
    /* Inside the "All" tile, on a game. */
    library_open_entry(l, 0);
    library_set_focus(l, 1);
    session = library_session(l);
    CHECK(session.all == 1 && session.focused_game == 103);
    state_set_session(&f.state, &session);
    library_open_tree(l, 4);
    library_restore(l);
    CHECK(l->all && l->category == 0 && l->focus == 1);
    /* A category of another tree, a tree out of range: the tree's top, or All games. */
    session = (Session){2, 13, NONE16, 106, 0, SCREEN_LIBRARY};
    state_set_session(&f.state, &session);
    library_restore(l);
    CHECK(l->tree == 2 && l->category == NONE16);
    session.tree = 40;
    state_set_session(&f.state, &session);
    library_open_tree(l, 4);
    library_restore(l);
    CHECK(l->tree == 4 && l->focus == 4 && is(l, 4, ENTRY_GAME, 5));
    fixture_close(&f);

    /* A state of another catalog: only the focused game, in All games. */
    fixture_open(&f, "library-session-other", true);
    l = &f.library;
    f.state.fits = false;
    library_restore(l);
    CHECK(l->tree == 4 && l->category == NONE16 && l->focus == 2 && is(l, 2, ENTRY_GAME, 2));
    fixture_close(&f);
}

void test_library_without_memory_or_trees(void)
{
    Fixture f;
    fixture_open(&f, "library-memory", false);
    Library other;
    Mem none;
    mem_init(&none, 16);
    CHECK(!library_open(&other, &f.catalog, &f.state, &none));
    CHECK(none.used == 0);
    /* No trees at all: an empty view that nothing opens. */
    uint32_t trees = f.catalog.tree_count;
    f.catalog.tree_count = 0;
    CHECK(library_open(&other, &f.catalog, &f.state, &f.mem));
    CHECK(other.tree == NONE16 && other.count == 0 && other.tab_count == 0);
    library_restore(&other);
    CHECK(other.count == 0 && !library_back(&other) && !library_open_entry(&other, 0));
    Session session = library_session(&other);
    CHECK(session.focused_game == 0 && session.focused_category == NONE16);
    library_close(&other);
    f.catalog.tree_count = trees;
    /* A list that names games more than once, as copies in the Folders tree may. */
    f.catalog.trees[4].entries = f.catalog.entry_count;
    CHECK(library_open(&other, &f.catalog, &f.state, &f.mem));
    CHECK(other.tree == 4 && other.count == f.catalog.entry_count);
    library_close(&other);
    fixture_close(&f);
}
