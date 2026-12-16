#include "ui/widget/dialog.h"

#include "ui/app.h"

#include <string.h>

/* 1200 units wide at 2/3, padding 32, corners of radius 16 (ux.md 1.3, 2.11). */
enum { DIALOG_W = 800, PAD = 32, TEXT_W = DIALOG_W - 2 * PAD };

/* Lays the dialog out for its text and details, centred on the screen. */
static void dialog_layout(Dialog *dialog, Ui *ui)
{
    const Fonts *fonts = ui->fonts;
    dialog->line_count = (uint8_t)font_wrap(&fonts->body, dialog->text.text, TEXT_W, dialog->lines, 4);
    dialog->detail_count = dialog->details_open
        ? (uint8_t)font_wrap(&fonts->meta, dialog->text.details, TEXT_W, dialog->detail_lines, 6) : 0;
    int height = PAD + fonts->title.line + 8 + dialog->line_count * fonts->body.line
        + (dialog->detail_count ? 12 + dialog->detail_count * fonts->meta.line : 0) + 24 + BUTTON_HEIGHT + PAD;
    dialog->screen.bounds = rect_make((1280 - DIALOG_W) / 2, (720 - height) / 2, DIALOG_W, height);
    buttons_place(&dialog->buttons, dialog->screen.bounds.x + PAD, dialog->screen.bounds.y + height - PAD - BUTTON_HEIGHT);
}

static void dialog_answer(Dialog *dialog, App *app, int button)
{
    Screen *asker = dialog->asker;
    uint8_t question = dialog->question;
    app_pop(app);
    app_answer(app, asker, question, button);
}

static void dialog_input(Screen *screen, App *app, const InputEvent *event)
{
    Dialog *dialog = (Dialog *)screen;
    Ui *ui = app_ui(app);
    int chosen = buttons_input(&dialog->buttons, ui, event);
    if (chosen == dialog->text.count) {
        /* "Details" opens and closes the technical text; the box changes its size. */
        dialog->details_open = !dialog->details_open;
        dialog_layout(dialog, ui);
        canvas_change_all(ui->canvas);
    } else if (chosen >= 0)
        dialog_answer(dialog, app, chosen);
    else if (chosen == BUTTONS_IGNORED && dialog->text.cancel >= 0
        && (event->role == ROLE_B || (event->device == DEVICE_MOUSE && event->role == ROLE_A
            && !rect_contains(screen->bounds, event->x, event->y))))
        dialog_answer(dialog, app, dialog->text.cancel);
}

static void dialog_draw(Screen *screen, Ui *ui)
{
    Dialog *dialog = (Dialog *)screen;
    const Fonts *fonts = ui->fonts;
    Canvas *canvas = ui->canvas;
    Rect r = screen->bounds;
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_16, r, COLOUR_SURFACE);
    int x = r.x + PAD, y = r.y + PAD;
    canvas_text_fit(canvas, &fonts->title, x, y, dialog->text.title, TEXT_W, COLOUR_TEXT);
    y += fonts->title.line + 8;
    for (uint8_t i = 0; i < dialog->line_count; i++, y += fonts->body.line) {
        const TextLine *line = &dialog->lines[i];
        int end = canvas_text(canvas, &fonts->body, x, y, dialog->text.text + line->start, line->length, COLOUR_TEXT);
        if (line->cut)
            canvas_text(canvas, &fonts->body, end, y, (const char[]){(char)FONT_ELLIPSIS}, 1, COLOUR_TEXT);
    }
    if (dialog->detail_count)
        y += 12;
    for (uint8_t i = 0; i < dialog->detail_count; i++, y += fonts->meta.line) {
        const TextLine *line = &dialog->detail_lines[i];
        canvas_text(canvas, &fonts->meta, x, y, dialog->text.details + line->start, line->length, COLOUR_TEXT_DIM);
    }
    buttons_draw(&dialog->buttons, ui);
}

static uint32_t dialog_hints(Screen *screen, Hint *hints)
{
    Dialog *dialog = (Dialog *)screen;
    uint32_t count = 0;
    hints[count++] = (Hint){ROLE_A, 0, dialog->buttons.items[dialog->buttons.focus].label};
    if (dialog->text.cancel >= 0 && dialog->text.cancel != dialog->buttons.focus)
        hints[count++] = (Hint){ROLE_B, 0, dialog->text.buttons[dialog->text.cancel]};
    return count;
}

static const ScreenKind dialog_kind = {dialog_input, dialog_draw, dialog_hints, NULL, NULL, DARKEN_DIALOG};

void dialog_init(Dialog *dialog, Ui *ui, const DialogText *text, Screen *asker, uint8_t question)
{
    memset(dialog, 0, sizeof *dialog);
    dialog->screen.kind = &dialog_kind;
    dialog->text = *text;
    dialog->asker = asker;
    dialog->question = question;
    Button items[4] = {{NULL, 0, false}};
    uint8_t count = text->count < 3 ? text->count : 3;
    dialog->text.count = count;
    for (uint8_t i = 0; i < count; i++)
        items[i] = (Button){text->buttons[i], 0, false};
    if (text->details)
        items[count++] = (Button){"Details", 0, false};
    buttons_set(&dialog->buttons, ui, items, count);
    dialog->buttons.focus = text->safe < count ? text->safe : 0;
    dialog->buttons.active = true;
    dialog_layout(dialog, ui);
}
