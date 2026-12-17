#include "ui/app.h"

#include "base/clock.h"
#include "base/file.h"

#include <string.h>

enum { QUESTION_QUIT = 1 };

Ui *app_ui(App *app)
{
    return &app->ui;
}

Screen *app_top(const App *app)
{
    return app->stack[app->depth - 1];
}

void app_set_page(App *app, Screen *page)
{
    app->stack[0] = page;
    app->depth = 1;
    canvas_change_all(&app->canvas);
}

void app_push(App *app, Screen *overlay)
{
    if (app->depth < APP_STACK)
        app->stack[app->depth++] = overlay;
    canvas_change_all(&app->canvas);
}

void app_pop(App *app)
{
    if (app->depth > 1)
        app->depth--;
    canvas_change_all(&app->canvas);
}

void app_ask(App *app, Screen *asker, uint8_t question, const DialogText *text)
{
    /* One dialog at a time: a new question takes the place of an open one. */
    if (app_top(app) == &app->dialog.screen)
        app->depth--;
    dialog_init(&app->dialog, &app->ui, text, asker, question);
    app_push(app, &app->dialog.screen);
}

void app_answer(App *app, Screen *asker, uint8_t question, int button)
{
    if (asker) {
        if (asker->kind->answer)
            asker->kind->answer(asker, app, question, button);
    } else if (question == QUESTION_QUIT && button == 0)
        app_quit(app, 0);
}

void app_ask_quit(App *app)
{
    static const DialogText text = {"Quit to Workbench?",
        "The Workbench starts. ARL is back the next time the THEA1200 starts with this stick.", NULL,
        {"Quit to Workbench", "Cancel"}, 2, 1, 1};
    app_ask(app, NULL, QUESTION_QUIT, &text);
}

void app_quit(App *app, int code)
{
    app->running = false;
    app->code = code;
}

void app_show_message(App *app, MessageKind kind, const char *details, uint32_t number)
{
    message_init(&app->message, &app->ui, kind, details, number);
    app_set_page(app, &app->message.screen);
}

void app_show_details(App *app, uint32_t game)
{
    details_show(&app->details, app, game);
    app_push(app, &app->details.screen);
}

void app_open_menu(App *app, uint32_t game)
{
    menu_open(&app->menu, app, game);
}

void app_toggle_favourite(App *app, uint32_t game)
{
    /* Saved at once: the THEA1200 is switched off, not quit. */
    library_set_favourite(&app->library, game, !library_favourite(&app->library, game));
    state_save(&app->state);
}

void app_time(App *app, uint8_t what)
{
    app->timing = what;
}

void app_add_time(App *app, uint8_t what, uint32_t ms)
{
    Timing *timing = &app->times[what];
    timing->count++;
    timing->total += ms;
    timing->most = ms > timing->most ? ms : timing->most;
}

/* Memory for the tiles: what is free after everything else, less 1 MB (1.5). */
static CacheError app_take_tiles(App *app)
{
    uint32_t used = app->mem->used + 1024 * 1024, before = app->mem->used;
    CacheError error = cache_take_back(&app->cache, app->setup.free_memory > used ? app->setup.free_memory - used : 0);
    app->held += app->mem->used - before;
    app->launcher.spare = app->held;
    log_add(&app->log, "tiles: room for %lu; memory in use %lu", (unsigned long)app->cache.count,
        (unsigned long)app->mem->used);
    return error;
}

/* Opens the screen and takes the tiles, at start and after a game (3.3 step 7, 5.5); false when it
   can't, with the user told and app->code set. The fonts stay open across games. */
