#define _POSIX_C_SOURCE 200809L

#include "check.h"
#include "scripted.h"

#include "base/be.h"
#include "base/date.h"
#include "host/display_memory.h"
#include "host/run_fake.h"
#include "ui/app.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

/* Details, Reader, Menu, About and a start from Details, through the App with the sample catalog
   on a stick in the tests' folder: ARL/ with the catalog, the test fonts and WHDLoad; the installs
   of Agony, Cannon Fodder and Zool (stick-catalog.md 9). Games: 0 Agony, 1 Börje's Quest (needs
   kick34005.A500, which is not there), 2 Cannon Fodder, 3 Hard Drivin' (can't start), 5 Zool
   (does not return). */

enum { RETURN = 0x44, ESC = 0x45, UP = 0x4C, DOWN = 0x4D, RIGHT = 0x4E, LEFT = 0x4F, F10 = 0x59, KEY_D = 0x22 };

static const DisplayKind *const memory[] = {&display_memory, NULL};

static void alert(const char *headline, const char *text, const char *button)
{
    (void)headline, (void)text, (void)button;
}

typedef struct {
    App *app;
    Mem mem;
    Script script;
    struct RunScript runs;
    char stick[300], arl[320];
    uint32_t at; /* time of the next scripted key */
} Run;

/* A file of size bytes at dir/name, its folders made. */
static void put(const char *dir, const char *name, const void *data, uint32_t size)
{
    char path[700];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    for (char *slash = strchr(path + strlen(dir) + 1, '/'); slash; slash = strchr(slash + 1, '/')) {
        *slash = 0;
        mkdir(path, 0755);
        *slash = '/';
    }
    FILE *f = fopen(path, "wb");
    CHECK(f != NULL);
    if (f) {
        fwrite(data, 1, size, f);
        fclose(f);
    }
}

/* Reads or writes size bytes at offset of the catalog's file name. */
static void patch(const Run *run, const char *name, uint32_t offset, void *data, uint32_t size, bool write)
{
    char path[700];
    snprintf(path, sizeof path, "%s/catalog/%s", run->arl, name);
    FILE *f = fopen(path, "r+b");
    CHECK(f != NULL);
    if (!f)
        return;
    fseek(f, (long)offset, SEEK_SET);
    CHECK(write ? fwrite(data, 1, size, f) == size : fread(data, 1, size, f) == size);
    fclose(f);
}

/* Agony gets a description of several paragraphs, longer than Details shows. */
static void long_description(Run *run)
{
    static const char sentence[] = "The ship flies over a sea of mist while owls attack in waves. ";
    char text[3000] = "";
    for (int i = 0; i < 40; i++) {
        strcat(text, sentence);
        if (i % 8 == 7)
            text[strlen(text) - 1] = '\n';
    }
    uint32_t length = (uint32_t)strlen(text) + 1;
    uint8_t header[64], game[64];
    patch(run, "catalog.hdr", 0, header, 64, false);
    uint32_t texts = be32(header + 36);
    patch(run, "texts.dat", texts, text, length, true);
    set_be32(header + 36, texts + length);
    patch(run, "catalog.hdr", 0, header, 64, true);
    patch(run, "games.dat", 0, game, 64, false);
    set_be32(game + 20, texts);
    set_be16(game + 36, (uint16_t)(length - 1));
    patch(run, "games.dat", 0, game, 64, true);
}

/* The stick, without opening ARL. */
static void stick_make(Run *run, const char *name, bool whdload)
{
    memset(run, 0, sizeof *run);
    snprintf(run->stick, sizeof run->stick, "%s", test_path(name));
    mkdir(run->stick, 0755);
    char arl[320];
    snprintf(arl, sizeof arl, "%s/ARL", name);
    snprintf(run->arl, sizeof run->arl, "%s", script_folder(arl, false));
    uint8_t slave[64] = {0, 0, 3, 0xF3};
    memcpy(slave + 32, "\x70\xFF\x4E\x75WHDLOADS", 12);
    set_be16(slave + 44, 17);
    put(run->stick, "Games/A/Agony/Agony.slave", slave, sizeof slave);
    put(run->stick, "Games/C/Cannon Fodder/CannonFodder.slave", slave, sizeof slave);
    put(run->stick, "Games/Zool/Zool.slave", slave, sizeof slave);
    put(run->stick, "Games/B/B\xF6rje's Quest/BorjesQuest.slave", slave, sizeof slave);
    if (whdload)
        put(run->stick, "ARL/WHDLoad", slave, 16);
}

