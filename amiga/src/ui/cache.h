/* The tiles of the grid (thea1200-frontend.md 5.3, 5.5): pictures of tiles.dat by slot, within a
   budget of memory. The grid says which slots it wants, in the order to read them; the loop reads a
   few per pass and the listeners hear of each. */
#ifndef ARL_UI_CACHE_H
#define ARL_UI_CACHE_H

#include "base/file.h"
#include "base/listener.h"
#include "logic/catalog.h"

/* Tiles held: 64 at most; fewer than 28 is not enough memory (1.5). Up to CACHE_RUN slots that
   follow one another in the pack and in the wanted list come in one read. */
enum { CACHE_MOST = 64, CACHE_LEAST = 28, CACHE_WANTED = 64, CACHE_RUN = 3 };

/* The listeners' what: a slot was read, or could not be (index: the slot); the stick can't be read
   any more (its catalog is gone). */
enum { CACHE_LOADED, CACHE_UNREADABLE };

typedef enum {
    CACHE_OK,
    CACHE_NO_MEMORY, /* room for fewer than CACHE_LEAST tiles */
} CacheError;

/* One tile held. */
typedef struct {
    uint16_t *pixels; /* width × height, in the processor's byte order */
    uint32_t slot;    /* NONE32: free */
    uint32_t wanted;  /* when it was last wanted; the oldest unwanted one goes first */
    uint8_t rank;     /* its place in the wanted list, CACHE_WANTED when not wanted */
    bool failed;      /* could not be read: the grid shows a plate with the title */
} CachedTile;

typedef struct {
    Mem *mem;
    Listeners listeners;
    File file;
    bool file_open;
    char header[256]; /* catalog.hdr: gone means the stick is gone */
    uint16_t width, height;
    uint32_t slots;
    CachedTile tiles[CACHE_MOST];
    uint32_t count; /* tiles that have memory */
    uint16_t *run;  /* CACHE_RUN tiles read at once, when the budget had room for it; else NULL */
    uint32_t wanted[CACHE_WANTED];
    uint32_t wanted_count, stamp;
    bool unreadable;
    /* For log.txt: tiles read, the reads of the file that brought them, their milliseconds, the longest. */
    uint32_t reads, requests, read_ms, read_most;
} PictureCache;

/* The tiles of catalog in folder (ARL/catalog); without tiles.dat every picture fails. Holds none
   until cache_take_back. */
void cache_open(PictureCache *cache, Mem *mem, const Catalog *catalog, const char *folder);
/* Memory for as many tiles as budget bytes hold, at most CACHE_MOST: at start and after a game (3.3
   step 7). The wanted slots stay wanted and are read again. */
CacheError cache_take_back(PictureCache *cache, uint32_t budget);
/* Frees the tiles' memory (3.3 step 5). */
void cache_give_back(PictureCache *cache);
void cache_close(PictureCache *cache);
/* Replaces the wanted slots, most wanted first; NONE32 and repeats are passed over. */
void cache_want(PictureCache *cache, const uint32_t *slots, uint32_t count);
/* Reads at most most wanted slots that are not held, as long as one held is wanted less; tells
   each. Returns the number read. */
uint32_t cache_step(PictureCache *cache, uint32_t most);
/* Whether a wanted slot is still to be read. */
bool cache_busy(const PictureCache *cache);
/* The pixels of slot, NULL while not read or when they could not be. */
const uint16_t *cache_tile(const PictureCache *cache, uint32_t slot);
/* Whether slot could not be read. */
bool cache_failed(const PictureCache *cache, uint32_t slot);

#endif