static bool app_take_back(App *app)
{
    uint32_t before = app->mem->used;
    /* After a game the screen comes back as before, without measuring the ways of copying again. */
    DisplayError display = app->display.kind ? display_reopen(&app->display, app->mem, app->setup.displays, &app->log)
                                             : display_open(&app->display, app->mem, app->setup.displays, &app->log);
    if (display != DISPLAY_OK) {
        log_save(&app->log, app->state_folder);
        if (display == DISPLAY_NO_MEMORY)
            app->setup.alert("Not enough memory", "ARL needs 4 MB of free memory.", "Quit to Workbench");
        else
            fprintf(app->setup.console, "Amiga Rocket Launcher: no screen mode of 1280x720; the Workbench starts.\n");
        app->code = display == DISPLAY_NO_MEMORY ? 20 : 10;
        return false;
    }
    canvas_init(&app->canvas, app->display.pixels, app->display.width, app->display.height);
    app->setup.input->kind->attach(app->setup.input, app->display.window);
    app->held = app->mem->used - before;
    app->launcher.spare = app->held;
    /* Short of memory after a game the grid shows plates; at start that is a message (3.6). */
    if (app->cache_open)
        app_take_tiles(app);
    return true;
}

/* Gives back what app_take_back took: before a game (3.3 step 5) and at the end. Fonts and Details'
   cover stay: reading them from the stick again made the way back slow (thea1200-frontend.md A). */
static void app_give_back(App *app)
{
    if (app->cache_open)
        cache_give_back(&app->cache);
    app->setup.input->kind->attach(app->setup.input, NULL);
    display_close(&app->display);
}

/* What the launcher says (thea1200-frontend.md A, B06): the launch screen, then everything given
   back while WHDLoad runs and taken back after it, with Details of the game complete. */
static void app_heard(void *observer, int what, uint32_t game)
{
    App *app = observer;
    (void)game;
    if (what == LAUNCH_SHOW) {
        /* The tiles are under Details; their memory goes to RAM: while an archive is unpacked. */
        if (app->cache_open)
            cache_give_back(&app->cache);
        launch_init(&app->launch, app, app->details.cover);
        app_push(app, &app->launch.screen);
        return;
    }
    if (what == LAUNCH_PROGRESS) {
        launch_set_progress(&app->launch, &app->ui);
        return;
    }
    if (what == LAUNCH_GIVE_BACK) {
        log_save(&app->log, app->state_folder);
        app_give_back(app);
        return;
    }
    uint32_t start = clock_ms();
    if (!app_take_back(app)) {
        app_quit(app, app->code);
        return;
    }
    uint32_t screen = clock_ms() - start;
    app_pop(app);
    input_reset(&app->input);
    details_take_back(&app->details, app);
    Screen *top = app_top(app);
    Hint hints[HINTS];
    hints_set(&app->hints, &app->ui, hints, top->kind->hints(top, hints));
    app_redraw(app);
    log_add(&app->log, "Details complete %lu ms after WHDLoad returned: screen and tiles' memory %lu ms, page %lu ms",
        (unsigned long)(clock_ms() - app->launcher.returned), (unsigned long)screen,
        (unsigned long)(clock_ms() - start - screen));
    log_save(&app->log, app->state_folder);
}

/* Sets the top screen's hints and draws what changed. */
static void app_draw(App *app)
{
    Screen *top = app_top(app);
    Hint hints[HINTS];
    hints_set(&app->hints, &app->ui, hints, top->kind->hints(top, hints));
    app_redraw(app);
}

