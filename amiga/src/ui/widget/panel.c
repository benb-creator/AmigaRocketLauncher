#include "ui/widget/panel.h"

#include <string.h>

/* Content 32 from the panel's edge; the title line at the top margin, rows 16 under it. */
enum { PANEL_X = 1280 - PANEL_WIDTH, INSET = 32, TITLE_Y = MARGIN_Y, ROWS_Y = MARGIN_Y + ROW_HEIGHT + 16 };

void panel_init(Panel *panel, const char *title)
{
    memset(panel, 0, sizeof *panel);
    panel->bounds = rect_make(PANEL_X, 0, PANEL_WIDTH, 720);
    panel->title = title;
    back_place(&panel->back, PANEL_X + INSET, TITLE_Y + (ROW_HEIGHT - BACK_SIZE) / 2);
}

/* Rows that fit, with room for the note. */
static uint8_t panel_visible(const Panel *panel)
{
    int room = 720 - MARGIN_Y - ROWS_Y - (panel->note ? 29 : 0);
    return (uint8_t)(room / ROW_HEIGHT);
}

static Rect panel_row(const Panel *panel, uint8_t row)
{
    return rect_make(PANEL_X + 16, ROWS_Y + (row - panel->top) * ROW_HEIGHT, PANEL_WIDTH - 32, ROW_HEIGHT);
}

void panel_set_rows(Panel *panel, Ui *ui, const PanelRow *rows, uint8_t count, uint8_t focus)
{
    panel->count = count < PANEL_ROWS ? count : PANEL_ROWS;
    memcpy(panel->rows, rows, panel->count * sizeof *rows);
    panel->focus = focus < panel->count ? focus : 0;
    panel->top = 0;
    uint8_t visible = panel_visible(panel);
    if (panel->focus >= visible)
        panel->top = (uint8_t)(panel->focus - visible + 1);
    panel->back.focused = false;
    canvas_change(ui->canvas, panel->bounds);
}

/* Focus on row, or on the Back button for row -1; scrolls the row into view. */
static void panel_set_focus(Panel *panel, Ui *ui, int row)
{
    if (row < 0) {
        canvas_change(ui->canvas, panel_row(panel, panel->focus));
        back_set_focused(&panel->back, ui, true);
        return;
    }
    back_set_focused(&panel->back, ui, false);
    uint8_t visible = panel_visible(panel), top = panel->top;
    if (row < top)
        top = (uint8_t)row;
    else if (row >= top + visible)
        top = (uint8_t)(row - visible + 1);
    if (top != panel->top) {
        panel->top = top;
        canvas_change(ui->canvas, panel->bounds);
    }
    canvas_change(ui->canvas, panel_row(panel, panel->focus));
    panel->focus = (uint8_t)row;
    canvas_change(ui->canvas, panel_row(panel, panel->focus));
}

/* The next row from row in direction step that can be chosen; -1 when there is none. */
static int panel_next(const Panel *panel, int row, int step)
{
    for (row += step; row >= 0 && row < panel->count; row += step)
        if (!(panel->rows[row].flags & ROW_DISABLED))
            return row;
    return -1;
}