static void run_open(Run *run)
{
    mem_init(&run->mem, UINT32_MAX);
    script_init(&run->script);
    run->at = 2000;
    run->app = calloc(1, sizeof *run->app);
    AppSetup setup = {memory, &run->script.source, run->arl, 10 << 20, "host", alert, stdout};
    CHECK(app_open(run->app, &run->mem, &setup));
    run->app->runner.script = &run->runs;
}

static void run_close(Run *run)
{
    if (run->app->running || run->app->display.pixels)
        app_close(run->app);
    free(run->app);
    CHECK(run->mem.used == 0);
}

/* Presses and releases a key, then passes of the loop until the script's events are taken. */
static void press(Run *run, uint8_t code, char letter, uint8_t qualifiers)
{
    script_key(&run->script, run->at, code, true, letter, qualifiers);
    script_key(&run->script, run->at + 50, code, false, letter, qualifiers);
    run->at += 100;
    for (int i = 0; i < 100 && run->app->running && run->script.next < run->script.count; i++)
        app_step(run->app, app_busy(run->app) ? 20 : 500);
}

/* Passes of the loop for ms of the script's clock. */
static void run_for(Run *run, uint32_t ms)
{
    uint32_t until = run->script.now + ms;
    while (run->app->running && (int32_t)(run->script.now - until) < 0)
        app_step(run->app, app_busy(run->app) ? 20 : 500);
    run->at = run->script.now + 100;
}

static Screen *top(const Run *run)
{
    return app_top(run->app);
}

void test_details_of_a_game_and_back(void)
{
    Run run;
    stick_make(&run, "details-show", true);
    run_open(&run);
    App *app = run.app;
    Screen *page = top(&run);
    app_show_details(app, 0);
    DetailsScreen *d = &app->details;
    CHECK(top(&run) == &d->screen && d->game == 0 && d->text != NULL);
    CHECK(d->buttons.active && d->buttons.focus == 0 && !d->buttons.items[0].disabled);
    CHECK(strstr(d->facts, "1992") != NULL && strstr(d->facts, "Psygnosis") != NULL);
    CHECK(strstr(d->path, app->catalog.trees[app->library.tree].name) == d->path);
    CHECK(strstr(d->keys, "Back to ARL: ") == d->keys && !d->stays);
    CHECK(strstr(d->source, "Agony") != NULL && strstr(d->source, "WHDLoad install") != NULL);
    CHECK(d->failure[0] == 0 && !text_cut(&d->description));
    /* The first pass draws the page with its hints. */
    app_step(app, 500);
    CHECK(app->hints.count == 3 && strcmp(app->hints.items[0].word, "Play") == 0);
    /* Up reaches the Back button, as the description is not cut; A on it goes back. */
    press(&run, UP, 0, 0);
    CHECK(d->back.focused && !d->buttons.active);
    press(&run, DOWN, 0, 0);
    CHECK(d->buttons.active);
    press(&run, ESC, 0, 0);
    CHECK(top(&run) == page && d->text == NULL);
    app_show_details(app, 0);
    press(&run, UP, 0, 0);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == page);
    run_close(&run);
}

