/* make shots: the screens drawn from the sample catalog into PPM pictures, to look at without an
   emulator (thea1200-frontend.md 5.7). Usage: shots <ui folder> <catalog folder> <out folder>. */
#define _XOPEN_SOURCE 700

#include "base/be.h"
#include "host/display_memory.h"
#include "ui/app.h"
#include "ui/widget/panel.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

/* Input that never comes. */
static uint32_t none_wait(InputSource *source, uint32_t ms)
{
    (void)source, (void)ms;
    return 0;
}

static bool none_next(InputSource *source, RawEvent *event)
{
    (void)source, (void)event;
    return false;
}

static uint32_t none_pad(InputSource *source, uint8_t port)
{
    (void)source, (void)port;
    return 0;
}

static void none_pointer(InputSource *source, bool shown)
{
    (void)source, (void)shown;
}

static void none_attach(InputSource *source, void *window)
{
    (void)source, (void)window;
}

static const InputSourceKind none = {none_wait, none_next, none_pad, none_pointer, none_attach};

static void alert(const char *headline, const char *text, const char *button)
{
    printf("alert: %s - %s [%s]\n", headline, text, button);
}

/* A panel as the Menu panel will fill it. */
typedef struct {
    Screen screen;
    Panel panel;
} Demo;

static void demo_input(Screen *screen, App *app, const InputEvent *event)
{
    (void)screen, (void)app, (void)event;
}

static void demo_draw(Screen *screen, Ui *ui)
{
    panel_draw(&((Demo *)screen)->panel, ui);
}

static uint32_t demo_hints(Screen *screen, Hint *hints)
{
    (void)screen;
    hints[0] = (Hint){ROLE_A, 0, "Choose"};
    hints[1] = (Hint){ROLE_B, 0, "Close"};
    return 2;
}

static const ScreenKind demo_kind = {demo_input, demo_draw, demo_hints, NULL, NULL, DARKEN_PANEL};

/* The sample catalog as the pictures need it, in folder to: tiles and covers at their real sizes
   (the sample's are 4×5 and 6×8) as a gradient per slot, and Agony with a description longer than
   Details shows. tests/e2e/ takes it from here too. */