/* Opens catalog, state and library and shows the first page, or the message that says why not. */
static void app_open_catalog(App *app)
{
    char path[256];
    CatalogFault fault = {"", ""};
    CatalogError error = file_join(path, sizeof path, app->setup.folder, "catalog")
        ? catalog_open(&app->catalog, app->mem, path, &fault) : CATALOG_MISSING;
    static const char *const errors[] = {[CATALOG_MISSING] = "missing", [CATALOG_OTHER_VERSION] = "of another version",
        [CATALOG_DAMAGED] = "damaged", [CATALOG_NO_MEMORY] = "not enough memory"};
    if (error == CATALOG_OK)
        log_add(&app->log, "catalog: version %u.%u", app->catalog.major, app->catalog.minor);
    else
        log_add(&app->log, "catalog: %s%s%s%s%s", errors[error], fault.file[0] ? " " : "", fault.file,
            fault.fault[0] ? " " : "", fault.fault);
    switch (error) {
    case CATALOG_OK:
        break;
    case CATALOG_MISSING:
    case CATALOG_OTHER_VERSION:
        app_show_message(app, MESSAGE_NO_CATALOG, NULL, 0);
        return;
    case CATALOG_DAMAGED:
        snprintf(path, sizeof path, "%s: %s", fault.file, fault.fault);
        app_show_message(app, MESSAGE_DAMAGED, path, 0);
        return;
    case CATALOG_NO_MEMORY:
        app_show_message(app, MESSAGE_NO_MEMORY, NULL, app->setup.free_memory);
        return;
    }
    app->catalog_open = true;
    state_open(&app->state, app->mem, app->state_folder, app->catalog.created);
    app->library_open = library_open(&app->library, &app->catalog, &app->state, app->mem);
    if (!app->library_open) {
        app_show_message(app, MESSAGE_NO_MEMORY, NULL, app->setup.free_memory);
        return;
    }
    library_restore(&app->library);
    log_add(&app->log, "catalog: %lu games, %lu references left out; state %s", (unsigned long)app->catalog.game_count,
        (unsigned long)app->catalog.bad_references, app->state.fits ? "fits" : "of another catalog or none");
    /* The stick is the parent of the ARL folder: "PROGDIR:" is "PROGDIR:/", "DH2:ARL" is "DH2:". */
    const char *folder = app->setup.folder;
    size_t length = strlen(folder), cut = length;
    while (cut > 0 && folder[cut - 1] != '/' && folder[cut - 1] != ':')
        cut--;
    char stick[256];
    snprintf(stick, sizeof stick, "%.*s%s", (int)cut, folder, cut == length ? "/" : "");
    launcher_open(&app->launcher, &app->catalog, &app->library, &app->state, &app->runner, &app->log, stick,
        "DEVS:Kickstarts");
    listeners_add(&app->launcher.listeners, (Listener){app_heard, app});
    if (!file_join(path, sizeof path, app->setup.folder, "catalog"))
        return;
    cache_open(&app->cache, app->mem, &app->catalog, path);
    app->cache_open = true;
    if (app_take_tiles(app) != CACHE_OK) {
        cache_close(&app->cache);
        app->cache_open = false;
        app_show_message(app, MESSAGE_NO_MEMORY, NULL, app->setup.free_memory);
        return;
    }
    library_screen_open(&app->library_screen, app);
    app_set_page(app, &app->library_screen.screen);
    /* Where the user was: Details of a game, also after one that crashed the Amiga (3.3 step 3). */
    Entry focus = app->library.count ? library_entry(&app->library, app->library.focus) : (Entry){0, ENTRY_ALL};
    if (app->state.fits && app->state.session.screen == SCREEN_DETAILS && focus.kind == ENTRY_GAME)
        app_show_details(app, focus.index);
}

/* Saves the session and closes what app_open_catalog opened. */
static void app_close_catalog(App *app)
{
    if (app->cache_open) {
        library_screen_close(&app->library_screen);
        cache_close(&app->cache);
        app->cache_open = false;
    }
    if (app->library_open) {
        Session session = library_session(&app->library);
        for (uint8_t i = 0; i < app->depth; i++) {
            if (app->stack[i] == &app->details.screen) {
                session.screen = SCREEN_DETAILS;
                session.focused_category = NONE16;
                session.focused_game = app->catalog.games[app->details.game].id;
            }
        }
        details_close(&app->details, app->mem);
        reader_close(&app->reader);
        state_set_session(&app->state, &session);
        state_save(&app->state);
        library_close(&app->library);
        app->library_open = false;
    }
    if (app->catalog_open) {
        state_close(&app->state);
        catalog_close(&app->catalog);
        app->catalog_open = false;
    }
}

