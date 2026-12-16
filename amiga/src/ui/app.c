#include "ui/app.h"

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

/* Opens catalog, state and library and shows the first page, or the message that says why not. */
static void app_open_catalog(App *app)
{
    char path[256];
    CatalogFault fault = {"", ""};
    CatalogError error = file_join(path, sizeof path, app->setup.folder, "catalog")
        ? catalog_open(&app->catalog, app->mem, path, &fault) : CATALOG_MISSING;
    static const char *const errors[] = {"open", "missing", "of another version", "damaged", "not enough memory"};
    log_add(&app->log, "catalog: %s %s %s", errors[error], fault.file, fault.fault);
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
    /* The Library page takes this place (B08). */
    app_show_message(app, MESSAGE_GAMES, NULL, app->catalog.game_count);
}

/* Saves the session and closes what app_open_catalog opened. */
static void app_close_catalog(App *app)
{
    if (app->library_open) {
        Session session = library_session(&app->library);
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
    char path[256];
    if (!file_join(app->state_folder, sizeof app->state_folder, setup->folder, "state")
        || !file_join(path, sizeof path, setup->folder, "ui"))
        return false;
    FontError fonts = fonts_open(&app->fonts, mem, path);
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
    DisplayError display = display_open(&app->display, mem, setup->displays, &app->log);
    if (display != DISPLAY_OK) {
        fonts_close(&app->fonts);
        log_save(&app->log, app->state_folder);
        if (display == DISPLAY_NO_MEMORY)
            setup->alert("Not enough memory", "ARL needs 4 MB of free memory.", "Quit to Workbench");
        else
            fprintf(setup->console, "Amiga Rocket Launcher: no screen mode of 1280x720; the Workbench starts.\n");
        app->code = display == DISPLAY_NO_MEMORY ? 20 : 10;
        return false;
    }
    canvas_init(&app->canvas, app->display.pixels, app->display.width, app->display.height);
    app->ui = (Ui){&app->canvas, &app->fonts, DEVICE_KEYBOARD};
    app->hints.pointed = -1;
    setup->input->kind->attach(setup->input, app->display.window);
    input_init(&app->input, setup->input);
    /* lowlevel.library's types: 0 none, 1 game controller, 2 mouse, 3 joystick, 4 unknown. */
    log_add(&app->log, "pad: port 1 type %lu, port 0 type %lu",
        (unsigned long)(setup->input->kind->pad(setup->input, 1) >> 28), (unsigned long)(app->input.pad[0] >> 28));
    if (setup->free_memory < 4u * 1024 * 1024)
        app_show_message(app, MESSAGE_NO_MEMORY, NULL, setup->free_memory);
    else
        app_open_catalog(app);
    log_save(&app->log, app->state_folder);
    app->running = true;
    app->code = 0;
    app->started = app->input.now;
    return true;
}

/* Hands an event to the top screen; Ctrl-C and Ctrl+Q are the App's. */
static void app_input(App *app, const InputEvent *event)
{
    Screen *top = app_top(app);
    if (event->role == ROLE_BREAK)
        app_quit(app, 0);
    else if (event->role == ROLE_QUIT && top != &app->dialog.screen)
        app_ask_quit(app);
    else
        top->kind->input(top, app, event);
}

void app_step(App *app, uint32_t ms)
{
    input_wait(&app->input, ms);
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
    if (top->kind->tick)
        top->kind->tick(top, app, app->input.now);
    Hint hints[HINTS];
    hints_set(&app->hints, &app->ui, hints, top->kind->hints(top, hints));
    if (quiet && app->canvas.change_count == 0)
        app->idle++;
    app_redraw(app);
}

bool app_busy(const App *app)
{
    return input_busy(&app->input);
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
    app_close_catalog(app);
    app->setup.input->kind->attach(app->setup.input, NULL);
    display_close(&app->display);
    fonts_close(&app->fonts);
    log_save(&app->log, app->state_folder);
}

int app_run(App *app, Mem *mem, const AppSetup *setup)
{
    if (!app_open(app, mem, setup))
        return app->code;
    while (app->running)
        app_step(app, app_busy(app) ? 20 : 500);
    app_close(app);
    return app->code;
}
