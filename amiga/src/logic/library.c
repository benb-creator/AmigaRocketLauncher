#include "logic/library.h"

#include <stdlib.h>
#include <string.h>

enum { ENTRY_NONE = 255 };

static int library_key_order(const void *a, const void *b)
{
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

/* Games of an unknown kind are skipped everywhere (stick-catalog.md 3). */
static bool library_known(const Library *library, uint32_t game)
{
    return library->catalog->games[game].kind <= KIND_MAGAZINE;
}

/* "Recently played": games started here, newest first, then the catalog's recent ranks. */
static void library_fill_recent(Library *library)
{
    const Catalog *catalog = library->catalog;
    uint32_t count = 0;
    for (uint32_t g = 0; g < catalog->game_count; g++) {
        if (library_known(library, g)
            && (catalog->games[g].recent || state_game(library->state, catalog->games[g].id).last_start))
            library->games[count++] = g;
    }
    library->game_count = count;
    /* Sorted as keys with the game in the low half; without memory for them the order stays. */
    uint64_t *keys = mem_alloc(library->mem, count * sizeof *keys + 1);
    if (!keys)
        return;
    uint32_t started = 0, ranked = count;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t g = library->games[i], start = state_game(library->state, catalog->games[g].id).last_start;
        if (start)
            keys[started++] = (uint64_t)(UINT32_MAX - start) << 32 | g;
        else
            keys[--ranked] = (uint64_t)catalog->games[g].recent << 32 | g;
    }
    qsort(keys, started, sizeof *keys, library_key_order);
    qsort(keys + started, count - started, sizeof *keys, library_key_order);
    for (uint32_t i = 0; i < count; i++)
        library->games[i] = (uint32_t)keys[i];
    mem_free(library->mem, keys);
}

/* Makes the view of the location. */
static void library_fill(Library *library)
{
    const Catalog *catalog = library->catalog;
    library->has_all = false;
    library->first_category = library->categories = 0;
    library->game_count = library->section_count = 0;
    uint32_t first = 0, games = 0; /* a game list in catalog->entries */
    uint8_t kind = library->tree == NONE16 ? TREE_BROWSE_BY : catalog->trees[library->tree].kind;
    if (library->category != NONE16) {
        const Category *category = &catalog->categories[library->category];
        if (library->all) {
            first = category->first_all;
            games = category->all;
        } else {
            library->has_all = category->children > 0;
            library->first_category = category->first_child;
            library->categories = category->children;
            first = category->first_own;
            games = category->own;
        }
    } else if (kind == TREE_CATEGORIES) {
        library->first_category = catalog->trees[library->tree].first_category;
        library->categories = catalog->trees[library->tree].categories;
    } else if (kind == TREE_GAMES) {
        first = catalog->trees[library->tree].first_entry;
        games = catalog->trees[library->tree].entries;
    } else if (kind == TREE_RECENT) {
        library_fill_recent(library);
    } else if (kind == TREE_FAVOURITES) {
        for (uint32_t g = 0; g < catalog->game_count; g++) {
            if (library_known(library, g) && library_favourite(library, g))
                library->games[library->game_count++] = g;
        }
    }
    for (uint32_t i = first; i < first + games; i++) {
        if (library_known(library, catalog->entries[i]))
            library->games[library->game_count++] = catalog->entries[i];
    }
    uint32_t before = library->has_all + library->categories;
    library->count = before + library->game_count;
    if (kind == TREE_RECENT && library->category == NONE16)
        return;
    /* Lists are sorted by title, so a letter comes once; a stray one later is not a section. */
    uint32_t seen = 0;
    for (uint32_t i = 0; i < library->game_count; i++) {
        char letter = (char)catalog->games[library->games[i]].section;
        uint32_t bit = 1u << (letter == '#' ? 26 : letter - 'A');
        if (!(seen & bit)) {
            seen |= bit;
            library->sections[library->section_count++] = (Section){before + i, letter};
        }
    }
}

/* The index of entry in the view, or NONE32. */
static uint32_t library_find(const Library *library, Entry entry)
{
    uint32_t categories_at = library->has_all;
    if (entry.kind == ENTRY_ALL && library->has_all && entry.index == library->category)
        return 0;
    if (entry.kind == ENTRY_CATEGORY && entry.index >= library->first_category
        && entry.index < (uint32_t)library->first_category + library->categories)
        return categories_at + entry.index - library->first_category;
    for (uint32_t i = 0; entry.kind == ENTRY_GAME && i < library->game_count; i++) {
        if (library->games[i] == entry.index)
            return categories_at + library->categories + i;
    }
    return NONE32;
}

/* The focused entry; kind ENTRY_NONE in an empty view. */
static Entry library_focused(const Library *library)
{
    return library->count ? library_entry(library, library->focus) : (Entry){0, ENTRY_NONE};
}

/* Makes the view of the location, focuses focus (else the entry at fallback, or the last) and
   tells it. */
