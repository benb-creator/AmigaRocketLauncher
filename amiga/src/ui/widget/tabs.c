#include "ui/widget/tabs.h"

#include <string.h>

/* A tab: 13 before and after its label; the chevron of Browse by 5 after it (20 and 8 units at
   2/3). Menu, the three dots, at x 1173; the tabs end 16 before it. */
enum { PAD = 13, CHEVRON_GAP = 5, MENU_X = 1173, BAR = 3, BAR_ABOVE = 5 };

/* Width of the label, with the chevron of Browse by. */
static int tabs_label(const Library *library, const Fonts *fonts, uint16_t tree)
{
    const Tree *record = &library->catalog->trees[tree];
    int width = (int)font_width(&fonts->label, record->tab, (uint32_t)strlen(record->tab));
    return record->kind == TREE_BROWSE_BY ? width + CHEVRON_GAP + fonts->icons19.glyphs[ICON_CHEVRON_DOWN].advance : width;
}

void tabs_set(Tabs *tabs, Ui *ui, const Library *library)
{
    const Fonts *fonts = ui->fonts;
    uint16_t trees[TABS];
    uint32_t count = library->tab_count < TABS ? library->tab_count : TABS, width = 0;
    for (uint32_t i = 0; i < count; i++) {
        trees[i] = library->tabs[i];
        width += (uint32_t)(2 * PAD + tabs_label(library, fonts, trees[i]));
    }
    /* Too wide: the last tab that is not Browse by goes, until the rest fit. */
    for (int i = (int)count - 1; i >= 0 && 64 + width > MENU_X - 16; i--) {
        if (library->catalog->trees[trees[i]].kind == TREE_BROWSE_BY)
            continue;
        width -= (uint32_t)(2 * PAD + tabs_label(library, fonts, trees[i]));
        memmove(&trees[i], &trees[i + 1], (count - (uint32_t)i - 1) * sizeof *trees);
        count--;
    }
    tabs->count = (uint8_t)count;
    int x = 64;
    for (uint8_t i = 0; i < tabs->count; i++) {
        tabs->trees[i] = trees[i];
        int w = 2 * PAD + tabs_label(library, fonts, trees[i]);
        tabs->bounds[i] = rect_make(x, TABS_Y, w, TABS_H);
        x += w;
    }
    tabs->bounds[tabs->count] = rect_make(MENU_X, TABS_Y, TABS_H, TABS_H);
    tabs->focus = tabs->focus > tabs->count ? tabs->count : tabs->focus;
    tabs_set_current(tabs, ui, library);
    canvas_change(ui->canvas, rect_make(0, TABS_Y, 1280, TABS_H));
}

void tabs_set_current(Tabs *tabs, Ui *ui, const Library *library)
{
    uint8_t current = tabs->count, browse = tabs->count;
    for (uint8_t i = 0; i < tabs->count; i++) {
        if (tabs->trees[i] == library->tree)
            current = i;
        if (library->catalog->trees[tabs->trees[i]].kind == TREE_BROWSE_BY)
            browse = i;
    }
    current = current < tabs->count ? current : browse;
    if (current != tabs->current) {
        if (tabs->current < tabs->count)
            canvas_change(ui->canvas, tabs->bounds[tabs->current]);
        if (current < tabs->count)
            canvas_change(ui->canvas, tabs->bounds[current]);
    }
    tabs->current = current;
}

void tabs_set_focus(Tabs *tabs, Ui *ui, uint8_t item)
{
    if (item > tabs->count || item == tabs->focus)
        return;
    canvas_change(ui->canvas, tabs->bounds[tabs->focus]);
    tabs->focus = item;
    canvas_change(ui->canvas, tabs->bounds[tabs->focus]);
}

void tabs_set_active(Tabs *tabs, Ui *ui, bool active)
{
    if (tabs->active != active)
        canvas_change(ui->canvas, tabs->bounds[tabs->focus]);
    tabs->active = active;
}

uint8_t tabs_nearest(const Tabs *tabs, int x)
{
    uint8_t nearest = 0;
    int best = 1 << 30;
    for (uint8_t i = 0; i <= tabs->count; i++) {
        int distance = tabs->bounds[i].x + tabs->bounds[i].w / 2 - x;
        distance = distance < 0 ? -distance : distance;
        if (distance < best)
            best = distance, nearest = i;
    }
    return nearest;
}

TabsAction tabs_input(Tabs *tabs, Ui *ui, const InputEvent *event)
{
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        for (uint8_t i = 0; i <= tabs->count; i++)
            if (rect_contains(tabs->bounds[i], event->x, event->y)) {
                tabs_set_focus(tabs, ui, i);
                return event->role == ROLE_A ? TABS_CHOSEN : TABS_TAKEN;
            }
        return TABS_IGNORED;
    }
    switch (event->role) {
    case ROLE_LEFT:
        if (tabs->focus > 0)
            tabs_set_focus(tabs, ui, (uint8_t)(tabs->focus - 1));
        return TABS_TAKEN;
    case ROLE_RIGHT:
        if (tabs->focus < tabs->count)
            tabs_set_focus(tabs, ui, (uint8_t)(tabs->focus + 1));
        return TABS_TAKEN;
    case ROLE_UP:
        return TABS_TAKEN;
    case ROLE_DOWN:
        return TABS_DOWN;
    case ROLE_A:
        return TABS_CHOSEN;
    default:
        return TABS_IGNORED;
    }
}

void tabs_draw(const Tabs *tabs, Ui *ui, const Library *library)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    if (!rect_overlaps(canvas->clip, rect_make(0, TABS_Y, 1280, TABS_H)))
        return;
    for (uint8_t i = 0; i <= tabs->count; i++) {
        Rect r = tabs->bounds[i];
        if (!rect_overlaps(r, canvas->clip))
            continue;
        bool focused = tabs->active && tabs->focus == i;
        if (focused)
            canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_21, r, COLOUR_TEXT);
        if (i == tabs->count) {
            int inset = (TABS_H - fonts->icons24.line) / 2;
            canvas_mask(canvas, &fonts->icons24, ICON_MORE, r.x + inset, r.y + inset, focused ? COLOUR_BG : COLOUR_TEXT, 0);
            continue;
        }
        const Tree *tree = &library->catalog->trees[tabs->trees[i]];
        bool current = tabs->current == i;
        uint16_t ink = focused ? COLOUR_BG : current ? COLOUR_ACCENT : COLOUR_TEXT_DIM;
        uint32_t length = (uint32_t)strlen(tree->tab);
        int end = canvas_text(canvas, &fonts->label, r.x + PAD, r.y + (TABS_H - fonts->label.line) / 2, tree->tab, length, ink);
        if (tree->kind == TREE_BROWSE_BY)
            canvas_mask(canvas, &fonts->icons19, ICON_CHEVRON_DOWN, end + CHEVRON_GAP, r.y + (TABS_H - fonts->icons19.line) / 2,
                ink, 0);
        if (current)
            canvas_fill(canvas, rect_make(r.x + PAD, r.y + TABS_H - BAR_ABOVE - BAR, end - r.x - PAD, BAR),
                focused ? COLOUR_BG : COLOUR_ACCENT);
    }
}