static bool shots_catalog(const char *from, const char *to)
{
    /* A catalog with pictures at the front end's sizes is used as it is. */
    char header[700];
    uint8_t head[64];
    snprintf(header, sizeof header, "%s/catalog.hdr", from);
    FILE *file = fopen(header, "rb");
    bool sized = file && fread(head, 1, sizeof head, file) == sizeof head && be16(head + 56) == 144 && be16(head + 58) == 180;
    if (file)
        fclose(file);
    if (sized) {
        char *target = realpath(from, NULL);
        bool linked = target && symlink(target, to) == 0;
        free(target);
        return linked;
    }
    static const char *const names[] = {"catalog.hdr", "games.dat", "launch.dat", "trees.dat", "cats.dat",
        "catgames.dat", "strings.dat", "texts.dat"};
    static const char text[] = "Agony is a horizontally scrolling shooter in which the player, turned into an owl, flies "
        "over seas, forests and the ruins of a castle to reach the source of a power that a sorcerer wants for "
        "himself.\nEach of its six levels ends with a guardian. Spells picked up on the way change the owl's shot, and "
        "two of them can be kept for later. The backgrounds scroll in several layers, and between the levels a "
        "pianist's theme plays over a painted picture.\nThe game was written for the Amiga and came out in 1992. "
        "Reviewers praised its looks and its music and found it short and hard; it was the last shooter its "
        "publisher made for the Amiga.\nA version for the CD32 was planned and dropped. Owners of the "
        "game remember the loading times of its six disks as much as the game: the music on the first disk alone "
        "kept the drive busy for a minute, and a second drive helped little.\nPlayers who finish it see a short "
        "end sequence and the names of the team over the last of the painted pictures.\nThis text is made up for the pictures of the front end and says nothing "
        "true about the game.";
    static const uint8_t colours[][3] = {{0x3B, 0x5B, 0xA8}, {0xA8, 0x3B, 0x5B}, {0x2E, 0x8A, 0x6B},
        {0xC8, 0x8A, 0x2B}, {0x6B, 0x3B, 0xA8}, {0x2B, 0x8A, 0xC8}, {0x8A, 0x6B, 0x3B}};
    static uint8_t data[1 << 16];
    uint32_t texts = 0, slots[2] = {0, 0};
    mkdir(to, 0755);
    for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
        char path[700];
        snprintf(path, sizeof path, "%s/%s", from, names[i]);
        FILE *f = fopen(path, "rb");
        size_t size = f ? fread(data, 1, sizeof data - sizeof text, f) : 0;
        if (f)
            fclose(f);
        if (i == 0) {
            if (size < 64)
                return false;
            texts = be32(data + 36);
            slots[0] = be32(data + 40);
            slots[1] = be32(data + 44);
            set_be32(data + 36, texts + (uint32_t)sizeof text);
            static const uint16_t sizes[] = {144, 180, 224, 280};
            for (int s = 0; s < 4; s++)
                set_be16(data + 56 + 2 * s, sizes[s]);
        } else if (i == 1) {
            set_be32(data + 20, texts);
            set_be16(data + 36, (uint16_t)(sizeof text - 1));
        } else if (i == 7) {
            memcpy(data + texts, text, sizeof text);
            size = texts + sizeof text;
        }
        snprintf(path, sizeof path, "%s/%s", to, names[i]);
        f = fopen(path, "wb");
        if (!f || fwrite(data, 1, size, f) != size)
            return false;
        fclose(f);
    }
    for (int pack = 0; pack < 2; pack++) {
        int w = pack ? 224 : 144, h = pack ? 280 : 180;
        char path[700];
        snprintf(path, sizeof path, "%s/%s", to, pack ? "covers.dat" : "tiles.dat");
        FILE *f = fopen(path, "wb");
        if (!f)
            return false;
        for (uint32_t slot = 0; slot < slots[pack]; slot++) {
            const uint8_t *c = colours[slot % (sizeof colours / sizeof colours[0])];
            for (int y = 0; y < h; y++) {
                /* From the colour at the top to a third of it at the bottom; a lighter band where a
                   title would be. */
                int keep = 96 - 64 * y / h + (y > h / 10 && y < h / 4 ? 40 : 0);
                uint16_t pixel = RGB565(c[0] * keep / 136, c[1] * keep / 136, c[2] * keep / 136);
                for (int x = 0; x < w; x++) {
                    fputc(pixel >> 8, f);
                    fputc(pixel & 0xFF, f);
                }
            }
        }
        fclose(f);
    }
    return true;
}

static App *app;
static const char *out;

static void shot(const char *name)
{
    Screen *top = app_top(app);
    Hint hints[HINTS];
    hints_set(&app->hints, &app->ui, hints, top->kind->hints(top, hints));
    app_redraw(app);
    char path[512];
    snprintf(path, sizeof path, "%s/%s.ppm", out, name);
    if (!display_memory_save(&app->display, path))
        printf("can't write %s\n", path);
}

static void press(uint8_t role)
{
    InputEvent event = {role, DEVICE_KEYBOARD, false, 0, 0, 0};
    app_top(app)->kind->input(app_top(app), app, &event);
}

/* A slide at its end and the tiles wanted read, then the page drawn. */
static void library_shot(const char *name)
{
    LibraryScreen *page = &app->library_screen;
    if (page->grid.offset)
        page->screen.kind->tick(&page->screen, app, app->input.now + SLIDE_MS);
    while (cache_busy(&app->cache))
        cache_step(&app->cache, 3);
    shot(name);
}

