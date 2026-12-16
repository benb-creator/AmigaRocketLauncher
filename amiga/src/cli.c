#include "cli.h"

#include "base/clock.h"
#include "logic/launcher.h"

#include <stdlib.h>
#include <string.h>

/* "tile 3", or "no tile" for NONE32. */
static void print_slot(FILE *out, const char *what, uint32_t slot)
{
    if (slot == NONE32)
        fprintf(out, "no %s", what);
    else
        fprintf(out, "%s %lu", what, (unsigned long)slot);
}

/* The name of code in names, or "unknown". */
static const char *name_of(uint8_t code, const char *const *names, uint8_t count)
{
    return code < count ? names[code] : "unknown";
}

/* The category's path from its tree's top, "Shooter > Run and gun"; of a deeper one the 8 deepest
   levels. */
static void print_path(FILE *out, const Catalog *catalog, uint16_t category)
{
    uint16_t path[8];
    int depth = 0;
    for (; category != NONE16 && depth < 8; category = catalog->categories[category].parent)
        path[depth++] = category;
    while (depth-- > 0)
        fprintf(out, "%s%s", catalog->categories[path[depth]].name, depth ? " > " : "");
}

static void print_games(FILE *out, const Catalog *catalog)
{
    static const char *const kinds[] = {"game", "application", "demo", "disk magazine"};
    static const char *const media[] = {"floppy disks", "CD", "WHDLoad install", "hard file"};
    static const char *const chipsets[] = {"OCS", "ECS", "AGA"};
    static const char *const models[] = {"A500", "A500+", "A600", "A1200", "A4000", "CD32", "CDTV"};
    static const char *const players[] = {"players not known", "1 player", "2 players", "3 or more players"};
    static const char *const made_from[] = {"WHDLoad install", "WHDLoad install filled from disk images",
        "generic slave with disk images"};
    static const char *const returns[] = {"not tested whether it returns to ARL", "returns to ARL",
        "does not return to ARL: leaving it restarts the THEA1200"};
    fprintf(out, "\nGames\n");
    for (uint32_t i = 0; i < catalog->game_count; i++) {
        const Game *game = &catalog->games[i];
        fprintf(out, "%lu %s\n  id %lu, %s", (unsigned long)i, game->title, (unsigned long)game->id,
            name_of(game->kind, kinds, 4));
        if (game->kind > KIND_MAGAZINE)
            fprintf(out, " (kind %d: skipped)", game->kind);
        if (game->year)
            fprintf(out, ", %d", game->year);
        if (game->publisher[0])
            fprintf(out, ", %s", game->publisher);
        fprintf(out, ", %s", name_of(game->media, media, 4));
        if (game->disks)
            fprintf(out, " (%d)", game->disks);
        fprintf(out, ", %s, %s, %s, letter %c\n", name_of(game->chipset, chipsets, 3), name_of(game->model, models, 7),
            name_of(game->players, players, 4), game->section);
        fprintf(out, "  genre ");
        if (game->genre == NONE16)
            fprintf(out, "none");
        print_path(out, catalog, game->genre);
        fprintf(out, "; ");
        print_slot(out, "tile", game->tile);
        fprintf(out, ", ");
        print_slot(out, "cover", game->cover);
        fprintf(out, "; colour %04X", game->ambient);
        if (game->flags & FLAG_FAVOURITE)
            fprintf(out, "; favourite");
        if (game->recent)
            fprintf(out, "; recent rank %d", game->recent);
        if (game->flags & FLAG_NTSC)
            fprintf(out, "; NTSC");
        if (game->flags & FLAG_CD32_PAD)
            fprintf(out, "; CD32 pad");
        if (game->flags & FLAG_MOUSE)
            fprintf(out, "; mouse");
        fprintf(out, "\n");
        if (game->text_size)
            fprintf(out, "  description of %d bytes; %s\n", game->text_size, game->credit);
        if (game->launches == 0)
            fprintf(out, "  can't start on THEA1200: %s\n", game->reason[0] ? game->reason : "no reason given");
        for (uint32_t l = game->launch; l < game->launch + game->launches; l++) {
            const Launch *launch = &catalog->launches[l];
            fprintf(out, "  start %lu: ", (unsigned long)(l - game->launch + 1));
            if (launch->method != METHOD_WHDLOAD) {
                fprintf(out, "method %d, unknown: skipped\n", launch->method);
                continue;
            }
            fprintf(out, "WHDLoad, %s", name_of(launch->made_from, made_from, 3));
            if (launch->disks)
                fprintf(out, "; disks %d", launch->disks);
            fprintf(out, "\n    %s/%s %s\n    quit key %s", launch->drawer, launch->slave, launch->options,
                launch->quit_key);
            if (launch->disk_key[0])
                fprintf(out, ", next disk %s", launch->disk_key);
            if (launch->kickstart[0])
                fprintf(out, ", Kickstart %s (%lu bytes)", launch->kickstart, (unsigned long)launch->kickstart_size);
            if (launch->memory)
                fprintf(out, ", %lu bytes of memory", (unsigned long)launch->memory);
            fprintf(out, ", %s\n", returns[launch->returns]);
        }
    }
}