static void library_show(Library *library, Entry focus, uint32_t fallback)
{
    library_fill(library);
    uint32_t index = library_find(library, focus);
    if (index == NONE32)
        index = library->count == 0 ? 0 : fallback < library->count ? fallback : library->count - 1;
    library->focus = index;
    listeners_call(&library->listeners, LIBRARY_VIEW_REPLACED, index);
}

/* One level up without showing it; returns the entry the way down went through, or kind
   ENTRY_NONE at the top of the tree. */
static Entry library_up(Library *library)
{
    if (library->all) {
        library->all = false;
        return (Entry){library->category, ENTRY_ALL};
    }
    if (library->category == NONE16)
        return (Entry){0, ENTRY_NONE};
    Entry from = {library->category, ENTRY_CATEGORY};
    library->category = library->catalog->categories[library->category].parent;
    return from;
}

/* The levels below the tree's top: its categories, and the "All" tile. */
static uint32_t library_depth(const Library *library)
{
    uint32_t depth = library->all;
    for (uint16_t c = library->category; c != NONE16; c = library->catalog->categories[c].parent)
        depth++;
    return depth;
}

bool library_open(Library *library, Catalog *catalog, State *state, Mem *mem)
{
    memset(library, 0, sizeof *library);
    library->catalog = catalog;
    library->state = state;
    library->mem = mem;
    /* A view holds every game at most, or a list of the catalog, which may name a game twice. */
    uint32_t longest = catalog->game_count;
    for (uint32_t t = 0; t < catalog->tree_count; t++)
        longest = catalog->trees[t].entries > longest ? catalog->trees[t].entries : longest;
    for (uint32_t c = 0; c < catalog->category_count; c++) {
        const Category *category = &catalog->categories[c];
        uint32_t most = category->all > category->own ? category->all : category->own;
        longest = most > longest ? most : longest;
    }
    library->tabs = mem_alloc(mem, catalog->tree_count * sizeof *library->tabs + 1);
    library->listed = mem_alloc(mem, catalog->tree_count * sizeof *library->listed + 1);
    library->games = mem_alloc(mem, longest * sizeof *library->games + 1);
    if (!library->tabs || !library->listed || !library->games) {
        library_close(library);
        return false;
    }
    /* The first start opens All games (ux.md 2.2), the first tree of kind "game list". */
    uint16_t games = NONE16, other = NONE16;
    for (uint16_t t = 0; t < catalog->tree_count; t++) {
        const Tree *tree = &catalog->trees[t];
        if (tree->kind > TREE_BROWSE_BY)
            continue;
        if (tree->tab[0])
            library->tabs[library->tab_count++] = t;
        if (tree->kind == TREE_BROWSE_BY)
            continue;
        library->listed[library->list_count++] = t;
        if (tree->kind == TREE_GAMES && games == NONE16)
            games = t;
        if (other == NONE16)
            other = t;
    }
    library->tree = games != NONE16 ? games : other;
    library->category = NONE16;
    library_fill(library);
    return true;
}

void library_close(Library *library)
{
    mem_free(library->mem, library->tabs);
    mem_free(library->mem, library->listed);
    mem_free(library->mem, library->games);
    library->tabs = library->listed = NULL;
    library->games = NULL;
    library->tab_count = library->list_count = 0;
    library->count = library->game_count = library->focus = 0;
}

void library_restore(Library *library)
{
    const Catalog *catalog = library->catalog;
    const Session *session = &library->state->session;
    Entry focus = {0, ENTRY_NONE};
    for (uint32_t g = 0; session->focused_game && g < catalog->game_count; g++) {
        if (catalog->games[g].id == session->focused_game) {
            focus = (Entry){g, ENTRY_GAME};
            break;
        }
    }
    uint16_t tree = session->tree;
    if (library->state->fits && tree < catalog->tree_count && catalog->trees[tree].kind < TREE_BROWSE_BY) {
        uint16_t category = session->category;
        bool inside = category < catalog->category_count && catalog->categories[category].tree == tree
            && catalog->trees[tree].kind == TREE_CATEGORIES;
        library->tree = tree;
        library->category = inside ? category : NONE16;
        library->all = inside && session->all && catalog->categories[category].children > 0;
        if (session->focused_category != NONE16)
            focus = (Entry){session->focused_category,
                inside && session->focused_category == category ? ENTRY_ALL : ENTRY_CATEGORY};
    }
    library_show(library, focus, 0);
}

Session library_session(const Library *library)
{
    Session session = {library->tree == NONE16 ? 0 : library->tree, library->category, NONE16, 0, library->all,
        SCREEN_LIBRARY};
    Entry entry = library_focused(library);
    if (entry.kind == ENTRY_GAME)
        session.focused_game = library->catalog->games[entry.index].id;
    else if (entry.kind != ENTRY_NONE)
        session.focused_category = (uint16_t)entry.index;
    return session;
}

