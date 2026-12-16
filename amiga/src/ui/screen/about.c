#include "ui/screen/about.h"

#include "base/date.h"
#include "ui/app.h"

#include <stdio.h>
#include <string.h>

enum { TOP_H = 44, TEXT_X = MARGIN_X + 45, TEXT_W = 900 };

static void about_input(Screen *screen, App *app, const InputEvent *event)
{
    AboutScreen *about = (AboutScreen *)screen;
    if (back_input(&about->back, app_ui(app), event) == 0 || event->role == ROLE_B)
        app_pop(app);
}

static void about_draw(Screen *screen, Ui *ui)
{
    AboutScreen *about = (AboutScreen *)screen;
    const Fonts *fonts = ui->fonts;
    Canvas *canvas = ui->canvas;
    back_draw(&about->back, ui);
    canvas_text_fit(canvas, &fonts->label, TEXT_X, MARGIN_Y + (TOP_H - fonts->label.line) / 2, "About", TEXT_W,
        COLOUR_TEXT_DIM);
    int y = 100;
    canvas_text_fit(canvas, &fonts->title, TEXT_X, y, "Amiga Rocket Launcher", TEXT_W, COLOUR_TEXT);
    y += fonts->title.line + 4;
    canvas_text_fit(canvas, &fonts->label, TEXT_X, y, about->version, TEXT_W, COLOUR_TEXT_DIM);
    y += fonts->label.line + 2;
    canvas_text_fit(canvas, &fonts->label, TEXT_X, y, about->list, TEXT_W, COLOUR_TEXT_DIM);
    canvas_text_fit(canvas, &fonts->label, TEXT_X, about->notes[0].bounds.y - fonts->label.line - 8, "Licences",
        TEXT_W, COLOUR_TEXT);
    for (int i = 0; i < ABOUT_NOTES; i++)
        text_draw(&about->notes[i], ui, COLOUR_TEXT_DIM);
}

static uint32_t about_hints(Screen *screen, Hint *hints)
{
    (void)screen;
    hints[0] = (Hint){ROLE_A, 0, "Back"};
    return 1;
}

static const ScreenKind about_kind = {about_input, about_draw, about_hints, NULL, NULL, 0};

void about_open(AboutScreen *about, App *app)
{
    /* The notes the licences ask for (thea1200-frontend.md 1.1, stick-catalog.md 7). */
    static const char *const notes[ABOUT_NOTES] = {
        "Amiga Rocket Launcher is free software under the European Union Public Licence (EUPL) 1.2.",
        "WHDLoad, which starts the games, is by Bert Jahn (whdload.de); it is not part of ARL.",
        "The fonts Inter (\xA9 2016 The Inter Project Authors) and Barlow Condensed (\xA9 2017 The Barlow Project "
        "Authors) are under the SIL Open Font License 1.1. Its text is in ARL/ui on this stick.",
        "The descriptions of games are from Wikipedia, under the Creative Commons Attribution-ShareAlike 4.0 "
        "licence (CC BY-SA 4.0, creativecommons.org/licenses/by-sa/4.0). Each one names its source under it.",
    };
    static const char *const months[] = {"January", "February", "March", "April", "May", "June", "July", "August",
        "September", "October", "November", "December"};
    Ui *ui = app_ui(app);
    const Fonts *fonts = ui->fonts;
    memset(about, 0, sizeof *about);
    about->screen.kind = &about_kind;
    about->screen.bounds = rect_make(0, 0, 1280, 720);
    back_place(&about->back, MARGIN_X, MARGIN_Y + (TOP_H - BACK_SIZE) / 2);
    about->back.focused = true;
    snprintf(about->version, sizeof about->version, "Version %s of %s, for the THEA1200", ARL_VERSION, ARL_DATE);
    Date created = date_from_amiga(app->catalog.created);
    snprintf(about->list, sizeof about->list, "Game list of %u %s %u: %lu games", created.day,
        months[(created.month + 11) % 12], created.year, (unsigned long)app->catalog.game_count);
    int y = 100 + fonts->title.line + 4 + 2 * fonts->label.line + 2 + 32 + fonts->label.line + 8;
    for (int i = 0; i < ABOUT_NOTES; i++) {
        text_set(&about->notes[i], &fonts->body, notes[i], rect_make(TEXT_X, y, TEXT_W, 4 * fonts->body.line),
            about->lines[i], 4);
        y += text_height(&about->notes[i]) + 12;
    }
    app_push(app, &about->screen);
}
