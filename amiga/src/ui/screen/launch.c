#include "ui/screen/launch.h"

#include "ui/app.h"

#include <stdio.h>
#include <string.h>

/* The cover in the centre, over title and keys (ux.md 2.7 at 2/3); the bar of an archive under them. */
enum { COVER_Y = 110, TITLE_W = 1000, BAR_W = 400, BAR_H = 6 };

void launch_keys(char *keys, uint32_t size, const Launch *launch)
{
    snprintf(keys, size, "Back to ARL: " LAUNCH_QUIT_NAME "%s%s", launch->disk_key[0] ? " \xB7 Next disk: " : "",
        launch->disk_key);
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
    if (launch->archive)
        launch_line(ui, &fonts->meta, launch->progress_y, launch->progress, COLOUR_TEXT_DIM);
    if (launch->size) {
        y = launch->progress_y + fonts->meta.line + 8;
        uint32_t done = launch->launcher->progress < launch->size ? launch->launcher->progress : launch->size;
        int width = (int)((uint64_t)BAR_W * done / launch->size);
        canvas_fill(ui->canvas, rect_make((1280 - BAR_W) / 2, y, BAR_W, BAR_H), COLOUR_SURFACE_HI);
        canvas_fill(ui->canvas, rect_make((1280 - BAR_W) / 2, y, width, BAR_H), COLOUR_ACCENT);
    }
}

void launch_set_progress(LaunchScreen *launch, Ui *ui)
{
    if (!launch->archive)
        return;
    /* Tenths of a MB, or KB for an archive under 1 MB. */
    uint32_t done = launch->launcher->progress, size = launch->size;
    if (!size)
        snprintf(launch->progress, sizeof launch->progress, "Unpacking");
    else if (size >= 1024 * 1024) {
        uint32_t a = (uint32_t)((uint64_t)done * 10 / (1024 * 1024)), b = (uint32_t)((uint64_t)size * 10 / (1024 * 1024));
        snprintf(launch->progress, sizeof launch->progress, "Unpacking %lu.%lu of %lu.%lu MB", (unsigned long)(a / 10),
            (unsigned long)(a % 10), (unsigned long)(b / 10), (unsigned long)(b % 10));
    } else
        snprintf(launch->progress, sizeof launch->progress, "Unpacking %lu of %lu KB", (unsigned long)(done / 1024),
            (unsigned long)((size + 1023) / 1024));
    canvas_change(ui->canvas, rect_make(0, launch->progress_y, 1280, ui->fonts->meta.line + 8 + BAR_H));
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
    launch->launcher = &app->launcher;
    launch->archive = record->method == METHOD_ARCHIVE;
    launch->size = launch->archive ? record->unpacked : 0;
    const Fonts *fonts = app_ui(app)->fonts;
    launch->progress_y = (int16_t)(COVER_Y + COVER_H + 24 + fonts->title.line + 12 + fonts->label.line + 24);
    launch_set_progress(launch, app_ui(app));
}
