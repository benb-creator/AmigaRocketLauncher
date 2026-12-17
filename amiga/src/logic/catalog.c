#include "logic/catalog.h"

#include "base/be.h"

#include <string.h>

static CatalogError damaged(CatalogFault *fault, const char *file, const char *what)
{
    fault->file = file;
    fault->fault = what;
    return CATALOG_DAMAGED;
}

/* Whether a range lies within limit; an empty range always does (stick-catalog.md 3). */
static bool fits(uint32_t first, uint32_t count, uint32_t limit)
{
    return count == 0 || (first < limit && count <= limit - first);
}

/* Reads the first size bytes of folder/name, which catalog_open found long enough, into a new
   block in *data; size 0 reads nothing. */
static CatalogError load(Mem *mem, const char *folder, const char *name, uint32_t size, void **data,
    CatalogFault *fault)
{
    char path[256];
    File file;
    *data = NULL;
    if (size == 0)
        return CATALOG_OK;
    *data = mem_alloc(mem, size);
    if (!*data)
        return CATALOG_NO_MEMORY;
    bool read = file_join(path, sizeof path, folder, name) && file_open(&file, path);
    if (read) {
        read = file_read(&file, 0, *data, size);
        file_close(&file);
    }
    return read ? CATALOG_OK : damaged(fault, name, "can't be read");
}

/* An array of count items; NULL when it does not fit in memory. */
static void *allocate(Mem *mem, uint32_t count, size_t size)
{
    return count <= UINT32_MAX / size ? mem_alloc(mem, (uint32_t)(count * size)) : NULL;
}

/* Size of a pack of pictures; false beyond 2 GiB, which AmigaOS 3.1 can't seek in. */
static bool pack_size(uint32_t slots, uint16_t width, uint16_t height, uint32_t *size)
{
    uint64_t bytes = (uint64_t)slots * width * height * 2;
    *size = (uint32_t)bytes;
    return bytes <= INT32_MAX;
}

/* The string at offset in strings.dat; "" when the offset is outside. */
static const char *catalog_string(Catalog *catalog, uint32_t offset)
{
    if (offset < catalog->strings_size)
        return catalog->strings + offset;
    catalog->bad_references++;
    return "";
}

/* The slot, or NONE32 when the pack has no such slot. */
static uint32_t catalog_slot(Catalog *catalog, uint32_t slot, uint32_t slots)
{
    if (slot == NONE32 || slot < slots)
        return slot;
    catalog->bad_references++;
    return NONE32;
}

/* The category index, or NONE16 when it is no category before limit. */
static uint16_t catalog_category(Catalog *catalog, uint16_t index, uint32_t limit)
{
    if (index == NONE16 || index < limit)
        return index;
    catalog->bad_references++;
    return NONE16;
}