void test_details_favourite_changes_and_is_saved(void)
{
    Run run;
    stick_make(&run, "details-favourite", true);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 0);
    CHECK(!library_favourite(&app->library, 0));
    press(&run, RIGHT, 0, 0);
    CHECK(app->details.buttons.focus == 1);
    press(&run, RETURN, 0, 0);
    CHECK(library_favourite(&app->library, 0));
    app_step(app, 500);
    CHECK(strcmp(app->hints.items[0].word, "Remove from favourites") == 0);
    /* Saved at once. */
    char folder[400];
    snprintf(folder, sizeof folder, "%s/state", run.arl);
    State saved;
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    state_open(&saved, &mem, folder, app->catalog.created);
    CHECK(state_game(&saved, 101).flags == (STATE_FAVOURITE_CHANGED | STATE_FAVOURITE));
    state_close(&saved);
    /* Ctrl+D takes it out again. */
    press(&run, KEY_D, 'd', QUALIFIER_CTRL);
    CHECK(!library_favourite(&app->library, 0));
    run_close(&run);
}

void test_details_of_a_game_that_cannot_start(void)
{
    Run run;
    stick_make(&run, "details-cannot", true);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 3);
    DetailsScreen *d = &app->details;
    CHECK(d->buttons.items[0].disabled && d->buttons.focus == 1);
    CHECK(d->note.count == 1 && strstr(d->note.text, "Hard files") != NULL);
    CHECK(d->keys[0] == 0 && d->source[0] == 0);
    press(&run, LEFT, 0, 0);
    press(&run, RETURN, 0, 0);
    CHECK(d->buttons.focus == 0 && top(&run) == &d->screen && !app->launcher.due && run.app->runner.runs == 0);
    run_close(&run);
}

void test_details_play_and_back(void)
{
    Run run;
    stick_make(&run, "details-play", true);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 0);
    press(&run, RETURN, 0, 0);
    /* The launch screen stands 500 ms; then WHDLoad runs and the App takes everything back. */
    CHECK(top(&run) == &app->launch.screen && app->launcher.due && app_busy(app));
    CHECK(strstr(app->launch.keys, "Back to ARL") != NULL && !app->launch.stays);
    CHECK(app->runner.runs == 0);
    run_for(&run, 600);
    CHECK(app->runner.runs == 1 && strstr(run.runs.drawers[0], "Games/A/Agony") != NULL);
    CHECK(top(&run) == &app->details.screen && app->details.buttons.active && app->details.buttons.focus == 0);
    CHECK(app->display.pixels != NULL && app->details.failure[0] == 0);
    CHECK(strstr(app->log.text, "Details complete") != NULL);
    StateGame agony = state_game(&app->state, 101);
    CHECK(agony.starts == 1 && agony.result == 0 && app->state.session.screen == SCREEN_DETAILS);
    /* The keys of the game count again once released. */
    press(&run, DOWN, 0, 0);
    CHECK(app->details.buttons.active);
    run_close(&run);
}

void test_details_failed_starts(void)
{
    Run run;
    stick_make(&run, "details-failed", true);
    run_open(&run);
    App *app = run.app;
    run.runs.codes[0] = 20;
    run.runs.codes[1] = 109;
    run.runs.codes[2] = RUN_FAILS;
    app_show_details(app, 0);
    press(&run, RETURN, 0, 0);
    run_for(&run, 600);
    CHECK(strstr(app->details.failure, "not enough memory") != NULL);
    /* Details tells it also when opened again. */
    press(&run, ESC, 0, 0);
    app_show_details(app, 0);
    CHECK(strstr(app->details.failure, "not enough memory") != NULL);
    press(&run, RETURN, 0, 0);
    run_for(&run, 600);
    CHECK(strstr(app->details.failure, "not a release") != NULL);
    /* WHDLoad could not be run: a dialog, and the start is not the record's fault. */
    press(&run, RETURN, 0, 0);
    run_for(&run, 600);
    CHECK(top(&run) == &app->dialog.screen && strstr(app->dialog.text.title, "could not be started") != NULL);
    CHECK(app->dialog.text.details != NULL && strstr(app->dialog.text.details, "205") != NULL);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &app->details.screen);
    /* Börje's Quest: its Kickstart file is not there; nothing starts. */
    press(&run, ESC, 0, 0);
    app_show_details(app, 1);
    press(&run, RETURN, 0, 0);
    CHECK(!app->launcher.due && strstr(app->details.failure, "kick34005.A500") != NULL);
    run_close(&run);
}

