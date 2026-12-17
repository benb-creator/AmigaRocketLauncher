/* The stick catalog 2.x that ARL on the PC writes (stick-catalog.md): opened and checked once
   (thea1200-frontend.md 5.6); after that its records hold no reference that leads outside it. */
#ifndef ARL_LOGIC_CATALOG_H
#define ARL_LOGIC_CATALOG_H

#include "base/file.h"
#include "base/mem.h"

typedef enum {
    CATALOG_OK,
    CATALOG_MISSING,       /* no catalog.hdr: no catalog on the stick */
    CATALOG_OTHER_VERSION, /* another major version, in Catalog.major */
    CATALOG_DAMAGED,       /* what and where in CatalogFault */
    CATALOG_NO_MEMORY,
} CatalogError;

/* Where a damaged catalog is damaged, for the message's Details. */
typedef struct {
    const char *file;
    const char *fault;
} CatalogFault;

enum { KIND_GAME, KIND_APPLICATION, KIND_DEMO, KIND_MAGAZINE }; /* a game of another kind is skipped */
enum { FLAG_NTSC = 1, FLAG_FAVOURITE = 2, FLAG_CD32_PAD = 4, FLAG_MOUSE = 8 };
enum { MEDIA_FLOPPIES, MEDIA_CD, MEDIA_INSTALL, MEDIA_HARD_FILE };       /* 255: not known */
enum { CHIPSET_OCS, CHIPSET_ECS, CHIPSET_AGA };                         /* 255: not known */
enum { MODEL_A500, MODEL_A500P, MODEL_A600, MODEL_A1200, MODEL_A4000, MODEL_CD32, MODEL_CDTV }; /* 255: not known */
/* WHDLoad from a drawer on the stick; WHDLoad from an LhA archive unpacked to RAM: (2.1); ARL's
   generic slave from its drawer with the game's disk images where they are (2.1). A launch record of
   another method is skipped. */
enum { METHOD_WHDLOAD = 1, METHOD_ARCHIVE = 2, METHOD_DISKS = 3 };
enum { MADE_FROM_INSTALL, MADE_FROM_FILLED_INSTALL, MADE_FROM_GENERIC_SLAVE };
enum { RETURNS_NOT_TESTED, RETURNS, DOES_NOT_RETURN };
enum { TREE_CATEGORIES, TREE_GAMES, TREE_RECENT, TREE_FAVOURITES, TREE_BROWSE_BY }; /* another kind is skipped */

/* Strings are never NULL: a missing one is "". */
typedef struct {
    const char *title, *publisher, *reason, *credit;
    uint32_t id;
    uint32_t launch;            /* first launch record, with launches */
    uint32_t text;              /* description: offset in texts.dat, with text_size */
    uint32_t tile, cover;       /* slots, NONE32 for none */
    uint16_t text_size, year, genre, ambient, flags, recent;
    uint8_t launches, kind, media, disks, chipset, model, players, section;
} Game;

/* drawer: METHOD_WHDLOAD and METHOD_DISKS from the stick's root, METHOD_ARCHIVE inside the archive.
   archive, unpacked (bytes of its files) and saves (WHDLoad's SavePath from the stick's root):
   METHOD_ARCHIVE only, "" and 0 otherwise and in 2.0; for METHOD_DISKS archive is the folder of the
   disk images from the stick's root, WHDLoad's data folder. */
typedef struct {
    const char *drawer, *slave, *options, *quit_key, *disk_key, *kickstart, *archive, *saves;
    uint32_t kickstart_size, memory, unpacked;
    uint8_t method, made_from, disks, returns;
} Launch;

typedef struct {
    const char *name, *tab;
    uint32_t first_entry, entries; /* TREE_GAMES: its list in Catalog.entries */
    uint16_t first_category, categories; /* TREE_CATEGORIES: its top categories */
    uint8_t kind;
} Tree;

/* Children follow their parent; every child in a parent's range names that parent. */
typedef struct {
    const char *name;
    uint32_t first_own, own;    /* its own games in Catalog.entries */
    uint32_t first_all, all;    /* all games in it and below */
    uint32_t tile, all_tile;    /* slots, NONE32 for none */
    uint16_t parent, tree;      /* NONE16 for none */
    uint16_t first_child, children;
} Category;

typedef struct {
    Mem *mem;
    uint16_t major, minor;
    uint32_t created; /* seconds since 1978-01-01 */
    uint32_t game_count, launch_count, tree_count, category_count, entry_count;
    Game *games;
    Launch *launches;
    Tree *trees;
    Category *categories;
    uint32_t *entries; /* the game lists of catgames.dat: game indexes */
    char *strings;
    uint32_t strings_size, texts_size;
    uint32_t tile_slots, cover_slots;
    uint16_t tile_width, tile_height, cover_width, cover_height;
    uint32_t bad_references; /* references that were made none, for the log */
    File texts;
} Catalog;

/* Opens the catalog in folder (ARL/catalog); fills fault when it is damaged. */
CatalogError catalog_open(Catalog *catalog, Mem *mem, const char *folder, CatalogFault *fault);
void catalog_close(Catalog *catalog);
/* The game's description, cut to fit size with its 0 byte; false when texts.dat can't be read. */
bool catalog_read_text(const Catalog *catalog, const Game *game, char *text, uint32_t size);

#endif
