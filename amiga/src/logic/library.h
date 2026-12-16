/* The library as the user moves through it (thea1200-frontend.md 1.1, 3.7; ux.md 2.1, 2.2): the
   trees with their tabs, the node the user is in and its path, and the view, what the grid shows:
   the "All" tile, the categories, the games. Favourites and "Recently played" come from the
   catalog and the state. */
#ifndef ARL_LOGIC_LIBRARY_H
#define ARL_LOGIC_LIBRARY_H

#include "base/listener.h"
#include "logic/catalog.h"
#include "logic/state.h"

enum { ENTRY_ALL, ENTRY_CATEGORY, ENTRY_GAME };

/* One tile of the view. */
typedef struct {
    uint32_t index; /* the category for ENTRY_ALL and ENTRY_CATEGORY, else the game */
    uint8_t kind;
} Entry;

/* The listeners' what: the view was replaced (index: the focused entry), or an entry changed
   (index: that entry). */
enum { LIBRARY_VIEW_REPLACED, LIBRARY_ENTRY_CHANGED };

/* A run of games with the same index letter. */
typedef struct {
    uint32_t first; /* entry */
    char letter;    /* 'A' to 'Z', or '#' */
} Section;

typedef struct {
    Catalog *catalog;
    State *state;
    Mem *mem;
    Listeners listeners;
    uint16_t *tabs, tab_count;    /* the trees with a tab, in their order */
    uint16_t *listed, list_count; /* the trees of the Browse by list */
    /* Where the user is: a tree, NONE16 only when the catalog has none; a category of it, NONE16
       at its top; inside that category's "All" tile. */
    uint16_t tree, category;
    bool all;
    /* The view: the "All" tile of category, its categories, its games. */
    bool has_all;
    uint16_t first_category, categories;
    uint32_t *games, game_count;
    uint32_t count;               /* entries */
    uint32_t focus;               /* the focused entry; 0 in an empty view */
    Section sections[27];         /* of the games, unless the view is "Recently played" */
    uint32_t section_count;
} Library;

/* false when there is not enough memory. Starts at the first tree of kind "game list" (All
   games), as on the very first start; library_restore goes where the user was. */
bool library_open(Library *library, Catalog *catalog, State *state, Mem *mem);
void library_close(Library *library);
/* The location and the focus of the state's session; of a session written with another catalog
   only the focused game, in All games. */
void library_restore(Library *library);
/* The session for the state: where the user is, focus, the Library screen. */
Session library_session(const Library *library);

Entry library_entry(const Library *library, uint32_t index);
/* The top of tree, focus on its first tile; false for Browse by and trees of unknown kinds. */
bool library_open_tree(Library *library, uint16_t tree);
/* A on a category or "All" tile: one level down, focus on its first tile; false on a game. */
bool library_open_entry(Library *library, uint32_t index);
/* One level up, focus on the tile the way down went through; false at the top of a tree. */
bool library_back(Library *library);
/* A part of the path: level 0 is the tree's top, level n its n-th category. */
void library_open_level(Library *library, uint32_t level);
/* The categories from the tree's top down to the current one into path (at most size, the
   deepest kept); returns their number. Inside an "All" tile the path ends with "All". */
uint32_t library_path(const Library *library, uint16_t *path, uint32_t size);
/* The games below the node, for the location line. */
uint32_t library_game_total(const Library *library);
void library_set_focus(Library *library, uint32_t index);
/* L / R: the first entry of the next (direction 1) or previous (-1) section from entry from. */
uint32_t library_jump(const Library *library, uint32_t from, int direction);
/* A letter key: the first entry of the section of letter, or of the next one after it. */
uint32_t library_letter(const Library *library, char letter);

bool library_favourite(const Library *library, uint32_t game);
bool library_set_favourite(Library *library, uint32_t game, bool favourite);
/* A start of the game with its launch record launch (counted from the game's first). */
bool library_add_start(Library *library, uint32_t game, uint8_t launch);

#endif
