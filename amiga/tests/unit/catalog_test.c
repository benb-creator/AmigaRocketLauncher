#define _POSIX_C_SOURCE 200809L

#include "check.h"

#include "base/be.h"
#include "cli.h"
#include "logic/catalog.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

/* The sample of stick-catalog.md 9, written by arl-store's tests. */
#define SAMPLE "tests/fixtures/catalog"

enum { HDR, GAMES, LAUNCH, TREES, CATS, CATGAMES, STRINGS, TEXTS, TILES, COVERS, FILES };
static const char *const names[FILES] = {"catalog.hdr", "games.dat", "launch.dat", "trees.dat", "cats.dat",
    "catgames.dat", "strings.dat", "texts.dat", "tiles.dat", "covers.dat"};

/* The sample's files in memory, to change and write elsewhere. */
typedef struct {
    uint8_t *data[FILES];
    uint32_t size[FILES];
} Sample;

static void sample_read(Sample *sample)
{
    for (int i = 0; i < FILES; i++) {
        char path[256];
        snprintf(path, sizeof path, "%s/%s", SAMPLE, names[i]);
        FILE *f = fopen(path, "rb");
        CHECK(f != NULL);
        fseek(f, 0, SEEK_END);
        sample->size[i] = (uint32_t)ftell(f);
        rewind(f);
        sample->data[i] = malloc(sample->size[i] + 1);
        CHECK(fread(sample->data[i], 1, sample->size[i], f) == sample->size[i]);
        fclose(f);
    }
}

static void sample_free(Sample *sample)
{
    for (int i = 0; i < FILES; i++)
        free(sample->data[i]);
}

static void write_file(const char *folder, const char *name, const uint8_t *data, uint32_t size)
{
    char path[512];
    snprintf(path, sizeof path, "%s/%s", folder, name);
    FILE *f = fopen(path, "wb");
    CHECK(f != NULL);
    if (f) {
        fwrite(data, 1, size, f);
        fclose(f);
    }
}

/* Writes the sample into the tests' folder under name; returns the folder. */
static const char *sample_write(const Sample *sample, const char *name)
{
    static char folder[512];
    strcpy(folder, test_path(name));
    mkdir(folder, 0755);
    for (int i = 0; i < FILES; i++)
        write_file(folder, names[i], sample->data[i], sample->size[i]);
    return folder;
}

static uint8_t *game_record(Sample *sample, int index)
{
    return sample->data[GAMES] + 64 * index;
}

static uint8_t *category_record(Sample *sample, int index)
{
    return sample->data[CATS] + 36 * index;
}

/* Everything a front end can reach from an open catalog, so the sanitizers see each access. */
static void walk(const Catalog *catalog)
{
    size_t length = 0;
    char text[64];
    for (uint32_t i = 0; i < catalog->game_count; i++) {
        const Game *game = &catalog->games[i];
        length += strlen(game->title) + strlen(game->publisher) + strlen(game->reason) + strlen(game->credit);
        for (uint32_t l = game->launch; l < game->launch + game->launches; l++)
            length += strlen(catalog->launches[l].drawer) + strlen(catalog->launches[l].kickstart);
        for (uint16_t c = game->genre; c != NONE16; c = catalog->categories[c].parent)
            length += strlen(catalog->categories[c].name);
        catalog_read_text(catalog, game, text, sizeof text);
        length += strlen(text);
    }
    for (uint32_t i = 0; i < catalog->category_count; i++) {
        const Category *category = &catalog->categories[i];
        for (uint32_t e = 0; e < category->all; e++)
            length += strlen(catalog->games[catalog->entries[category->first_all + e]].title);
        for (uint32_t c = category->first_child; c < category->first_child + category->children; c++)
            CHECK(catalog->categories[c].parent == i);
    }
    for (uint32_t i = 0; i < catalog->tree_count; i++) {
        const Tree *tree = &catalog->trees[i];
        for (uint32_t e = 0; e < tree->entries; e++)
            length += strlen(catalog->games[catalog->entries[tree->first_entry + e]].title);
        for (uint32_t c = tree->first_category; c < tree->first_category + tree->categories; c++)
            CHECK(catalog->categories[c].parent == NONE16);
    }
    CHECK(length > 0 || catalog->game_count == 0);
}

