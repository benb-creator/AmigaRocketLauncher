#include "ui/screen/launch.h"

#include "ui/app.h"

#include <stdio.h>
#include <string.h>

/* The cover in the centre, over title and keys (ux.md 2.7 at 2/3). */
enum { COVER_Y = 110, TITLE_W = 1000 };

void launch_keys(char *keys, uint32_t size, const Launch *launch)
{
    snprintf(keys, size, "Back to ARL: %s%s%s", launch->quit_key[0] ? launch->quit_key : "F10",
        launch->disk_key[0] ? " \xB7 Next disk: " : "", launch->disk_key);
}

static void launch_input(Screen *screen, App *app, const InputEvent *event)
{
    (void)screen, (void)app, (void)event;
}

/* A line centred on the screen. */
static void launch_line(Ui *ui, const Font *font, int y, const char *text, uint16_t colour)
{
    uint32_t length = (uint32_t)strlen(text), fit = font_fit(font, text, length, TITLE_W);
    int width = (int)font_width(font, text, fit) + (fit < length ? font->glyphs[FONT_ELLIPSIS].advance : 0);
    canvas_text_fit(ui->canvas, font, (1280 - width) / 2, y, text, TITLE_W, colour);
}

static void launch_draw(Screen *screen, Ui *ui)
{
    LaunchScreen *launch = (LaunchScreen *)screen;
    const Fonts *fonts = ui->fonts;
    cover_draw(ui, launch->cover, launch->title, (1280 - COVER_W) / 2, COVER_Y);
    int y = COVER_Y + COVER_H + 24;
    launch_line(ui, &fonts->title, y, launch->title, COLOUR_TEXT);
    y += fonts->title.line + 12;
    if (launch->stays) {
        uint32_t length = (uint32_t)strlen(LAUNCH_NOTE);
        int icon = fonts->icons19.glyphs[ICON_WARNING].advance + 8;
        int x = (1280 - icon - (int)font_width(&fonts->label, LAUNCH_NOTE, length)) / 2;
        canvas_mask(ui->canvas, &fonts->icons19, ICON_WARNING, x, y + (fonts->label.line - fonts->icons19.line) / 2,
            COLOUR_ACCENT, 0);
        canvas_text(ui->canvas, &fonts->label, x + icon, y, LAUNCH_NOTE, length, COLOUR_TEXT);
    } else
        launch_line(ui, &fonts->label, y, launch->keys, COLOUR_TEXT_DIM);
}

static uint32_t launch_hints(Screen *screen, Hint *hints)
{
    (void)screen, (void)hints;
    return 0;
}

static const ScreenKind launch_kind = {launch_input, launch_draw, launch_hints, NULL, NULL, 0};

void launch_init(LaunchScreen *launch, App *app, const uint16_t *cover)
{
    const Launch *record = launcher_launch(&app->launcher);
    memset(launch, 0, sizeof *launch);
    launch->screen.kind = &launch_kind;
    launch->screen.bounds = rect_make(0, 0, 1280, 720);
    launch->cover = cover;
    launch->title = app->catalog.games[app->launcher.game].title;
    launch->stays = record->returns == DOES_NOT_RETURN;
    launch_keys(launch->keys, sizeof launch->keys, record);
}