void app_retry(App *app)
{
    app_close_catalog(app);
    app_open_catalog(app);
}

bool app_open(App *app, Mem *mem, const AppSetup *setup)
{
    memset(app, 0, sizeof *app);
    app->setup = *setup;
    app->mem = mem;
    app->code = 20;
    log_init(&app->log);
    log_add(&app->log, "Amiga Rocket Launcher %s (%s)", ARL_VERSION, ARL_DATE);
    log_add(&app->log, "%s", setup->system);
    if (!file_join(app->state_folder, sizeof app->state_folder, setup->folder, "state"))
        return false;
    log_keep_previous(app->state_folder);
    char path[256];
    FontError fonts = file_join(path, sizeof path, setup->folder, "ui") ? fonts_open(&app->fonts, mem, path)
                                                                        : FONT_MISSING;
    if (fonts != FONT_OK) {
        log_add(&app->log, "fonts: %s", fonts == FONT_NO_MEMORY ? "not enough memory" : "missing or damaged in ui/");
        log_save(&app->log, app->state_folder);
        if (fonts == FONT_NO_MEMORY)
            setup->alert("Not enough memory", "ARL needs 4 MB of free memory.", "Quit to Workbench");
        else
            setup->alert("No game list on this stick", "Prepare the stick with ARL on a PC or Raspberry Pi.",
                "Quit to Workbench");
        return false;
    }
    if (!app_take_back(app)) {
        fonts_close(&app->fonts);
        return false;
    }
    app->ui = (Ui){&app->canvas, &app->fonts, DEVICE_KEYBOARD};
    app->hints.pointed = -1;
    input_init(&app->input, setup->input);
    /* lowlevel.library's types: 0 none, 1 game controller, 2 mouse, 3 joystick, 4 unknown. */
    log_add(&app->log, "pad: port 1 type %lu, port 0 type %lu",
        (unsigned long)(setup->input->kind->pad(setup->input, 1) >> 28), (unsigned long)(app->input.pad[0] >> 28));
    if (setup->free_memory < 4u * 1024 * 1024)
        app_show_message(app, MESSAGE_NO_MEMORY, NULL, setup->free_memory);
    else
        app_open_catalog(app);
    app->running = true;
    app->code = 0;
    app->started = app->input.now;
    /* The first page at once, not after the loop's first wait: the Library with plates (1.5). */
    app_draw(app);
    log_add(&app->log, "first page shown");
    log_save(&app->log, app->state_folder);
    return true;
}

/* Hands an event to the top screen; Ctrl-C and Ctrl+Q are the App's. */
static void app_input(App *app, const InputEvent *event)
{
    Screen *top = app_top(app);
    if (event->role == ROLE_BREAK)
        app_quit(app, 0);
    else if (event->role == ROLE_QUIT && top != &app->dialog.screen && !app->launcher.due)
        app_ask_quit(app);
    else
        top->kind->input(top, app, event);
}

void app_step(App *app, uint32_t ms)
{
    input_wait(&app->input, ms);
    app->pass = clock_ms();
    app->timing = TIMES;
    app->passes++;
    InputEvent event;
    bool quiet = true;
    while (app->running && input_next(&app->input, &event)) {
        quiet = false;
        app->ui.device = app->input.device;
        /* Hints are buttons for the mouse: a click does what the hint says. */
        bool taken;
        uint8_t role = hints_input(&app->hints, &app->ui, &event, &taken);
        if (role != ROLE_NONE) {
            InputEvent hint = {role, DEVICE_KEYBOARD, false, 0, 0, 0};
            app_input(app, &hint);
        } else if (!taken)
            app_input(app, &event);
    }
    app->ui.device = app->input.device;
    Screen *top = app_top(app);
    app->animating = false;
    if (top->kind->tick)
        top->kind->tick(top, app, app->input.now);
    /* A few tiles per pass, so that reading never holds up the input (5.3); none while a slide
       runs, whose frames must not come late (1.3). */
    if (app->cache_open && !app->animating)
        cache_step(&app->cache, 3);
    if (quiet && app->canvas.change_count == 0)
        app->idle++;
    app_draw(app);
    if (app->timing < TIMES)
        app_add_time(app, app->timing, clock_ms() - app->pass);
    /* After the launch screen has been drawn: the game runs within this call. */
    launcher_tick(&app->launcher, app->input.now);
}

