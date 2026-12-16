#include "ui/widget/buttons.h"

#include <string.h>

int buttons_set(Buttons *buttons, const Ui *ui, const Button *items, uint8_t count)
{
    /* Padding 21 and gap 16: 32 and 24 units at 2/3 (ux.md 1.3). */
    const Fonts *fonts = ui->fonts;
    buttons->count = count < BUTTONS ? count : BUTTONS;
    buttons->focus = 0;
    int x = 0;
    for (uint8_t i = 0; i < buttons->count; i++) {
        buttons->items[i] = items[i];
        int width = 42 + (int)font_width(&fonts->label, items[i].label, (uint32_t)strlen(items[i].label));
        if (items[i].icon)
            width += fonts->icons19.glyphs[items[i].icon].advance + 8;
        buttons->bounds[i] = rect_make(x, 0, width, BUTTON_HEIGHT);
        x += width + 16;
    }
    return x > 0 ? x - 16 : 0;
}

void buttons_place(Buttons *buttons, int x, int y)
{
    int shift = x - (buttons->count ? buttons->bounds[0].x : 0);
    for (uint8_t i = 0; i < buttons->count; i++)
        buttons->bounds[i].x = (int16_t)(buttons->bounds[i].x + shift), buttons->bounds[i].y = (int16_t)y;
}

static void buttons_set_focus(Buttons *buttons, Ui *ui, uint8_t focus)
{
    if (focus == buttons->focus)
        return;
    canvas_change(ui->canvas, buttons->bounds[buttons->focus]);
    canvas_change(ui->canvas, buttons->bounds[focus]);
    buttons->focus = focus;
}

int buttons_input(Buttons *buttons, Ui *ui, const InputEvent *event)
{
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        for (uint8_t i = 0; i < buttons->count; i++)
            if (rect_contains(buttons->bounds[i], event->x, event->y)) {
                buttons_set_focus(buttons, ui, i);
                return event->role == ROLE_A && !buttons->items[i].disabled ? i : BUTTONS_TAKEN;
            }
        return BUTTONS_IGNORED;
    }
    if (!buttons->active)
        return BUTTONS_IGNORED;
    switch (event->role) {
    case ROLE_LEFT:
        if (buttons->focus == 0)
            return BUTTONS_IGNORED;
        buttons_set_focus(buttons, ui, (uint8_t)(buttons->focus - 1));
        return BUTTONS_TAKEN;
    case ROLE_RIGHT:
        if (buttons->focus + 1 >= buttons->count)
            return BUTTONS_IGNORED;
        buttons_set_focus(buttons, ui, (uint8_t)(buttons->focus + 1));
        return BUTTONS_TAKEN;
    case ROLE_A:
        return buttons->items[buttons->focus].disabled ? BUTTONS_TAKEN : buttons->focus;
    default:
        return BUTTONS_IGNORED;
    }
}

void buttons_set_active(Buttons *buttons, Ui *ui, bool active)
{
    if (buttons->active != active && buttons->count)
        canvas_change(ui->canvas, buttons->bounds[buttons->focus]);
    buttons->active = active;
}

void buttons_draw(const Buttons *buttons, Ui *ui)
{
    const Fonts *fonts = ui->fonts;
    Canvas *canvas = ui->canvas;
    for (uint8_t i = 0; i < buttons->count; i++) {
        Rect r = buttons->bounds[i];
        if (!rect_overlaps(r, canvas->clip))
            continue;
        const Button *item = &buttons->items[i];
        bool focused = buttons->active && buttons->focus == i;
        uint16_t ink = focused ? COLOUR_BG : item->disabled ? COLOUR_TEXT_FAINT : COLOUR_TEXT;
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, r, focused ? COLOUR_TEXT : COLOUR_SURFACE_HI);
        int x = r.x + 21;
        if (item->icon) {
            canvas_mask(canvas, &fonts->icons19, item->icon, x, r.y + (BUTTON_HEIGHT - fonts->icons19.line) / 2, ink, 0);
            x += fonts->icons19.glyphs[item->icon].advance + 8;
        }
        canvas_text(canvas, &fonts->label, x, r.y + (BUTTON_HEIGHT - fonts->label.line) / 2, item->label,
            (uint32_t)strlen(item->label), ink);
    }
}

void back_place(BackButton *back, int x, int y)
{
    back->bounds = rect_make(x, y, BACK_SIZE, BACK_SIZE);
}

int back_input(BackButton *back, Ui *ui, const InputEvent *event)
{
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        if (!rect_contains(back->bounds, event->x, event->y))
            return BUTTONS_IGNORED;
        back_set_focused(back, ui, true);
        return event->role == ROLE_A ? 0 : BUTTONS_TAKEN;
    }
    return back->focused && event->role == ROLE_A ? 0 : BUTTONS_IGNORED;
}

void back_set_focused(BackButton *back, Ui *ui, bool focused)
{
    if (back->focused != focused)
        canvas_change(ui->canvas, back->bounds);
    back->focused = focused;
}

void back_draw(const BackButton *back, Ui *ui)
{
    const Fonts *fonts = ui->fonts;
    if (!rect_overlaps(back->bounds, ui->canvas->clip))
        return;
    /* Disc 28 with arrow-left 19 (ux.md 2.13: disc 44, arrow 28, at 2/3). */
    canvas_round(ui->canvas, &fonts->shapes, SHAPE_ROUND_14, back->bounds, back->focused ? COLOUR_TEXT : COLOUR_SURFACE_HI);
    int inset = (BACK_SIZE - fonts->icons19.line) / 2;
    canvas_mask(ui->canvas, &fonts->icons19, ICON_ARROW_LEFT, back->bounds.x + inset, back->bounds.y + inset,
        back->focused ? COLOUR_BG : COLOUR_TEXT, 0);
}