void test_details_say_why_whdload_came_back(void)
{
    Run run;
    stick_make(&run, "details-why", true);
    run_open(&run);
    App *app = run.app;
    snprintf(app->launcher.output, sizeof app->launcher.output, "%.100s/whdload.txt", run.stick);
    /* Das Boot on the device: 101, a file that could not be read; the error number when WHDLoad wrote it. */
    run.runs.codes[0] = 101;
    run.runs.said[0] = "DOS-Error #205 (object not found)\n";
    run.runs.took[1] = 700;
    app_show_details(app, 0);
    press(&run, RETURN, 0, 0);
    run_for(&run, 600);
    const char *failure = app->details.failure;
    CHECK(strstr(failure, "could not be read") != NULL && strstr(failure, "205") != NULL);
    /* Directly below Play, the key line under it. */
    CHECK(app->details.below_y > app->details.buttons.bounds[0].y);
    /* From the state when Details opens again. */
    press(&run, ESC, 0, 0);
    app_show_details(app, 0);
    CHECK(strstr(failure, "could not be read") != NULL && strstr(failure, "205") != NULL);
    /* Lodz Demo starts from its archive, which the source line names. */
    press(&run, ESC, 0, 0);
    app_show_details(app, 4);
    CHECK(strstr(app->details.source, "Lodz Demo.lha") != NULL);
    press(&run, ESC, 0, 0);
    app_show_details(app, 0);
    /* Cannon Soccer and Chrome on the device: back with 0 at once. */
    press(&run, RETURN, 0, 0);
    run_for(&run, 600);
    CHECK(strstr(app->details.failure, "at once") != NULL);
    run_close(&run);
}

void test_details_without_whdload(void)
{
    Run run;
    stick_make(&run, "details-no-whdload", false);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 2);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &app->dialog.screen && strstr(app->dialog.text.title, "WHDLoad is not") != NULL);
    CHECK(app->runner.runs == 0);
    run_close(&run);
}

void test_details_of_a_game_that_does_not_return(void)
{
    Run run;
    stick_make(&run, "details-stays", true);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 5);
    /* Its slave's own key is Del; every game ends with the one key. */
    CHECK(app->details.stays && strstr(app->details.keys, LAUNCH_QUIT_NAME) != NULL);
    CHECK(strstr(app->details.keys, "Del") == NULL);
    press(&run, RETURN, 0, 0);
    /* The launch screen says it too, and stands 2 s. */
    CHECK(top(&run) == &app->launch.screen && app->launch.stays);
    CHECK(app->launcher.until - run.script.now >= 1800);
    run_for(&run, 1000);
    CHECK(app->runner.runs == 0);
    run_for(&run, 1100);
    CHECK(app->runner.runs == 1 && top(&run) == &app->details.screen);
    run_close(&run);
}

void test_details_session_is_restored(void)
{
    Run run;
    stick_make(&run, "details-session", true);
    run_open(&run);
    app_show_details(run.app, 2);
    run_close(&run);
    run_open(&run);
    CHECK(top(&run) == &run.app->details.screen && run.app->details.game == 2);
    press(&run, ESC, 0, 0);
    run_close(&run);
    run_open(&run);
    CHECK(top(&run) != &run.app->details.screen);
    run_close(&run);
}