CatalogError catalog_open(Catalog *catalog, Mem *mem, const char *folder, CatalogFault *fault)
{
    memset(catalog, 0, sizeof *catalog);
    catalog->mem = mem;
    char path[256];
    File file;
    uint8_t header[64];
    if (!file_join(path, sizeof path, folder, "catalog.hdr") || !file_open(&file, path))
        return CATALOG_MISSING;
    bool read = file.size >= sizeof header && file_read(&file, 0, header, sizeof header);
    file_close(&file);
    if (!read || memcmp(header, "ARLC", 4) != 0)
        return damaged(fault, "catalog.hdr", "is no catalog header");
    catalog->major = be16(header + 4);
    catalog->minor = be16(header + 6);
    if (catalog->major != 2)
        return CATALOG_OTHER_VERSION;
    catalog->created = be32(header + 8);
    catalog->game_count = be32(header + 12);
    catalog->launch_count = be32(header + 16);
    catalog->tree_count = be32(header + 20);
    catalog->category_count = be32(header + 24);
    catalog->entry_count = be32(header + 28);
    catalog->strings_size = be32(header + 32);
    uint32_t texts_size = be32(header + 36);
    catalog->tile_slots = be32(header + 40);
    catalog->cover_slots = be32(header + 44);
    uint16_t game_size = be16(header + 48), launch_size = be16(header + 50);
    uint16_t tree_size = be16(header + 52), category_size = be16(header + 54);
    catalog->tile_width = be16(header + 56);
    catalog->tile_height = be16(header + 58);
    catalog->cover_width = be16(header + 60);
    catalog->cover_height = be16(header + 62);
    if (game_size < 64 || launch_size < 36 || tree_size < 24 || category_size < 36)
        return damaged(fault, "catalog.hdr", "has records shorter than those of version 2.0");
    if (catalog->tree_count >= NONE16 || catalog->category_count >= NONE16)
        return damaged(fault, "catalog.hdr", "has more trees or categories than 2-byte indexes reach");
    if (catalog->game_count > INT32_MAX / game_size || catalog->launch_count > INT32_MAX / launch_size
        || catalog->tree_count > INT32_MAX / tree_size || catalog->category_count > INT32_MAX / category_size
        || catalog->entry_count > INT32_MAX / 4)
        return damaged(fault, "catalog.hdr", "has files of 2 GiB or more");
    uint32_t tiles_size, covers_size;
    if (!pack_size(catalog->tile_slots, catalog->tile_width, catalog->tile_height, &tiles_size)
        || !pack_size(catalog->cover_slots, catalog->cover_width, catalog->cover_height, &covers_size))
        return damaged(fault, "catalog.hdr", "has picture packs of 2 GiB or more");

    /* Every file at least as long as the header says, before anything is allocated by its counts. */
    const struct {
        const char *name;
        uint32_t size;
    } files[] = {{"strings.dat", catalog->strings_size}, {"catgames.dat", catalog->entry_count * 4},
        {"launch.dat", catalog->launch_count * launch_size}, {"games.dat", catalog->game_count * game_size},
        {"cats.dat", catalog->category_count * category_size}, {"trees.dat", catalog->tree_count * tree_size},
        {"texts.dat", texts_size}, {"tiles.dat", tiles_size}, {"covers.dat", covers_size}};
    for (size_t i = 0; i < sizeof files / sizeof files[0]; i++) {
        if (files[i].size == 0)
            continue;
        if (!file_join(path, sizeof path, folder, files[i].name) || !file_open(&file, path))
            return damaged(fault, files[i].name, "is missing");
        file_close(&file);
        if (file.size < files[i].size)
            return damaged(fault, files[i].name, "is shorter than the header says");
    }

    uint8_t *raw = NULL;
    CatalogError error = load(mem, folder, "strings.dat", catalog->strings_size, (void **)&catalog->strings, fault);
    if (error)
        goto fail;
    if (catalog->strings_size == 0 || catalog->strings[catalog->strings_size - 1] != 0) {
        error = damaged(fault, "strings.dat", "does not end with a 0 byte");
        goto fail;
    }
    /* Printable ISO-8859-1 only: anything else could steer the console or miss in the fonts. */
    for (uint32_t i = 0; i < catalog->strings_size; i++) {
        uint8_t c = (uint8_t)catalog->strings[i];
        if (c != 0 && (c < 32 || (c >= 127 && c < 160)))
            catalog->strings[i] = '?';
    }

    catalog->launches = allocate(mem, catalog->launch_count, sizeof(Launch));
    catalog->games = allocate(mem, catalog->game_count, sizeof(Game));
    catalog->categories = allocate(mem, catalog->category_count, sizeof(Category));
    catalog->trees = allocate(mem, catalog->tree_count, sizeof(Tree));
    if (!catalog->launches || !catalog->games || !catalog->categories || !catalog->trees) {
        error = CATALOG_NO_MEMORY;
        goto fail;
    }

    error = load(mem, folder, "catgames.dat", catalog->entry_count * 4, (void **)&catalog->entries, fault);
    if (error)
        goto fail;
    for (uint32_t i = 0; i < catalog->entry_count; i++) {
        catalog->entries[i] = be32((const uint8_t *)&catalog->entries[i]);
        if (catalog->entries[i] >= catalog->game_count) {
            error = damaged(fault, "catgames.dat", "lists a game that games.dat does not have");
            goto fail;
        }
    }

    error = load(mem, folder, "launch.dat", catalog->launch_count * launch_size, (void **)&raw, fault);
    if (error)
        goto fail;
    for (uint32_t i = 0; i < catalog->launch_count; i++) {
        const uint8_t *r = raw + i * launch_size;
        Launch *launch = &catalog->launches[i];
        launch->method = r[0];
        launch->made_from = r[1];
        launch->disks = r[2];
        launch->returns = r[3] <= DOES_NOT_RETURN ? r[3] : RETURNS_NOT_TESTED;
        launch->drawer = catalog_string(catalog, be32(r + 4));
        launch->slave = catalog_string(catalog, be32(r + 8));
        launch->options = catalog_string(catalog, be32(r + 12));
        launch->quit_key = catalog_string(catalog, be32(r + 16));
        launch->disk_key = catalog_string(catalog, be32(r + 20));
        launch->kickstart = catalog_string(catalog, be32(r + 24));
        launch->kickstart_size = be32(r + 28);
        launch->memory = be32(r + 32);
        /* 2.1: what a record of method 2 or 3 starts from; a 2.0 record is shorter. */
        bool archive = launch_size >= 48;
        launch->archive = catalog_string(catalog, archive ? be32(r + 36) : 0);
        launch->unpacked = archive ? be32(r + 40) : 0;
        launch->saves = catalog_string(catalog, archive ? be32(r + 44) : 0);
    }
    mem_free(mem, raw);
    raw = NULL;

    error = load(mem, folder, "games.dat", catalog->game_count * game_size, (void **)&raw, fault);
    if (error)
        goto fail;
    for (uint32_t i = 0; i < catalog->game_count; i++) {
        const uint8_t *r = raw + i * game_size;
        Game *game = &catalog->games[i];
        game->id = be32(r);
        game->title = catalog_string(catalog, be32(r + 4));
        game->publisher = catalog_string(catalog, be32(r + 8));
        game->reason = catalog_string(catalog, be32(r + 12));
        game->launch = be32(r + 16);
        game->launches = r[48];
        if (!fits(game->launch, game->launches, catalog->launch_count)) {
            catalog->bad_references++;
            game->launches = 0;
        }
        game->text = be32(r + 20);
        game->text_size = be16(r + 36);
        if (!fits(game->text, game->text_size, texts_size)) {
            catalog->bad_references++;
            game->text_size = 0;
        }
        game->credit = catalog_string(catalog, be32(r + 24));
        game->tile = catalog_slot(catalog, be32(r + 28), catalog->tile_slots);
        game->cover = catalog_slot(catalog, be32(r + 32), catalog->cover_slots);
        game->year = be16(r + 38);
        game->genre = catalog_category(catalog, be16(r + 40), catalog->category_count);
        game->ambient = be16(r + 42);
        game->flags = be16(r + 44);
        game->recent = be16(r + 46);
        game->kind = r[49];
        game->media = r[50];
        game->disks = r[51];
        game->chipset = r[52];
        game->model = r[53];
        game->players = r[54];
        game->section = (r[55] >= 'A' && r[55] <= 'Z') ? r[55] : '#';
    }
    mem_free(mem, raw);
    raw = NULL;

    error = load(mem, folder, "cats.dat", catalog->category_count * category_size, (void **)&raw, fault);
    if (error)
        goto fail;
    for (uint32_t i = 0; i < catalog->category_count; i++) {
        const uint8_t *r = raw + i * category_size;
        Category *category = &catalog->categories[i];
        /* Parents come before their children (stick-catalog.md 3): no walk up can go round. */
        category->parent = catalog_category(catalog, be16(r), i);
        category->tree = be16(r + 2);
        if (category->tree >= catalog->tree_count) {
            catalog->bad_references++;
            category->tree = NONE16;
        }
        category->name = catalog_string(catalog, be32(r + 4));
        category->first_child = be16(r + 8);
        category->children = be16(r + 10);
        category->first_own = be32(r + 12);
        category->own = be32(r + 16);
        category->first_all = be32(r + 20);
        category->all = be32(r + 24);
        if (!fits(category->first_own, category->own, catalog->entry_count)
            || !fits(category->first_all, category->all, catalog->entry_count)) {
            error = damaged(fault, "cats.dat", "has a game list outside catgames.dat");
            goto fail;
        }
        category->tile = catalog_slot(catalog, be32(r + 28), catalog->tile_slots);
        category->all_tile = catalog_slot(catalog, be32(r + 32), catalog->tile_slots);
    }
    mem_free(mem, raw);
    raw = NULL;
    /* Children follow their parent and name it: so every walk down ends, and visits a category once. */
    for (uint32_t i = 0; i < catalog->category_count; i++) {
        Category *category = &catalog->categories[i];
        uint32_t first = category->first_child, end = first + category->children;
        bool sound = category->children == 0 || (first > i && fits(first, category->children, catalog->category_count));
        for (uint32_t child = first; sound && child < end; child++)
            sound = catalog->categories[child].parent == i;
        if (!sound) {
            catalog->bad_references++;
            category->children = 0;
        }
    }

    error = load(mem, folder, "trees.dat", catalog->tree_count * tree_size, (void **)&raw, fault);
    if (error)
        goto fail;
    for (uint32_t i = 0; i < catalog->tree_count; i++) {
        const uint8_t *r = raw + i * tree_size;
        Tree *tree = &catalog->trees[i];
        tree->name = catalog_string(catalog, be32(r));
        tree->tab = catalog_string(catalog, be32(r + 4));
        tree->kind = r[8];
        tree->first_category = be16(r + 10);
        tree->categories = tree->kind == TREE_CATEGORIES ? be16(r + 12) : 0;
        tree->first_entry = be32(r + 16);
        tree->entries = tree->kind == TREE_GAMES ? be32(r + 20) : 0;
        if (!fits(tree->first_entry, tree->entries, catalog->entry_count)) {
            error = damaged(fault, "trees.dat", "has a game list outside catgames.dat");
            goto fail;
        }
        uint32_t first = tree->first_category, end = first + tree->categories;
        bool sound = fits(first, tree->categories, catalog->category_count);
        for (uint32_t top = first; sound && top < end; top++)
            sound = catalog->categories[top].parent == NONE16 && catalog->categories[top].tree == i;
        if (!sound) {
            catalog->bad_references++;
            tree->categories = 0;
        }
    }
    mem_free(mem, raw);
    raw = NULL;

    if (texts_size > 0) {
        if (!file_join(path, sizeof path, folder, "texts.dat") || !file_open(&catalog->texts, path)) {
            error = damaged(fault, "texts.dat", "can't be read");
            goto fail;
        }
        catalog->texts_size = texts_size;
    }
    return CATALOG_OK;

fail:
    mem_free(mem, raw);
    catalog_close(catalog);
    return error;
}

void catalog_close(Catalog *catalog)
{
    Mem *mem = catalog->mem;
    mem_free(mem, catalog->games);
    mem_free(mem, catalog->launches);
    mem_free(mem, catalog->trees);
    mem_free(mem, catalog->categories);
    mem_free(mem, catalog->entries);
    mem_free(mem, catalog->strings);
    if (catalog->texts_size > 0)
        file_close(&catalog->texts);
    memset(catalog, 0, sizeof *catalog);
    catalog->mem = mem;
}

bool catalog_read_text(const Catalog *catalog, const Game *game, char *text, uint32_t size)
{
    uint32_t length = game->text_size < size ? game->text_size : size - 1;
    text[0] = 0;
    if (length == 0)
        return true;
    if (!file_read(&catalog->texts, game->text, text, length))
        return false;
    text[length] = 0;
    /* Printable ISO-8859-1 and line feeds between paragraphs (stick-catalog.md 3). */
    for (uint32_t i = 0; i < length; i++) {
        uint8_t c = (uint8_t)text[i];
        if (c != 10 && (c < 32 || (c >= 127 && c < 160)))
            text[i] = '?';
    }
    return true;
}