void test_catalog_reads_the_sample(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    CHECK(catalog_open(&catalog, &mem, SAMPLE, &fault) == CATALOG_OK);
    CHECK(catalog.major == 2 && catalog.minor == 1);
    CHECK(catalog.created == 1544918400u);
    CHECK(catalog.game_count == 6 && catalog.launch_count == 7 && catalog.tree_count == 8);
    CHECK(catalog.category_count == 17 && catalog.entry_count == 32);
    CHECK(catalog.tile_width == 4 && catalog.tile_height == 5 && catalog.cover_width == 6 && catalog.cover_height == 8);
    CHECK(catalog.bad_references == 0);
    if (catalog.game_count != 6 || catalog.category_count != 17 || catalog.tree_count != 8) {
        catalog_close(&catalog);
        return;
    }

    const Game *agony = &catalog.games[0];
    CHECK(agony->id == 101 && strcmp(agony->title, "Agony") == 0 && strcmp(agony->publisher, "Psygnosis") == 0);
    CHECK(agony->year == 1992 && agony->launches == 1 && agony->tile == 0 && agony->cover == 0);
    CHECK(strcmp(agony->credit, "From Wikipedia, CC BY-SA 4.0") == 0 && agony->section == 'A');
    CHECK(strcmp(catalog.categories[agony->genre].name, "Horizontal") == 0);
    const Launch *install = &catalog.launches[agony->launch];
    CHECK(install->method == METHOD_WHDLOAD && install->made_from == MADE_FROM_INSTALL);
    CHECK(strcmp(install->drawer, "Games/A/Agony") == 0 && strcmp(install->slave, "Agony.slave") == 0);
    CHECK(strcmp(install->quit_key, "F10") == 0 && install->returns == RETURNS && install->memory == 0x100000);

    const Game *borje = &catalog.games[1];
    CHECK(strcmp(borje->title, "B\xF6rje's Quest") == 0 && borje->publisher[0] == 0 && borje->year == 0);
    CHECK(borje->tile == NONE32 && borje->cover == NONE32 && (borje->flags & FLAG_NTSC) && borje->launches == 2);
    CHECK(borje->media == MEDIA_FLOPPIES && borje->disks == 2 && borje->players == 2);
    const Launch *generic = &catalog.launches[borje->launch + 1];
    CHECK(generic->made_from == MADE_FROM_GENERIC_SLAVE && generic->disks == 2 && strcmp(generic->disk_key, "F9") == 0);
    CHECK(generic->returns == RETURNS_NOT_TESTED && strcmp(generic->kickstart, "kick34005.A500") == 0);
    CHECK(generic->kickstart_size == 262144 && strstr(generic->options, "Custom1=2") != NULL);
    CHECK(catalog.launches[borje->launch].made_from == MADE_FROM_FILLED_INSTALL);

    const Game *cannon = &catalog.games[2];
    CHECK((cannon->flags & FLAG_FAVOURITE) && (cannon->flags & FLAG_MOUSE) && cannon->recent == 1);
    const Game *hard = &catalog.games[3];
    CHECK(hard->launches == 0 && strcmp(hard->reason, "Hard files are not supported yet.") == 0);
    CHECK(hard->media == MEDIA_HARD_FILE);
    const Game *demo = &catalog.games[4];
    CHECK(demo->kind == KIND_DEMO && demo->chipset == CHIPSET_AGA && demo->model == MODEL_A1200 && demo->recent == 2);
    /* 2.1: it starts from its archive. */
    const Launch *archive = &catalog.launches[demo->launch];
    CHECK(archive->method == METHOD_ARCHIVE && strcmp(archive->archive, "Demos/Lodz Demo.lha") == 0);
    CHECK(strcmp(archive->drawer, "LodzDemo") == 0 && strcmp(archive->slave, "LodzDemo.slave") == 0);
    CHECK(archive->unpacked == 1u << 20 && strcmp(archive->saves, "ARL/saves") == 0);
    CHECK(strcmp(archive->kickstart, "kick40068.A1200") == 0 && install->archive[0] == 0 && install->unpacked == 0);
    const Game *zool = &catalog.games[5];
    CHECK(strcmp(catalog.launches[zool->launch].quit_key, "Del") == 0 && (zool->flags & FLAG_CD32_PAD));
    CHECK(catalog.launches[zool->launch].returns == DOES_NOT_RETURN);

    CHECK(catalog.trees[0].kind == TREE_RECENT && strcmp(catalog.trees[0].tab, "Recent") == 0);
    CHECK(catalog.trees[1].kind == TREE_FAVOURITES && catalog.trees[5].kind == TREE_BROWSE_BY);
    CHECK(catalog.trees[6].tab[0] == 0 && strcmp(catalog.trees[6].name, "Years") == 0);
    const Tree *all = &catalog.trees[4];
    CHECK(all->kind == TREE_GAMES && all->entries == 5);
    static const uint32_t all_games[] = {0, 1, 2, 3, 5};
    for (uint32_t i = 0; i < 5 && all->entries == 5; i++)
        CHECK(catalog.entries[all->first_entry + i] == all_games[i]);
    const Tree *genres = &catalog.trees[2];
    CHECK(genres->kind == TREE_CATEGORIES && genres->categories == 4);
    const Category *shooter = &catalog.categories[genres->first_category];
    CHECK(strcmp(shooter->name, "Shooter") == 0 && shooter->children == 2 && shooter->own == 0 && shooter->all == 2);
    CHECK(shooter->tile != NONE32 && shooter->all_tile != NONE32);
    CHECK(strcmp(catalog.categories[shooter->first_child + 1].name, "Run and gun") == 0);
    const Tree *cannot = &catalog.trees[7];
    CHECK(cannot->entries == 1 && catalog.entries[cannot->first_entry] == 3);
    walk(&catalog);
    catalog_close(&catalog);
    CHECK(mem.used == 0);
}