/* The Library: top level, a category, inside "All", a game that can't start, the top bar and the
   location line with the focus, a slide half way, the View panel. */
static void library_shots(void)
{
    LibraryScreen *page = &app->library_screen;
    Library *library = &app->library;
    library_shot("library-all");
    /* The first game that can't start, found by its letter, then pointed at. */
    for (uint32_t i = 0; i < library->count; i++) {
        Entry entry = library_entry(library, i);
        if (entry.kind != ENTRY_GAME || app->catalog.games[entry.index].launches)
            continue;
        InputEvent letter = {ROLE_LETTER, DEVICE_KEYBOARD, false, (char)app->catalog.games[entry.index].section, 0, 0};
        page->screen.kind->input(&page->screen, app, &letter);
        Rect tile = grid_tile(&page->grid, i);
        InputEvent point = {ROLE_POINT, DEVICE_MOUSE, false, 0, (int16_t)(tile.x + 5), (int16_t)(tile.y + 5)};
        page->screen.kind->input(&page->screen, app, &point);
        break;
    }
    library_shot("library-cannot-start");
    /* Down a row as a slide, drawn half way, then at its end. */
    press(ROLE_DOWN);
    page->screen.kind->tick(&page->screen, app, app->input.now + 30);
    while (cache_busy(&app->cache))
        cache_step(&app->cache, 3);
    shot("library-slide");
    library_shot("library-scrolled");
    for (uint16_t t = 0; t < app->catalog.tree_count; t++)
        if (app->catalog.trees[t].kind == TREE_CATEGORIES) {
            library_screen_open_tree(page, t);
            break;
        }
    library_shot("library-genres");
    press(ROLE_A);
    library_shot("library-category");
    press(ROLE_A);
    library_shot("library-category-all");
    press(ROLE_UP);
    press(ROLE_RIGHT);
    library_shot("library-location");
    press(ROLE_HOME);
    app->ui.device = DEVICE_PAD;
    library_shot("library-tabs-pad");
    app->ui.device = DEVICE_KEYBOARD;
    press(ROLE_X);
    library_shot("view-panel");
    app_pop(app);
}