Entry library_entry(const Library *library, uint32_t index)
{
    if (library->has_all) {
        if (index == 0)
            return (Entry){library->category, ENTRY_ALL};
        index--;
    }
    if (index < library->categories)
        return (Entry){library->first_category + index, ENTRY_CATEGORY};
    index -= library->categories;
    return (Entry){library->games[index < library->game_count ? index : 0], ENTRY_GAME};
}

bool library_open_tree(Library *library, uint16_t tree)
{
    if (tree >= library->catalog->tree_count || library->catalog->trees[tree].kind >= TREE_BROWSE_BY)
        return false;
    library->tree = tree;
    library->category = NONE16;
    library->all = false;
    library_show(library, (Entry){0, ENTRY_NONE}, 0);
    return true;
}

bool library_open_entry(Library *library, uint32_t index)
{
    if (index >= library->count)
        return false;
    Entry entry = library_entry(library, index);
    if (entry.kind == ENTRY_GAME)
        return false;
    if (entry.kind == ENTRY_ALL)
        library->all = true;
    else
        library->category = (uint16_t)entry.index;
    library_show(library, (Entry){0, ENTRY_NONE}, 0);
    return true;
}

bool library_back(Library *library)
{
    Entry from = library_up(library);
    if (from.kind == ENTRY_NONE)
        return false;
    library_show(library, from, 0);
    return true;
}

void library_open_level(Library *library, uint32_t level)
{
    uint32_t depth = library_depth(library);
    if (level >= depth)
        return;
    Entry from = {0, ENTRY_NONE};
    for (; depth > level; depth--)
        from = library_up(library);
    library_show(library, from, 0);
}

uint32_t library_path(const Library *library, uint16_t *path, uint32_t size)
{
    uint32_t depth = library_depth(library) - library->all, count = depth < size ? depth : size;
    uint32_t skip = depth - count, level = depth;
    for (uint16_t c = library->category; c != NONE16; c = library->catalog->categories[c].parent) {
        if (--level >= skip)
            path[level - skip] = c;
    }
    return count;
}

uint32_t library_game_total(const Library *library)
{
    const Catalog *catalog = library->catalog;
    if (library->category != NONE16)
        return catalog->categories[library->category].all;
    uint32_t total = library->game_count;
    for (uint32_t c = library->first_category; c < (uint32_t)library->first_category + library->categories; c++)
        total += catalog->categories[c].all;
    return total;
}

void library_set_focus(Library *library, uint32_t index)
{
    if (index < library->count)
        library->focus = index;
}

uint32_t library_jump(const Library *library, uint32_t from, int direction)
{
    uint32_t count = library->section_count;
    if (count == 0)
        return from;
    uint32_t s = 0; /* the section of from; from before the first is in none, as "section -1" */
    while (s < count && library->sections[s].first <= from)
        s++;
    if (direction > 0)
        return s < count ? library->sections[s].first : from;
    return s == 0 ? from : library->sections[s >= 2 ? s - 2 : 0].first;
}

uint32_t library_letter(const Library *library, char letter)
{
    uint32_t count = library->section_count;
    if (count == 0)
        return library->focus;
    if (letter >= 'a' && letter <= 'z')
        letter = (char)(letter - 'a' + 'A');
    /* '#' sorts before the letters. */
    int wanted = letter == '#' ? 0 : letter - 'A' + 1;
    for (uint32_t s = 0; s < count; s++) {
        char at = library->sections[s].letter;
        if ((at == '#' ? 0 : at - 'A' + 1) >= wanted)
            return library->sections[s].first;
    }
    return library->sections[count - 1].first;
}

bool library_favourite(const Library *library, uint32_t game)
{
    const Game *record = &library->catalog->games[game];
    StateGame state = state_game(library->state, record->id);
    if (state.flags & STATE_FAVOURITE_CHANGED)
        return state.flags & STATE_FAVOURITE;
    return record->flags & FLAG_FAVOURITE;
}

bool library_set_favourite(Library *library, uint32_t game, bool favourite)
{
    if (!state_set_favourite(library->state, library->catalog->games[game].id, favourite))
        return false;
    if (library->tree != NONE16 && library->category == NONE16
        && library->catalog->trees[library->tree].kind == TREE_FAVOURITES) {
        library_show(library, library_focused(library), library->focus);
        return true;
    }
    uint32_t index = library_find(library, (Entry){game, ENTRY_GAME});
    if (index != NONE32)
        listeners_call(&library->listeners, LIBRARY_ENTRY_CHANGED, index);
    return true;
}

bool library_add_start(Library *library, uint32_t game, uint8_t launch)
{
    if (!state_add_start(library->state, library->catalog->games[game].id, launch))
        return false;
    if (library->tree != NONE16 && library->category == NONE16
        && library->catalog->trees[library->tree].kind == TREE_RECENT)
        library_show(library, library_focused(library), library->focus);
    return true;
}
