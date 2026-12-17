#include "check.h"
#include "scripted.h"

#include "host/display_memory.h"
#include "ui/app.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { RETURN = 0x44, ESC = 0x45, RIGHT = 0x4E, LEFT = 0x4F };

static const DisplayKind *const memory[] = {&display_memory, NULL};
static int alerts;

static void alert(const char *headline, const char *text, const char *button)
{
    (void)headline, (void)text, (void)button;
    alerts++;
}

typedef struct {
    App *app;
    Mem mem;
    Script script;
} Run;

static bool run_open(Run *run, const char *folder, uint32_t free_memory)
{
    mem_init(&run->mem, UINT32_MAX);
    script_init(&run->script);
    run->app = calloc(1, sizeof *run->app);
    AppSetup setup = {memory, &run->script.source, folder, free_memory, "host", alert, stdout};
    return app_open(run->app, &run->mem, &setup);
}

static void run_close(Run *run)
{
    if (run->app->running || run->app->display.pixels)
        app_close(run->app);
    free(run->app);
    CHECK(run->mem.used == 0);
}

/* Passes of the loop until the script's events are all taken or the App ends. */
static void run_until_quiet(Run *run)
{
    for (int i = 0; i < 100 && run->app->running && run->script.next < run->script.count; i++)
        app_step(run->app, app_busy(run->app) ? 20 : 500);
}

static MessageKind page(const Run *run)
{
    return (MessageKind)run->app->message.kind;
}

void test_app_shows_the_library(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app", false), 10 << 20));
    /* The first start opens All games, drawn at once with plates (thea1200-frontend.md 1.5). */
    CHECK(app_top(run.app) == &run.app->library_screen.screen && run.app->library.count == 5);
    CHECK(run.app->display.flushed > 0 && run.script.window == NULL && app_busy(run.app));
    /* The tiles are read a few per pass; then, idle, the loop sleeps and draws nothing. */
    for (int i = 0; i < 10 && app_busy(run.app); i++)
        app_step(run.app, 20);
    CHECK(!app_busy(run.app) && run.app->cache.reads == 4 && run.app->hints.count == 4);
    uint32_t flushed = run.app->display.flushed, idle = run.app->idle;
    app_step(run.app, 500);
    app_step(run.app, 500);
    CHECK(run.app->display.flushed == flushed && run.script.last_wait == 500 && run.app->idle == idle + 2);
    run_close(&run);
}

void test_app_reads_no_tiles_while_a_slide_runs(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-slide", false), 10 << 20));
    /* A row scroll slides: the tiles wait until the rows are in place, so that no frame comes late. */
    Grid *grid = &run.app->library_screen.grid;
    grid->offset = grid->from = PITCH_Y;
    grid->started = grid->frame = run.script.now;
    for (int i = 0; i < 10 && grid->offset; i++) {
        CHECK(run.app->cache.reads == 0 && app_busy(run.app));
        app_step(run.app, 20);
    }
    CHECK(grid->offset == 0 && grid->cuts == 0 && grid->frames > 3);
    for (int i = 0; i < 10 && app_busy(run.app); i++)
        app_step(run.app, 20);
    CHECK(run.app->cache.reads == 4);
    run_close(&run);
}

void test_app_messages_of_a_missing_or_damaged_catalog(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-empty", true), 10 << 20));
    CHECK(page(&run) == MESSAGE_NO_CATALOG && run.app->message.buttons.count == 1);
    /* B does not leave it; A on "Quit to Workbench" does. */
    script_key(&run.script, 1000, ESC, true, 0, 0);
    script_key(&run.script, 1100, RETURN, true, 0, 0);
    script_key(&run.script, 1200, RETURN, false, 0, 0);
    run_until_quiet(&run);
    CHECK(!run.app->running && run.app->code == 0);
    run_close(&run);

    const char *folder = script_folder("app-damaged", false);
    char path[400], tmp[410];
    snprintf(path, sizeof path, "%s/catalog/games.dat", folder);
    snprintf(tmp, sizeof tmp, "%s.tmp", path);
    CHECK(file_replace(path, tmp, "short", 5));
    CHECK(run_open(&run, folder, 10 << 20));
    CHECK(page(&run) == MESSAGE_DAMAGED && strstr(run.app->message.details, "games.dat") != NULL);
    /* Details opens the fault. */
    script_key(&run.script, 1000, RIGHT, true, 0, 0);
    script_key(&run.script, 1100, RETURN, true, 0, 0);
    script_key(&run.script, 1200, RETURN, false, 0, 0);
    run_until_quiet(&run);
    CHECK(run.app->running && run.app->message.details_open && run.app->message.detail_count > 0);
    run_close(&run);
}