PanelAction panel_input(Panel *panel, Ui *ui, const InputEvent *event)
{
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        int back = back_input(&panel->back, ui, event);
        if (back != BUTTONS_IGNORED) {
            if (panel->count)
                canvas_change(ui->canvas, panel_row(panel, panel->focus));
            return back == 0 ? PANEL_BACK : PANEL_TAKEN;
        }
        if (!rect_contains(panel->bounds, event->x, event->y))
            return event->role == ROLE_A ? PANEL_CLOSE : PANEL_IGNORED;
        for (uint8_t row = panel->top; row < panel->count && row < panel->top + panel_visible(panel); row++)
            if (rect_contains(panel_row(panel, row), event->x, event->y)) {
                panel_set_focus(panel, ui, row);
                return event->role == ROLE_A && !(panel->rows[row].flags & ROW_DISABLED) ? PANEL_CHOSEN : PANEL_TAKEN;
            }
        return PANEL_TAKEN;
    }
    bool on_back = panel->back.focused || panel->count == 0;
    int next;
    switch (event->role) {
    case ROLE_UP:
        if (!on_back)
            panel_set_focus(panel, ui, panel_next(panel, panel->focus, -1));
        return PANEL_TAKEN;
    case ROLE_DOWN:
        next = on_back ? panel_next(panel, -1, 1) : panel_next(panel, panel->focus, 1);
        if (next >= 0)
            panel_set_focus(panel, ui, next);
        return PANEL_TAKEN;
    case ROLE_L:
    case ROLE_R:
        next = event->role == ROLE_L ? panel_next(panel, -1, 1) : panel_next(panel, panel->count, -1);
        if (next >= 0)
            panel_set_focus(panel, ui, next);
        return PANEL_TAKEN;
    case ROLE_A:
        return on_back ? PANEL_BACK : panel->rows[panel->focus].flags & ROW_DISABLED ? PANEL_TAKEN : PANEL_CHOSEN;
    case ROLE_B:
    case ROLE_LEFT:
        return PANEL_BACK;
    default:
        return PANEL_IGNORED;
    }
}

void panel_draw(const Panel *panel, Ui *ui)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    if (!rect_overlaps(panel->bounds, canvas->clip))
        return;
    canvas_fill(canvas, panel->bounds, COLOUR_SURFACE);
    back_draw(&panel->back, ui);
    /* The title moves 68 units (45 px) to the right of the Back button's place (ux.md 2.13). */
    int text_x = PANEL_X + INSET + 45;
    canvas_text_fit(canvas, &fonts->label, text_x, TITLE_Y + (ROW_HEIGHT - fonts->label.line) / 2, panel->title,
        PANEL_X + PANEL_WIDTH - INSET - text_x, COLOUR_TEXT);
    uint8_t visible = panel_visible(panel), end = panel->top;
    for (uint8_t row = panel->top; row < panel->count && row < panel->top + visible; row++, end++) {
        Rect r = panel_row(panel, row);
        if (!rect_overlaps(r, canvas->clip))
            continue;
        const PanelRow *item = &panel->rows[row];
        bool focused = row == panel->focus && !panel->back.focused;
        uint16_t ink = focused ? COLOUR_BG : item->flags & ROW_DISABLED ? COLOUR_TEXT_FAINT : COLOUR_TEXT;
        if (focused)
            canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, r, COLOUR_TEXT);
        int x = r.x + 16, right = r.x + r.w - 16;
        int icon_y = r.y + (ROW_HEIGHT - fonts->icons19.line) / 2;
        if (item->icon) {
            canvas_mask(canvas, &fonts->icons19, item->icon, x, icon_y, ink, 0);
            x += fonts->icons19.glyphs[item->icon].advance + 12;
        }
        if (item->flags & ROW_TICKED) {
            right -= fonts->icons19.glyphs[ICON_CHECK].advance;
            canvas_mask(canvas, &fonts->icons19, ICON_CHECK, right, icon_y, focused ? COLOUR_BG : COLOUR_ACCENT, 0);
        } else if (item->flags & ROW_MORE) {
            static const char more[] = {(char)155};
            right -= fonts->label.glyphs[155].advance;
            canvas_text(canvas, &fonts->label, right, r.y + (ROW_HEIGHT - fonts->label.line) / 2, more, 1, ink);
        }
        canvas_text_fit(canvas, &fonts->label, x, r.y + (ROW_HEIGHT - fonts->label.line) / 2, item->label,
            right - 8 - x, ink);
    }
    if (panel->note)
        canvas_text_fit(canvas, &fonts->meta, PANEL_X + INSET, ROWS_Y + (end - panel->top) * ROW_HEIGHT + 8, panel->note,
            PANEL_WIDTH - 2 * INSET, COLOUR_TEXT_DIM);
}
