/* make shots: the screens drawn from the sample catalog into PPM pictures, to look at without an
   emulator (thea1200-frontend.md 5.7). Usage: shots <ui folder> <catalog folder> <out folder>. */
#define _XOPEN_SOURCE 700

#include "host/display_memory.h"
#include "ui/app.h"
#include "ui/widget/panel.h"

#include <stdio.h>
#include <stdlib.h>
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
    for (int i = 1; i <= 2; i++) {
        char *target = realpath(argv[i], NULL);
        snprintf(link, sizeof link, "%s/%s", folder, i == 1 ? "ui" : "catalog");
        if (!target || symlink(target, link) != 0)
            perror(argv[i]);
        free(target);
    }
    static const DisplayKind *const displays[] = {&display_memory, NULL};
    InputSource input = {&none};
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    app = calloc(1, sizeof *app);
    AppSetup setup = {displays, &input, folder, 10 << 20, "host", alert, stdout};
    if (!app_open(app, &mem, &setup))
        return 1;
    shot("message-games");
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
    app_close(app);
    free(app);
    return mem.used == 0 ? 0 : 1;
}