static void print_trees(FILE *out, const Catalog *catalog)
{
    static const char *const kinds[] = {"categories", "game list", "recently played", "favourites", "Browse by"};
    fprintf(out, "\nTrees\n");
    for (uint32_t t = 0; t < catalog->tree_count; t++) {
        const Tree *tree = &catalog->trees[t];
        fprintf(out, "%lu %s", (unsigned long)t, tree->name);
        if (tree->tab[0])
            fprintf(out, ", tab \"%s\"", tree->tab);
        fprintf(out, ": %s", name_of(tree->kind, kinds, 5));
        if (tree->kind > TREE_BROWSE_BY)
            fprintf(out, " (kind %d: skipped)", tree->kind);
        if (tree->kind == TREE_GAMES)
            fprintf(out, " (%lu)", (unsigned long)tree->entries);
        fprintf(out, "\n");
        if (tree->categories == 0)
            continue;
        /* Depth first without a stack: down to the first child, else on to the next sibling or
           up. catalog_open made sure that children follow and name their parent. */
        uint32_t index = tree->first_category;
        int depth = 1;
        for (;;) {
            const Category *category = &catalog->categories[index];
            fprintf(out, "%*s%s (%lu)", 2 * depth, "", category->name, (unsigned long)category->all);
            if (category->children)
                fprintf(out, ", own %lu, %d below", (unsigned long)category->own, category->children);
            fprintf(out, "; ");
            print_slot(out, "tile", category->tile);
            if (category->children) {
                fprintf(out, ", All ");
                print_slot(out, "tile", category->all_tile);
            }
            fprintf(out, "\n");
            if (category->children) {
                index = category->first_child;
                depth++;
                continue;
            }
            for (;;) {
                uint16_t parent = catalog->categories[index].parent;
                const Category *above = parent == NONE16 ? NULL : &catalog->categories[parent];
                uint32_t end = above ? above->first_child + above->children : tree->first_category + tree->categories;
                if (index + 1 < end) {
                    index++;
                    break;
                }
                if (parent == NONE16)
                    goto next_tree;
                index = parent;
                depth--;
            }
        }
    next_tree:;
    }
}

/* arl list [folder]: the catalog as text, to check a stick on the device without graphics. */
static int cli_list(const char *folder, FILE *out)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    switch (catalog_open(&catalog, &mem, folder, &fault)) {
    case CATALOG_OK:
        break;
    case CATALOG_MISSING:
        fprintf(out, "No game list on this stick: %s has no catalog.hdr.\n", folder);
        return 10;
    case CATALOG_OTHER_VERSION:
        fprintf(out, "No game list on this stick: the one in %s is of version %d, this ARL reads version 2.\n",
            folder, catalog.major);
        return 10;
    case CATALOG_DAMAGED:
        fprintf(out, "The game list on this stick is damaged: %s %s.\n", fault.file, fault.fault);
        return 10;
    case CATALOG_NO_MEMORY:
        fprintf(out, "Not enough memory for the game list.\n");
        return 20;
    }
    /* The Amiga's clock starts on 1978-01-01; days to a date as in Howard Hinnant's civil_from_days. */
    uint32_t days = catalog.created / 86400 + 2922 + 719468;
    uint32_t era = days / 146097, day_of_era = days % 146097;
    uint32_t year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    uint32_t day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    uint32_t month = (5 * day_of_year + 2) / 153, day = day_of_year - (153 * month + 2) / 5 + 1;
    month = month < 10 ? month + 3 : month - 9;
    fprintf(out, "Game list %d.%d of %04lu-%02lu-%02lu %02lu:%02lu: %lu games, %lu launch records, %lu trees, "
        "%lu categories, %lu tiles, %lu covers\n", catalog.major, catalog.minor,
        (unsigned long)(era * 400 + year_of_era + (month <= 2)), (unsigned long)month, (unsigned long)day,
        (unsigned long)(catalog.created % 86400 / 3600), (unsigned long)(catalog.created % 3600 / 60),
        (unsigned long)catalog.game_count, (unsigned long)catalog.launch_count, (unsigned long)catalog.tree_count,
        (unsigned long)catalog.category_count, (unsigned long)catalog.tile_slots, (unsigned long)catalog.cover_slots);
    if (catalog.bad_references)
        fprintf(out, "%lu references pointed outside the catalog and were left out\n",
            (unsigned long)catalog.bad_references);
    print_games(out, &catalog);
    print_trees(out, &catalog);
    catalog_close(&catalog);
    return 0;
}