void test_catalog_reads_descriptions(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    CHECK(catalog_open(&catalog, &mem, SAMPLE, &fault) == CATALOG_OK);
    char text[100];
    CHECK(catalog_read_text(&catalog, &catalog.games[0], text, sizeof text));
    CHECK(strcmp(text, "Agony is a horizontal shooter.\nIt was released in 1992.") == 0);
    CHECK(catalog_read_text(&catalog, &catalog.games[0], text, 6) && strcmp(text, "Agony") == 0);
    CHECK(catalog_read_text(&catalog, &catalog.games[1], text, sizeof text) && text[0] == 0);
    catalog_close(&catalog);
}

void test_catalog_without_a_header_is_missing(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    mkdir(test_path("no-catalog"), 0755);
    CHECK(catalog_open(&catalog, &mem, test_path("no-catalog"), &fault) == CATALOG_MISSING);
    CHECK(mem.used == 0);
}

void test_catalog_of_another_major_version(void)
{
    Sample sample;
    sample_read(&sample);
    set_be16(sample.data[HDR] + 4, 3);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    CHECK(catalog_open(&catalog, &mem, sample_write(&sample, "major3"), &fault) == CATALOG_OTHER_VERSION);
    CHECK(catalog.major == 3 && mem.used == 0);
    sample_free(&sample);
}

void test_catalog_finds_each_kind_of_damage(void)
{
    static const struct {
        const char *what;
        int file;      /* the file changed */
        uint32_t at;   /* where: a 4-byte value, or the new size with SHORTEN */
        uint32_t value;
        const char *damaged; /* the file catalog_open names */
    } cases[] = {
        {"magic", HDR, 0, 0x41524C58, "catalog.hdr"},
        {"record size", HDR, 48, 0x003F0024, "catalog.hdr"},
        {"too many categories", HDR, 24, 0xFFFF, "catalog.hdr"},
        {"too many games", HDR, 12, 0x7FFFFFFF, "catalog.hdr"},
        {"more games than the file has", HDR, 12, 7, "games.dat"},
        {"huge picture pack", HDR, 40, 0x10000000, "catalog.hdr"},
        {"more slots than the pack has", HDR, 40, 26, "tiles.dat"},
        {"more text than the file has", HDR, 36, 57, "texts.dat"},
        {"strings without their last 0", STRINGS, 0xFFFFFFFF, 0x41414141, "strings.dat"},
        {"a list with a game beyond games.dat", CATGAMES, 0, 6, "catgames.dat"},
        {"a category's list beyond catgames.dat", CATS, 20, 31, "cats.dat"},
        {"a tree's list beyond catgames.dat", TREES, 4 * 24 + 20, 33, "trees.dat"},
    };
    Sample sample;
    sample_read(&sample);
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        uint8_t *data = sample.data[cases[i].file];
        uint32_t at = cases[i].at == 0xFFFFFFFF ? sample.size[cases[i].file] - 4 : cases[i].at;
        uint32_t before = be32(data + at);
        set_be32(data + at, cases[i].value);
        Mem mem;
        mem_init(&mem, UINT32_MAX);
        Catalog catalog;
        CatalogFault fault = {"", ""};
        CatalogError error = catalog_open(&catalog, &mem, sample_write(&sample, "damage"), &fault);
        if (error != CATALOG_DAMAGED || strcmp(fault.file, cases[i].damaged) != 0)
            fprintf(stderr, "damage \"%s\": error %d, %s %s\n", cases[i].what, error, fault.file, fault.fault);
        CHECK(error == CATALOG_DAMAGED && strcmp(fault.file, cases[i].damaged) == 0);
        CHECK(mem.used == 0);
        set_be32(data + at, before);
    }
    /* Shortened and missing files. */
    for (int file = 0; file < FILES; file++) {
        uint32_t size = sample.size[file];
        for (uint32_t cut = 0; cut <= 1; cut++) {
            const char *folder = sample_write(&sample, "short");
            char path[600];
            snprintf(path, sizeof path, "%s/%s", folder, names[file]);
            if (cut)
                write_file(folder, names[file], sample.data[file], size - 1);
            else
                remove(path);
            Mem mem;
            mem_init(&mem, UINT32_MAX);
            Catalog catalog;
            CatalogFault fault = {"", ""};
            CatalogError error = catalog_open(&catalog, &mem, folder, &fault);
            CHECK(error == (file == HDR && !cut ? CATALOG_MISSING : CATALOG_DAMAGED));
            CHECK(file == HDR || strcmp(fault.file, names[file]) == 0);
            CHECK(mem.used == 0);
        }
    }
    sample_free(&sample);
}