void test_reader_scrolls_and_goes_back(void)
{
    Run run;
    stick_make(&run, "details-reader", true);
    long_description(&run);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 0);
    DetailsScreen *d = &app->details;
    CHECK(text_cut(&d->description) && d->description.count == 6);
    /* Up from Play focuses the cut description; A opens the Reader. */
    press(&run, UP, 0, 0);
    app_step(app, 500);
    CHECK(strcmp(app->hints.items[0].word, "Read") == 0);
    press(&run, RETURN, 0, 0);
    ReaderScreen *r = &app->reader;
    TextBlock *b = &r->block;
    uint32_t rows = text_rows(b);
    CHECK(top(&run) == &r->screen && b->count > rows && !text_cut(b));
    const TextLine *last = &b->lines[b->count - 1];
    CHECK(strncmp(r->text + last->start, "From Wikipedia", 14) == 0);
    press(&run, DOWN, 0, 0);
    CHECK(b->top == 1);
    press(&run, 0x4D, 0, QUALIFIER_SHIFT); /* R: a page on, kept within the text */
    CHECK(b->top == (b->count - rows < 1 + rows ? b->count - rows : 1 + rows));
    press(&run, 0x4C, 0, QUALIFIER_SHIFT);
    press(&run, 0x4C, 0, QUALIFIER_SHIFT);
    CHECK(b->top == 0 && !r->back.focused);
    /* Up at the top reaches the Back button; A on it goes back to Details. */
    press(&run, UP, 0, 0);
    CHECK(r->back.focused);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &d->screen && r->text == NULL);
    /* Quitting with the Reader open frees it too. */
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &r->screen);
    run_close(&run);
}

void test_menu_about_and_quit(void)
{
    Run run;
    stick_make(&run, "details-menu", true);
    run_open(&run);
    App *app = run.app;
    app_show_details(app, 0);
    press(&run, F10, 0, 0);
    MenuScreen *m = &app->menu;
    CHECK(top(&run) == &m->screen && m->panel.count == 3 && m->panel.note == NULL);
    CHECK(strcmp(m->panel.rows[0].label, "Add to favourites") == 0);
    press(&run, RETURN, 0, 0);
    CHECK(library_favourite(&app->library, 0) && strcmp(m->panel.rows[0].label, "Remove from favourites") == 0);
    /* About, and back to the Menu. */
    press(&run, DOWN, 0, 0);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &app->about.screen && strstr(app->about.list, "6 games") != NULL);
    CHECK(strstr(app->about.list, "16 December 2026") != NULL);
    press(&run, ESC, 0, 0);
    CHECK(top(&run) == &m->screen && m->panel.focus == 1);
    /* Quit to Workbench asks; Cancel goes back to the Menu, MENU closes it. */
    press(&run, DOWN, 0, 0);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &app->dialog.screen && app->dialog.buttons.focus == 1);
    press(&run, RETURN, 0, 0);
    CHECK(top(&run) == &m->screen && app->running);
    press(&run, F10, 0, 0);
    CHECK(top(&run) == &app->details.screen);
    /* Without a game: About and Quit only, and the note when the state can't be saved. */
    app->state.unwritable = true;
    app_open_menu(app, NONE32);
    CHECK(m->panel.count == 2 && m->panel.note != NULL);
    press(&run, DOWN, 0, 0);
    press(&run, RETURN, 0, 0);
    press(&run, LEFT, 0, 0);
    press(&run, RETURN, 0, 0);
    CHECK(!app->running && app->code == 0);
    run_close(&run);
}

void test_text_block_wraps_cuts_and_scrolls(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Font font;
    CHECK(font_open(&font, &mem, "tests/fixtures/ui/meta.fnt") == FONT_OK);
    uint16_t pixels[64 * 64];
    Canvas canvas;
    canvas_init(&canvas, pixels, 64, 64);
    Ui ui = {&canvas, NULL, DEVICE_KEYBOARD};
    TextLine lines[16];
    TextBlock block;
    const char *text = "one two three four five six seven eight nine ten eleven twelve";
    text_set(&block, &font, text, rect_make(0, 0, 60, 3 * font.line), lines, 16);
    CHECK(block.count > 3 && !text_cut(&block) && text_rows(&block) == 3 && text_height(&block) == 3 * font.line);
    text_scroll(&block, &ui, 100);
    CHECK(block.top == block.count - 3 && canvas.change_count == 1);
    text_scroll(&block, &ui, -5);
    CHECK(block.top == 0);
    text_set(&block, &font, text, rect_make(0, 0, 60, 2 * font.line), lines, 2);
    CHECK(block.count == 2 && text_cut(&block));
    font_close(&font);
    CHECK(mem.used == 0);
    Date date = date_from_amiga(0);
    CHECK(date.year == 1978 && date.month == 1 && date.day == 1);
}