bool app_busy(const App *app)
{
    return input_busy(&app->input) || app->launcher.due || app->animating
        || (app->cache_open && cache_busy(&app->cache));
}

void app_redraw(App *app)
{
    Canvas *canvas = &app->canvas;
    for (uint32_t i = 0; i < canvas->change_count; i++) {
        Rect r = canvas->changes[i];
        canvas_set_clip(canvas, r);
        canvas_fill(canvas, r, COLOUR_BG);
        /* From the highest screen that covers r alone: overlays draw over the page darkened once. */
        int first = app->depth - 1;
        for (; first > 0; first--) {
            Rect inside = rect_cut(r, app->stack[first]->bounds);
            if (inside.w == r.w && inside.h == r.h)
                break;
        }
        for (int s = first; s < app->depth; s++) {
            if (s > first)
                canvas_darken(canvas, r, app->stack[s]->kind->darken);
            app->stack[s]->kind->draw(app->stack[s], &app->ui);
        }
        hints_draw(&app->hints, &app->ui);
    }
    canvas_set_clip(canvas, rect_make(0, 0, canvas->width, canvas->height));
    display_flush(&app->display, canvas->changes, canvas->change_count);
    canvas->change_count = 0;
}

void app_close(App *app)
{
    log_add(&app->log, "loop: %lu passes in %lu ms, %lu with nothing to do", (unsigned long)app->passes,
        (unsigned long)(app->input.now - app->started), (unsigned long)app->idle);
    static const char *const names[] = {"focus moves", "row scrolls as a cut", "slide frames", "pages opened",
        "tiles after opening"};
    for (int i = 0; i < TIMES; i++) {
        const Timing *timing = &app->times[i];
        uint32_t tenths = timing->count ? timing->total * 10 / timing->count : 0;
        if (timing->count)
            log_add(&app->log, "time: %s: %lu, %lu.%lu ms on average, %lu ms at most", names[i],
                (unsigned long)timing->count, (unsigned long)(tenths / 10), (unsigned long)(tenths % 10),
                (unsigned long)timing->most);
    }
    const PictureCache *cache = &app->cache;
    const Grid *grid = &app->library_screen.grid;
    uint32_t tenths = cache->requests ? cache->read_ms * 10 / cache->requests : 0;
    log_add(&app->log,
        "tiles: %lu read in %lu reads, %lu.%lu ms a read on average, %lu ms at most; slides: %lu, %lu frames, %lu cut",
        (unsigned long)cache->reads, (unsigned long)cache->requests, (unsigned long)(tenths / 10),
        (unsigned long)(tenths % 10), (unsigned long)cache->read_most, (unsigned long)grid->slides,
        (unsigned long)grid->frames, (unsigned long)grid->cuts);
    app_close_catalog(app);
    app_give_back(app);
    fonts_close(&app->fonts);
    log_save(&app->log, app->state_folder);
}

int app_run(App *app, Mem *mem, const AppSetup *setup)
{
    if (!app_open(app, mem, setup))
        return app->code;
    while (app->running) {
        /* A slide's frames are 20 ms apart, the pass's own work included. */
        uint32_t spent = clock_ms() - app->pass;
        app_step(app, !app_busy(app) ? 500 : !app->animating ? 20 : spent < 20 ? 20 - spent : 0);
    }
    app_close(app);
    return app->code;
}
