#include "ui/widget/hints.h"

#include <string.h>

/* The row of the hint bar (thea1200-frontend.md 1.2). */
enum { HINT_Y = 668, HINT_H = 21 };

/* Draws (canvas set) or measures the glyph of one role; returns its width. */
static int hints_glyph(const Ui *ui, uint8_t device, uint8_t role, int x, uint16_t ink, Canvas *canvas)
{
    static const uint8_t pad[] = {[ROLE_UP] = ICON_PAD_DPAD, [ROLE_DOWN] = ICON_PAD_DPAD, [ROLE_LEFT] = ICON_PAD_DPAD,
        [ROLE_RIGHT] = ICON_PAD_DPAD, [ROLE_A] = ICON_PAD_A, [ROLE_B] = ICON_PAD_B, [ROLE_X] = ICON_PAD_X,
        [ROLE_Y] = ICON_PAD_Y, [ROLE_L] = ICON_PAD_L, [ROLE_R] = ICON_PAD_R, [ROLE_MENU] = ICON_PAD_MENU};
    /* The keys of thea1200-frontend.md 2; letter keys jump, so L and R are "A-Z". */
    static const char *const keys[] = {[ROLE_UP] = "Cursor", [ROLE_DOWN] = "Cursor", [ROLE_LEFT] = "Cursor",
        [ROLE_RIGHT] = "Cursor", [ROLE_A] = "Return", [ROLE_B] = "Esc", [ROLE_X] = "F4", [ROLE_L] = "A\x96Z",
        [ROLE_R] = "A\x96Z", [ROLE_HOME] = "Tab", [ROLE_MENU] = "F10", [ROLE_FAVOURITE] = "Ctrl+D",
        [ROLE_QUIT] = "Ctrl+Q"};
    const Fonts *fonts = ui->fonts;
    uint8_t glyph = device == DEVICE_PAD || device == DEVICE_JOYSTICK ? (role < sizeof pad ? pad[role] : 0)
        : device == DEVICE_MOUSE && (role == ROLE_A || role == ROLE_B) ? (role == ROLE_A ? ICON_MOUSE_LEFT : ICON_MOUSE_RIGHT)
        : 0;
    if (glyph) {
        if (canvas)
            canvas_mask(canvas, &fonts->icons19, glyph, x, HINT_Y + (HINT_H - fonts->icons19.line) / 2, ink, 0);
        return fonts->icons19.glyphs[glyph].advance;
    }
    const char *name = role < sizeof keys / sizeof keys[0] ? keys[role] : NULL;
    if (!name || (device != DEVICE_KEYBOARD && device != DEVICE_MOUSE))
        return 0;
    /* A key cap: the name in a box. */
    int width = (int)font_width(&fonts->meta, name, (uint32_t)strlen(name)) + 12;
    if (canvas) {
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, rect_make(x, HINT_Y, width, HINT_H), COLOUR_SURFACE_HI);
        canvas_text(canvas, &fonts->meta, x + 6, HINT_Y + (HINT_H - fonts->meta.line) / 2, name, (uint32_t)strlen(name), ink);
    }
    return width;
}

/* Draws or measures one hint from x; returns its width. */
static int hints_one(const HintBar *bar, const Ui *ui, uint32_t i, int x, Canvas *canvas)
{
    const Hint *hint = &bar->items[i];
    uint16_t ink = bar->pointed == (int)i ? COLOUR_TEXT : COLOUR_TEXT_DIM;
    int width = hints_glyph(ui, bar->device, hint->role, x, ink, canvas);
    /* L and R share one key cap on the keyboard. */
    if (hint->second && (bar->device == DEVICE_PAD || bar->device == DEVICE_JOYSTICK))
        width += 4 + hints_glyph(ui, bar->device, hint->second, x + width + 4, ink, canvas);
    if (width)
        width += 6;
    uint32_t length = (uint32_t)strlen(hint->word);
    if (canvas)
        canvas_text(canvas, &ui->fonts->meta, x + width, HINT_Y + (HINT_H - ui->fonts->meta.line) / 2, hint->word,
            length, ink);
    return width + (int)font_width(&ui->fonts->meta, hint->word, length);
}

void hints_set(HintBar *bar, Ui *ui, const Hint *hints, uint32_t count)
{
    count = count < HINTS ? count : HINTS;
    bool same = count == bar->count && ui->device == bar->device;
    for (uint32_t i = 0; same && i < count; i++)
        same = hints[i].role == bar->items[i].role && hints[i].second == bar->items[i].second
            && strcmp(hints[i].word, bar->items[i].word) == 0;
    if (same)
        return;
    Rect before = rect_make(MARGIN_X, HINT_Y, 0, HINT_H);
    for (uint32_t i = 0; i < bar->count; i++)
        before.w = (int16_t)(bar->bounds[i].x + bar->bounds[i].w - MARGIN_X);
    canvas_change(ui->canvas, before);
    bar->count = (uint8_t)count;
    bar->device = ui->device;
    if (bar->pointed >= (int)count)
        bar->pointed = -1;
    for (uint32_t i = 0; i < count; i++)
        bar->items[i] = hints[i];
    int x = MARGIN_X;
    for (uint32_t i = 0; i < count; i++) {
        int width = hints_one(bar, ui, i, x, NULL);
        bar->bounds[i] = rect_make(x, HINT_Y, width, HINT_H);
        x += width + 24;
    }
    canvas_change(ui->canvas, rect_make(MARGIN_X, HINT_Y, x - MARGIN_X, HINT_H));
}

uint8_t hints_input(HintBar *bar, Ui *ui, const InputEvent *event, bool *taken)
{
    *taken = false;
    if (event->device != DEVICE_MOUSE || (event->role != ROLE_POINT && event->role != ROLE_A))
        return ROLE_NONE;
    int pointed = -1;
    for (uint32_t i = 0; i < bar->count; i++)
        if (rect_contains(bar->bounds[i], event->x, event->y))
            pointed = (int)i;
    if (pointed != bar->pointed) {
        if (bar->pointed >= 0)
            canvas_change(ui->canvas, bar->bounds[bar->pointed]);
        if (pointed >= 0)
            canvas_change(ui->canvas, bar->bounds[pointed]);
        bar->pointed = (int8_t)pointed;
    }
    *taken = pointed >= 0;
    if (pointed < 0 || event->role != ROLE_A)
        return ROLE_NONE;
    return bar->items[pointed].second ? bar->items[pointed].second : bar->items[pointed].role;
}

void hints_draw(const HintBar *bar, Ui *ui)
{
    if (!rect_overlaps(rect_make(0, HINT_Y, ui->canvas->width, HINT_H), ui->canvas->clip))
        return;
    for (uint32_t i = 0; i < bar->count; i++)
        hints_one(bar, ui, i, bar->bounds[i].x, ui->canvas);
}