void test_catalog_makes_bad_references_none(void)
{
    Sample sample;
    sample_read(&sample);
    uint32_t strings = sample.size[STRINGS];
    set_be32(game_record(&sample, 0) + 4, strings);          /* title */
    set_be32(game_record(&sample, 0) + 28, 1000);            /* tile */
    set_be16(game_record(&sample, 0) + 40, 17);              /* genre */
    set_be32(game_record(&sample, 0) + 20, 50);              /* description beyond texts.dat */
    set_be32(game_record(&sample, 1) + 16, 6);               /* launch range beyond launch.dat */
    game_record(&sample, 2)[55] = 'c';                       /* section */
    sample.data[LAUNCH][3] = 7;                              /* returns */
    set_be16(category_record(&sample, 0) + 8, 0);            /* Shooter's children start at itself */
    set_be16(category_record(&sample, 8), 7);                /* A names Demos as its parent */
    set_be16(category_record(&sample, 4), 5);                /* Horizontal's parent comes after it */
    set_be32(category_record(&sample, 1) + 28, 25);          /* Racing's tile */
    set_be16(sample.data[TREES] + 3 * 24 + 10, 8);           /* Folders start with A, which has a parent */
    uint32_t zool = be32(game_record(&sample, 5) + 4);
    sample.data[STRINGS][zool + 1] = 7;                      /* a control code in "Zool" */
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    CHECK(catalog_open(&catalog, &mem, sample_write(&sample, "references"), &fault) == CATALOG_OK);
    if (catalog.game_count == 6 && catalog.category_count == 17) {
        CHECK(catalog.games[0].title[0] == 0 && catalog.games[0].tile == NONE32);
        CHECK(catalog.games[0].genre == NONE16 && catalog.games[0].text_size == 0);
        CHECK(catalog.games[1].launches == 0 && catalog.games[2].section == '#');
        CHECK(catalog.launches[0].returns == RETURNS_NOT_TESTED);
        CHECK(catalog.categories[0].children == 0);
        CHECK(catalog.categories[6].children == 0);
        CHECK(catalog.categories[4].parent == NONE16 && catalog.categories[1].tile == NONE32);
        CHECK(catalog.trees[3].categories == 0);
        CHECK(strcmp(catalog.games[5].title, "Z?ol") == 0);
        CHECK(catalog.bad_references == 10);
        walk(&catalog);
    }
    catalog_close(&catalog);
    CHECK(mem.used == 0);
    sample_free(&sample);
}