void test_app_little_memory_and_no_fonts(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-small", false), 2 << 20));
    CHECK(page(&run) == MESSAGE_NO_MEMORY && strstr(run.app->message.text, "2.0 MB are free") != NULL);
    run_close(&run);
    alerts = 0;
    char folder[400];
    snprintf(folder, sizeof folder, "%s/ui/title.fnt", script_folder("app-no-fonts", true));
    remove(folder);
    snprintf(folder, sizeof folder, "%.200s", test_path("app-no-fonts"));
    CHECK(!run_open(&run, folder, 10 << 20));
    CHECK(alerts == 1 && run.app->code == 20);
    run_close(&run);
}

void test_app_asks_before_quitting(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-quit", false), 10 << 20));
    /* Ctrl+Q asks; B closes the dialog. */
    script_key(&run.script, 1000, 0x10, true, 'q', QUALIFIER_CTRL);
    run_until_quiet(&run);
    CHECK(app_top(run.app) == &run.app->dialog.screen && run.app->dialog.buttons.focus == 1);
    uint32_t pixel = run.app->canvas.pixels[5 * 1280 + 5];
    CHECK(pixel != COLOUR_BG);
    script_key(&run.script, 1100, ESC, true, 0, 0);
    run_until_quiet(&run);
    CHECK(app_top(run.app) == &run.app->library_screen.screen && run.app->running);
    CHECK(run.app->canvas.pixels[5 * 1280 + 5] == COLOUR_BG);
    /* Again, then Left to "Quit to Workbench" and A. */
    script_key(&run.script, 1200, 0x10, true, 'q', QUALIFIER_CTRL);
    script_key(&run.script, 1300, LEFT, true, 0, 0);
    script_key(&run.script, 1400, RETURN, true, 0, 0);
    script_key(&run.script, 1500, RETURN, false, 0, 0);
    run_until_quiet(&run);
    CHECK(!run.app->running && run.app->code == 0);
    run_close(&run);
}

void test_app_takes_the_mouse(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-mouse", true), 10 << 20));
    app_step(run.app, 500);
    /* A click on the hint "A Quit to Workbench" does what it says. */
    Rect hint = run.app->hints.bounds[0];
    script_add(&run.script, 1000, (RawEvent){RAW_MOVE, 0, 0, 0, (int16_t)(hint.x + 2), (int16_t)(hint.y + 2)});
    run_until_quiet(&run);
    CHECK(run.app->hints.pointed == 0 && run.app->ui.device == DEVICE_MOUSE);
    script_add(&run.script, 1100, (RawEvent){RAW_BUTTON_DOWN, 0, 0, 0, (int16_t)(hint.x + 2), (int16_t)(hint.y + 2)});
    script_add(&run.script, 1200, (RawEvent){RAW_BUTTON_UP, 0, 0, 0, (int16_t)(hint.x + 2), (int16_t)(hint.y + 2)});
    run_until_quiet(&run);
    CHECK(!run.app->running);
    run_close(&run);

    CHECK(run_open(&run, script_folder("app-mouse", true), 10 << 20));
    Rect button = run.app->message.buttons.bounds[0];
    script_add(&run.script, 1000, (RawEvent){RAW_BUTTON_DOWN, 0, 0, 0, (int16_t)(button.x + 5), (int16_t)(button.y + 5)});
    script_add(&run.script, 1100, (RawEvent){RAW_BUTTON_UP, 0, 0, 0, (int16_t)(button.x + 5), (int16_t)(button.y + 5)});
    run_until_quiet(&run);
    CHECK(!run.app->running && run.app->code == 0);
    run_close(&run);
}

void test_app_ends_on_ctrl_c(void)
{
    Run run;
    CHECK(run_open(&run, script_folder("app-break", false), 10 << 20));
    script_add(&run.script, 1000, (RawEvent){RAW_BREAK, 0, 0, 0, 0, 0});
    run_until_quiet(&run);
    CHECK(!run.app->running);
    run_close(&run);
}