int main(int argc, char **argv)
{
    if (argc != 4) {
        fprintf(stderr, "usage: shots <ui folder> <catalog folder> <out folder>\n");
        return 2;
    }
    out = argv[3];
    char folder[512], link[600];
    snprintf(folder, sizeof folder, "%s/arl", out);
    mkdir(folder, 0755);
    snprintf(link, sizeof link, "%s/state", folder);
    mkdir(link, 0755);
    char *target = realpath(argv[1], NULL);
    snprintf(link, sizeof link, "%s/ui", folder);
    if (!target || symlink(target, link) != 0)
        perror(argv[1]);
    free(target);
    snprintf(link, sizeof link, "%s/catalog", folder);
    if (!shots_catalog(argv[2], link))
        printf("can't write the catalog for the pictures into %s\n", link);
    static const DisplayKind *const displays[] = {&display_memory, NULL};
    InputSource input = {&none};
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    app = calloc(1, sizeof *app);
    AppSetup setup = {displays, &input, folder, 10 << 20, "host", alert, stdout};
    if (!app_open(app, &mem, &setup))
        return 1;
    library_shots();
    app_show_message(app, MESSAGE_NO_CATALOG, NULL, 0);
    shot("message-no-catalog");
    app_show_message(app, MESSAGE_DAMAGED, "games.dat: is shorter than the header says", 0);
    shot("message-damaged");
    press(ROLE_RIGHT);
    press(ROLE_A);
    shot("message-damaged-details");
    app_show_message(app, MESSAGE_UNREADABLE, NULL, 0);
    shot("message-unreadable");
    app_show_message(app, MESSAGE_NO_MEMORY, NULL, 2202009);
    shot("message-no-memory");
    app_ask_quit(app);
    shot("dialog-quit");
    static const DialogText whdload = {"WHDLoad is not on this stick",
        "Prepare the stick again with ARL on a PC that is online.", NULL, {"OK"}, 1, 0, 0};
    app_ask(app, NULL, 9, &whdload);
    shot("dialog-no-whdload");
    static const DialogText failed = {"WHDLoad could not be started",
        "Prepare the stick again with ARL on a PC that is online.", "Execute failed: object not found (205)",
        {"OK"}, 1, 0, 0};
    app_ask(app, NULL, 9, &failed);
    press(ROLE_RIGHT);
    press(ROLE_A);
    shot("dialog-details");
    app_pop(app);
    Demo demo;
    demo.screen.kind = &demo_kind;
    panel_init(&demo.panel, "Agony");
    static const PanelRow rows[] = {{"Add to favourites", ICON_STAR, 0}, {"About", ICON_INFO, 0},
        {"Quit to Workbench", ICON_EXIT, 0}};
    panel_set_rows(&demo.panel, &app->ui, rows, 3, 0);
    demo.panel.note = "Can't save to the stick";
    demo.screen.bounds = demo.panel.bounds;
    app_push(app, &demo.screen);
    shot("panel");
    app->ui.device = DEVICE_PAD;
    shot("panel-pad");
    app->ui.device = DEVICE_MOUSE;
    shot("panel-mouse");

    /* Details, Reader, Menu, About and the launch screen (B09), over the first page. */
    app_pop(app);
    app->ui.device = DEVICE_KEYBOARD;
    app_show_details(app, 0);
    shot("details");
    press(ROLE_UP);
    shot("details-description");
    press(ROLE_A);
    shot("reader");
    press(ROLE_R);
    press(ROLE_R);
    shot("reader-end");
    press(ROLE_B);
    press(ROLE_DOWN);
    press(ROLE_RIGHT);
    press(ROLE_A);
    shot("details-favourite-focused");
    press(ROLE_LEFT);
    app->ui.device = DEVICE_PAD;
    shot("details-favourite-pad");
    app->ui.device = DEVICE_KEYBOARD;
    press(ROLE_MENU);
    shot("menu");
    press(ROLE_DOWN);
    press(ROLE_A);
    shot("about");
    press(ROLE_B);
    press(ROLE_B);
    press(ROLE_B);
    app_show_details(app, 3);
    shot("details-cannot-start");
    press(ROLE_B);
    /* Cannon Fodder's last start here: a file could not be read, WHDLoad named the AmigaDOS error. */
    library_add_start(&app->library, 2, 0);
    state_set_result(&app->state, app->catalog.games[2].id, 0, 101, 205);
    app_show_details(app, 2);
    shot("details-failed");
    press(ROLE_B);
    app_show_details(app, 5);
    shot("details-does-not-return");
    press(ROLE_B);
    library_add_start(&app->library, 5, 0);
    state_set_result(&app->state, app->catalog.games[5].id, 0, STATE_AT_ONCE, 0);
    app_show_details(app, 5);
    shot("details-failed-does-not-return");
    app->launcher.game = 5;
    launch_init(&app->launch, app, app->details.cover);
    app_push(app, &app->launch.screen);
    shot("launch-does-not-return");
    app_pop(app);
    press(ROLE_B);
    app_show_details(app, 1);
    shot("details-no-cover");
    press(ROLE_B);
    app_show_details(app, 0);
    app->launcher.game = 0;
    launch_init(&app->launch, app, app->details.cover);
    app_push(app, &app->launch.screen);
    shot("launch");
    app_pop(app);
    /* Lodz Demo from its archive, half unpacked. */
    app->launcher.game = 4;
    app->launcher.record = 0;
    app->launcher.progress = 1u << 19;
    launch_init(&app->launch, app, NULL);
    app_push(app, &app->launch.screen);
    shot("launch-unpacking");
    app_close(app);
    free(app);
    return mem.used == 0 ? 0 : 1;
}