/* A minor version adds fields at the end of records, files and header bytes (stick-catalog.md 3). */
void test_catalog_reads_a_longer_minor_version(void)
{
    Sample sample, longer;
    sample_read(&sample);
    sample_read(&longer);
    static const struct {
        int file, header;
    } records[] = {{GAMES, 48}, {LAUNCH, 50}, {TREES, 52}, {CATS, 54}};
    for (int r = 0; r < 4; r++) {
        int file = records[r].file;
        uint32_t size = be16(sample.data[HDR] + records[r].header), count = sample.size[file] / size;
        free(longer.data[file]);
        longer.size[file] = count * (size + 8);
        longer.data[file] = calloc(1, longer.size[file]);
        for (uint32_t i = 0; i < count; i++)
            memcpy(longer.data[file] + i * (size + 8), sample.data[file] + i * size, size);
        set_be16(longer.data[HDR] + records[r].header, (uint16_t)(size + 8));
    }
    free(longer.data[HDR]);
    longer.data[HDR] = calloc(1, 80);
    memcpy(longer.data[HDR], sample.data[HDR], 64);
    longer.size[HDR] = 80;
    for (int r = 0; r < 4; r++)
        set_be16(longer.data[HDR] + records[r].header, (uint16_t)(be16(sample.data[HDR] + records[r].header) + 8));
    set_be16(longer.data[HDR] + 6, 1);
    const char *folder = sample_write(&longer, "minor");
    write_file(folder, "extra.dat", (const uint8_t *)"new", 3);

    char *argv[] = {"arl", "list", (char *)folder};
    char old_list[8192], new_list[8192];
    FILE *out = tmpfile();
    CHECK(cli_run(3, argv, out) == 0);
    rewind(out);
    new_list[fread(new_list, 1, sizeof new_list - 1, out)] = 0;
    fclose(out);
    argv[2] = SAMPLE;
    out = tmpfile();
    CHECK(cli_run(3, argv, out) == 0);
    rewind(out);
    old_list[fread(old_list, 1, sizeof old_list - 1, out)] = 0;
    fclose(out);
    CHECK(strncmp(new_list, "Game list 2.1 ", 14) == 0);
    /* Everything after the version is the same. */
    CHECK(strlen(old_list) > 100 && strcmp(old_list + 14, new_list + 14) == 0);
    sample_free(&sample);
    sample_free(&longer);
}

/* xorshift32: the same rounds every time. */
static uint32_t next(uint32_t *seed)
{
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    return *seed;
}

void test_catalog_survives_random_damage(void)
{
    Sample sample;
    sample_read(&sample);
    const char *folder = sample_write(&sample, "random");
    char *argv[] = {"arl", "list", (char *)folder};
    FILE *out = fopen("/dev/null", "w");
    uint32_t seed = 12345, results[CATALOG_NO_MEMORY + 1] = {0};
    for (int round = 0; round < 1000; round++) {
        int file = (int)(next(&seed) % FILES);
        uint32_t size = sample.size[file];
        uint8_t *data = malloc(size + 1);
        memcpy(data, sample.data[file], size);
        switch (next(&seed) % 4) {
        case 0: /* bytes */
            for (uint32_t n = 1 + next(&seed) % 4; n > 0 && size > 0; n--)
                data[next(&seed) % size] = (uint8_t)next(&seed);
            break;
        case 1: /* a value that ends a range somewhere else */
            if (size >= 4) {
                static const uint32_t values[] = {0, 1, 0xFFFF, 0xFFFFFFFF, 0x7FFFFFFF, 0x10000, 6, 7, 17, 32};
                set_be32(data + (next(&seed) % (size / 4)) * 4, values[next(&seed) % 10]);
            }
            break;
        case 2: /* a 2-byte value */
            if (size >= 2)
                set_be16(data + (next(&seed) % (size / 2)) * 2, (uint16_t)(next(&seed) % 20));
            break;
        default: /* shorter */
            size = size ? next(&seed) % size : 0;
        }
        write_file(folder, names[file], data, size);
        Mem mem;
        mem_init(&mem, UINT32_MAX);
        Catalog catalog;
        CatalogFault fault;
        CatalogError error = catalog_open(&catalog, &mem, folder, &fault);
        results[error]++;
        if (error == CATALOG_OK) {
            walk(&catalog);
            catalog_close(&catalog);
        }
        CHECK(mem.used == 0);
        cli_run(3, argv, out);
        write_file(folder, names[file], sample.data[file], sample.size[file]);
        free(data);
    }
    fclose(out);
    /* Both kinds of rounds happened: damage found, and damage made none. */
    CHECK(results[CATALOG_OK] > 100 && results[CATALOG_DAMAGED] > 100);
    sample_free(&sample);
}

void test_catalog_without_memory(void)
{
    Catalog catalog;
    CatalogFault fault;
    for (uint32_t limit = 0; limit < 4000; limit += 50) {
        Mem mem;
        mem_init(&mem, limit);
        CatalogError error = catalog_open(&catalog, &mem, SAMPLE, &fault);
        CHECK(error == CATALOG_NO_MEMORY || error == CATALOG_OK);
        if (error == CATALOG_OK)
            catalog_close(&catalog);
        CHECK(mem.used == 0);
    }
}
