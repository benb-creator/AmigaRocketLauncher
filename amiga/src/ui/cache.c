#include "ui/cache.h"

#include "base/clock.h"

#include <string.h>

void cache_open(PictureCache *cache, Mem *mem, const Catalog *catalog, const char *folder)
{
    memset(cache, 0, sizeof *cache);
    cache->mem = mem;
    cache->width = catalog->tile_width;
    cache->height = catalog->tile_height;
    cache->slots = catalog->tile_slots;
    char path[256];
    cache->file_open = file_join(cache->header, sizeof cache->header, folder, "catalog.hdr")
        && file_join(path, sizeof path, folder, "tiles.dat") && cache->width && cache->height && file_open(&cache->file, path);
}

CacheError cache_take_back(PictureCache *cache, uint32_t budget)
{
    if (!cache->file_open)
        return CACHE_OK;
    uint32_t bytes = (uint32_t)cache->width * cache->height * 2, fit = budget / bytes;
    while (cache->count < CACHE_MOST && cache->count < fit) {
        CachedTile *tile = &cache->tiles[cache->count];
        tile->pixels = mem_alloc(cache->mem, bytes);
        if (!tile->pixels)
            break;
        tile->slot = NONE32, tile->rank = CACHE_WANTED, tile->failed = false;
        cache->count++;
    }
    if (cache->count < CACHE_LEAST) {
        cache_give_back(cache);
        return CACHE_NO_MEMORY;
    }
    if (cache->count + CACHE_RUN <= fit)
        cache->run = mem_alloc(cache->mem, CACHE_RUN * bytes);
    return CACHE_OK;
}

void cache_give_back(PictureCache *cache)
{
    for (uint32_t t = 0; t < cache->count; t++)
        mem_free(cache->mem, cache->tiles[t].pixels);
    cache->count = 0;
    mem_free(cache->mem, cache->run);
    cache->run = NULL;
}

void cache_close(PictureCache *cache)
{
    cache_give_back(cache);
    if (cache->file_open)
        file_close(&cache->file);
    cache->file_open = false;
}

/* The tile that holds slot, or -1. */
static int cache_find(const PictureCache *cache, uint32_t slot)
{
    if (slot == NONE32)
        return -1;
    for (uint32_t t = 0; t < cache->count; t++)
        if (cache->tiles[t].slot == slot)
            return (int)t;
    return -1;
}

void cache_want(PictureCache *cache, const uint32_t *slots, uint32_t count)
{
    cache->wanted_count = 0;
    cache->stamp++;
    for (uint32_t t = 0; t < cache->count; t++)
        cache->tiles[t].rank = CACHE_WANTED;
    for (uint32_t i = 0; i < count && cache->wanted_count < CACHE_WANTED; i++) {
        uint32_t slot = slots[i], j = 0;
        while (j < cache->wanted_count && cache->wanted[j] != slot)
            j++;
        if (slot == NONE32 || j < cache->wanted_count)
            continue;
        int held = cache_find(cache, slot);
        if (held >= 0)
            cache->tiles[held].rank = (uint8_t)cache->wanted_count, cache->tiles[held].wanted = cache->stamp;
        cache->wanted[cache->wanted_count++] = slot;
    }
}

/* The tile to read the next wanted slot into, its place in the wanted list in *at; -1 when every
   wanted slot is held or each tile held is wanted more. Free tiles first, then the least wanted,
   of the unwanted the one wanted longest ago. */
static int cache_next(const PictureCache *cache, uint32_t *at)
{
    if (!cache->file_open || cache->unreadable)
        return -1;
    for (uint32_t i = 0; i < cache->wanted_count; i++) {
        if (cache_find(cache, cache->wanted[i]) >= 0)
            continue;
        int victim = -1;
        for (uint32_t t = 0; t < cache->count; t++) {
            const CachedTile *tile = &cache->tiles[t];
            if (tile->slot == NONE32) {
                victim = (int)t;
                break;
            }
            const CachedTile *other = victim < 0 ? NULL : &cache->tiles[victim];
            if (!other || tile->rank > other->rank || (tile->rank == other->rank && tile->wanted < other->wanted))
                victim = (int)t;
        }
        *at = i;
        return victim >= 0 && (cache->tiles[victim].slot == NONE32 || cache->tiles[victim].rank > i) ? victim : -1;
    }
    return -1;
}

uint32_t cache_step(PictureCache *cache, uint32_t most)
{
    uint32_t bytes = (uint32_t)cache->width * cache->height * 2, read = 0, at;
    int victim;
    while (read < most && (victim = cache_next(cache, &at)) >= 0) {
        /* Slots that follow in the pack as in the wanted list (a row of games in title order) come
           in one read: one request to the stick instead of one per tile. */
        uint32_t slot = cache->wanted[at], run = 1, start = clock_ms();
        while (cache->run && run < CACHE_RUN && read + run < most && at + run < cache->wanted_count
            && cache->wanted[at + run] == slot + run && slot + run < cache->slots && cache_find(cache, slot + run) < 0)
            run++;
        bool ok = slot < cache->slots
            && file_read(&cache->file, slot * bytes, run > 1 ? cache->run : cache->tiles[victim].pixels, run * bytes);
        uint32_t took = clock_ms() - start;
        cache->requests++;
        cache->read_ms += took;
        cache->read_most = took > cache->read_most ? took : cache->read_most;
        for (uint32_t i = 0; i < run; i++) {
            /* The next tile to read into is the next of the run: those before are held now. */
            if (i > 0 && (victim = cache_next(cache, &at)) < 0)
                break;
            CachedTile *tile = &cache->tiles[victim];
            if (run > 1 && ok)
                memcpy(tile->pixels, cache->run + i * (bytes / 2), bytes);
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__
            /* The pack holds big-endian pixels. */
            for (uint32_t p = 0; ok && p < bytes / 2; p++)
                tile->pixels[p] = (uint16_t)(tile->pixels[p] >> 8 | tile->pixels[p] << 8);
#endif
            tile->slot = slot + i;
            tile->rank = (uint8_t)at;
            tile->wanted = cache->stamp;
            tile->failed = !ok;
            cache->reads++;
            read++;
            listeners_call(&cache->listeners, CACHE_LOADED, slot + i);
        }
        /* A read that fails in a pack of the right size: the stick may be gone. */
        if (!ok && slot < cache->slots && !cache->unreadable && !file_exists(cache->header)) {
            cache->unreadable = true;
            listeners_call(&cache->listeners, CACHE_UNREADABLE, slot);
        }
    }
    return read;
}

bool cache_busy(const PictureCache *cache)
{
    uint32_t at;
    return cache_next(cache, &at) >= 0;
}

const uint16_t *cache_tile(const PictureCache *cache, uint32_t slot)
{
    int held = cache_find(cache, slot);
    return held >= 0 && !cache->tiles[held].failed ? cache->tiles[held].pixels : NULL;
}

bool cache_failed(const PictureCache *cache, uint32_t slot)
{
    int held = cache_find(cache, slot);
    return !cache->file_open || (held >= 0 && cache->tiles[held].failed);
}