/* What arl play hears from the launcher: the time from WHDLoad's return to being back. */
static void cli_back(void *observer, int what, uint32_t game)
{
    Launcher *launcher = observer;
    (void)game;
    if (what == LAUNCH_TAKE_BACK)
        log_add(launcher->log, "back %lu ms after WHDLoad returned", (unsigned long)(clock_ms() - launcher->returned));
}

int cli_play(const char *id, const char *stick, Listener screen, FILE *out)
{
    char folder[256];
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Catalog catalog;
    CatalogFault fault;
    if (!file_join(folder, sizeof folder, stick, "ARL/catalog") || catalog_open(&catalog, &mem, folder, &fault)) {
        fprintf(out, "No game list on %s.\n", stick);
        return 10;
    }
    uint32_t wanted = (uint32_t)strtoul(id, NULL, 10), game = 0;
    while (game < catalog.game_count && catalog.games[game].id != wanted)
        game++;
    State state;
    file_join(folder, sizeof folder, stick, "ARL/state");
    state_open(&state, &mem, folder, catalog.created);
    Library library;
    bool opened = game < catalog.game_count && library_open(&library, &catalog, &state, &mem);
    int code = 10;
    if (opened) {
        library_restore(&library);
        Runner runner = {0};
        Log log;
        log_init(&log);
        Launcher launcher;
        launcher_open(&launcher, &catalog, &library, &state, &runner, &log, stick, "DEVS:Kickstarts");
        if (screen.call)
            listeners_add(&launcher.listeners, screen);
        listeners_add(&launcher.listeners, (Listener){cli_back, &launcher});
        LaunchResult result = launcher_play(&launcher, game, clock_ms());
        if (result == LAUNCH_STARTED) {
            log_add(&log, "the launch screen would stand %ld ms now", (long)(int32_t)(launcher.until - clock_ms()));
            launcher_tick(&launcher, launcher.until);
            result = launcher.result;
        }
        fwrite(log.text, 1, log.used, out);
        fprintf(out, "%s: result %d, WHDLoad's code %ld\n", catalog.games[game].title, result, (long)launcher.code);
        code = result == LAUNCH_FINE ? 0 : 10;
        library_close(&library);
    } else {
        fprintf(out, "No game with id %s.\n", id);
    }
    state_close(&state);
    catalog_close(&catalog);
    return code;
}

int cli_run(int argc, char **argv, FILE *out)
{
    const char *command = argc > 1 ? argv[1] : "version";
    if (strcmp(command, "version") == 0) {
        fprintf(out, "Amiga Rocket Launcher %s (%s)\n", ARL_VERSION, ARL_DATE);
        return 0;
    }
    if (strcmp(command, "list") == 0)
        return cli_list(argc > 2 ? argv[2] : "PROGDIR:catalog", out);
    if (strcmp(command, "play") == 0 && argc > 2) {
        int code = clock_open() ? cli_play(argv[2], argc > 3 ? argv[3] : "PROGDIR:/", (Listener){NULL, NULL}, out) : 20;
        clock_close();
        return code;
    }
    fprintf(out, "Unknown command \"%s\". Commands: version, list [folder of the catalog], "
        "play <game id> [stick], bench [p96|cgx|chunky8]\n", command);
    return 10;
}
