#include "ui/screen/message.h"

#include "ui/app.h"

#include <stdio.h>
#include <string.h>

enum { ACTION_QUIT, ACTION_RETRY, ACTION_DETAILS };
enum { COLUMN_W = 800 };

/* Lays the page out: a column in the middle, above the hint bar. */
static void message_layout(MessageScreen *message, Ui *ui)
{
    const Fonts *fonts = ui->fonts;
    message->line_count = (uint8_t)font_wrap(&fonts->body, message->text, COLUMN_W, message->lines, 4);
    message->detail_count = message->details_open
        ? (uint8_t)font_wrap(&fonts->meta, message->details, COLUMN_W, message->detail_lines, 4) : 0;
    int height = fonts->icons24.line + 16 + fonts->title.line + 12 + message->line_count * fonts->body.line
        + (message->detail_count ? 12 + message->detail_count * fonts->meta.line : 0) + 32 + BUTTON_HEIGHT;
    message->screen.bounds = rect_make((1280 - COLUMN_W) / 2, (660 - height) / 2, COLUMN_W, height);
    int width = 0;
    for (uint8_t i = 0; i < message->buttons.count; i++)
        width += message->buttons.bounds[i].w + (i ? 16 : 0);
    buttons_place(&message->buttons, (1280 - width) / 2, message->screen.bounds.y + height - BUTTON_HEIGHT);
}

static void message_input(Screen *screen, App *app, const InputEvent *event)
{
    MessageScreen *message = (MessageScreen *)screen;
    Ui *ui = app_ui(app);
    int chosen = buttons_input(&message->buttons, ui, event);
    if (chosen < 0)
        return;
    switch (message->actions[chosen]) {
    case ACTION_QUIT:
        app_quit(app, 0);
        break;
    case ACTION_RETRY:
        app_retry(app);
        break;
    case ACTION_DETAILS:
        message->details_open = !message->details_open;
        message_layout(message, ui);
        canvas_change(ui->canvas, rect_make(0, 0, 1280, 660));
        break;
    }
}

/* Draws a line centred in the column. */
static void message_line(Ui *ui, const Font *font, int y, const char *text, const TextLine *line, uint16_t colour)
{
    static const char ellipsis[] = {(char)FONT_ELLIPSIS};
    int width = (int)font_width(font, text + line->start, line->length) + (line->cut ? font->glyphs[FONT_ELLIPSIS].advance : 0);
    int end = canvas_text(ui->canvas, font, (1280 - width) / 2, y, text + line->start, line->length, colour);
    if (line->cut)
        canvas_text(ui->canvas, font, end, y, ellipsis, 1, colour);
}

static void message_draw(Screen *screen, Ui *ui)
{
    MessageScreen *message = (MessageScreen *)screen;
    const Fonts *fonts = ui->fonts;
    Canvas *canvas = ui->canvas;
    if (!rect_overlaps(screen->bounds, canvas->clip))
        return;
    int y = screen->bounds.y;
    canvas_mask(canvas, &fonts->icons24, message->icon, (1280 - fonts->icons24.line) / 2, y,
        message->icon == ICON_ERROR ? COLOUR_ERROR : COLOUR_ACCENT, 0);
    y += fonts->icons24.line + 16;
    uint32_t length = (uint32_t)strlen(message->headline);
    TextLine headline = {0, font_fit(&fonts->title, message->headline, length, COLUMN_W), false};
    headline.cut = headline.length < length;
    message_line(ui, &fonts->title, y, message->headline, &headline, COLOUR_TEXT);
    y += fonts->title.line + 12;
    for (uint8_t i = 0; i < message->line_count; i++, y += fonts->body.line)
        message_line(ui, &fonts->body, y, message->text, &message->lines[i], COLOUR_TEXT_DIM);
    if (message->detail_count)
        y += 12;
    for (uint8_t i = 0; i < message->detail_count; i++, y += fonts->meta.line)
        message_line(ui, &fonts->meta, y, message->details, &message->detail_lines[i], COLOUR_TEXT_FAINT);
    buttons_draw(&message->buttons, ui);
}

static uint32_t message_hints(Screen *screen, Hint *hints)
{
    MessageScreen *message = (MessageScreen *)screen;
    hints[0] = (Hint){ROLE_A, 0, message->buttons.items[message->buttons.focus].label};
    return 1;
}

static const ScreenKind message_kind = {message_input, message_draw, message_hints, NULL, NULL, 0};

void message_init(MessageScreen *message, Ui *ui, MessageKind kind, const char *details, uint32_t number)
{
    static const struct {
        uint8_t icon;
        const char *headline, *text;
        uint8_t actions[3], count;
    } kinds[] = {
        [MESSAGE_NO_CATALOG] = {ICON_WARNING, "No game list on this stick",
            "Prepare the stick with ARL on a PC or Raspberry Pi.", {ACTION_QUIT}, 1},
        [MESSAGE_DAMAGED] = {ICON_ERROR, "The game list on this stick is damaged", "Prepare the stick again.",
            {ACTION_QUIT, ACTION_DETAILS}, 2},
        [MESSAGE_UNREADABLE] = {ICON_WARNING, "The stick can't be read",
            "Put the ARL stick back in. If nothing changes, switch the THEA1200 off and on.",
            {ACTION_RETRY, ACTION_QUIT}, 2},
        [MESSAGE_NO_MEMORY] = {ICON_ERROR, "Not enough memory",
            "ARL needs 4 MB of free memory, %lu.%lu MB are free. Choose more memory in the THEA1200's Workbench "
            "settings.", {ACTION_QUIT}, 1},
        [MESSAGE_GAMES] = {ICON_INFO, "Amiga Rocket Launcher", "%lu games on this stick.", {ACTION_QUIT}, 1},
    };
    static const char *const labels[] = {"Quit to Workbench", "Try again", "Details"};
    memset(message, 0, sizeof *message);
    message->screen.kind = &message_kind;
    message->kind = (uint8_t)kind;
    message->icon = kinds[kind].icon;
    message->headline = kinds[kind].headline;
    uint32_t tenths = (uint32_t)((uint64_t)number * 10 / (1024 * 1024));
    if (kind == MESSAGE_NO_MEMORY)
        snprintf(message->text, sizeof message->text, kinds[kind].text, (unsigned long)(tenths / 10),
            (unsigned long)(tenths % 10));
    else
        snprintf(message->text, sizeof message->text, kinds[kind].text, (unsigned long)number);
    snprintf(message->details, sizeof message->details, "%s", details ? details : "");
    Button items[3] = {{NULL, 0, false}};
    for (uint8_t i = 0; i < kinds[kind].count; i++) {
        message->actions[i] = kinds[kind].actions[i];
        items[i] = (Button){labels[kinds[kind].actions[i]], 0, false};
    }
    buttons_set(&message->buttons, ui, items, kinds[kind].count);
    message->buttons.active = true;
    message_layout(message, ui);
}
