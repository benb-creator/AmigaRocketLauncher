#include "ui/widget/location.h"

#include <stdio.h>
#include <string.h>

/* The path from x 64, or 109 after the Back button; "›" 11 from either part; the focus pill 8
   beyond the text; the count right-aligned at 1216, the path's room ending 32 before it (ux.md 2.2
   at 2/3). */
enum { PATH_X = 64, AFTER_BACK = 109, SEP = 11, PILL = 8, RIGHT = 1216, ROOM_GAP = 32 };

static const char ellipsis[] = {(char)FONT_ELLIPSIS, 0};

static int location_width(const Font *font, const char *text)
{
    return (int)font_width(font, text, (uint32_t)strlen(text));
}

void location_set(LocationLine *line, Ui *ui, const Library *library)
{
    const Catalog *catalog = library->catalog;
    const Font *label = &ui->fonts->label;
    /* Every part: the tree's name, "..." for levels library_path leaves out, the categories, "All". */
    PathPart parts[PATH_PARTS];
    uint16_t path[PATH_PARTS - 3];
    uint32_t depth = 0, count = 0;
    for (uint16_t c = library->category; c != NONE16; c = catalog->categories[c].parent)
        depth++;
    uint32_t shown = library_path(library, path, PATH_PARTS - 3);
    parts[count++] = (PathPart){library->tree == NONE16 ? "" : catalog->trees[library->tree].name, {0, 0, 0, 0}, 0};
    if (shown < depth)
        parts[count++] = (PathPart){ellipsis, {0, 0, 0, 0}, depth - shown};
    for (uint32_t i = 0; i < shown; i++)
        parts[count++] = (PathPart){catalog->categories[path[i]].name, {0, 0, 0, 0}, depth - shown + i + 1};
    if (library->all)
        parts[count++] = (PathPart){"All", {0, 0, 0, 0}, depth + 1};

    uint32_t total = library_game_total(library);
    snprintf(line->total, sizeof line->total, "%lu game%s", (unsigned long)total, total == 1 ? "" : "s");
    line->has_back = library->category != NONE16;
    back_place(&line->back, PATH_X, LOCATION_Y);
    int start = line->has_back ? AFTER_BACK : PATH_X, x = start, sep = 2 * SEP + label->glyphs[155].advance;
    int room = RIGHT - location_width(&ui->fonts->meta, line->total) - ROOM_GAP - start;
    /* Parts 1 to hide go behind one "...", those next to the tree first, while the path is too wide. */
    uint32_t hide = 0;
    for (;; hide++) {
        int width = location_width(label, parts[0].text) + (hide ? location_width(label, ellipsis) + sep : 0);
        for (uint32_t i = hide + 1; i < count; i++)
            width += sep + location_width(label, parts[i].text);
        if (width <= room || hide + 2 >= count)
            break;
    }
    line->count = 0;
    for (uint32_t i = 0; i < count; i++) {
        if (i >= 1 && i < hide)
            continue;
        PathPart part = i >= 1 && i == hide ? (PathPart){ellipsis, {0, 0, 0, 0}, parts[hide].level} : parts[i];
        int width = location_width(label, part.text), left = room - (x - start);
        /* The last part is cut to what is left. */
        width = i + 1 == count && width > left ? (left > 0 ? left : 0) : width;
        part.bounds = rect_make(x, LOCATION_Y, width, LOCATION_H);
        line->parts[line->count++] = part;
        x += width + sep;
    }
    line->back.focused = line->active && line->focus == -1 && line->has_back;
    canvas_change(ui->canvas, rect_make(0, LOCATION_Y, 1280, LOCATION_H));
}

bool location_has(const LocationLine *line, int item)
{
    return item == -1 ? line->has_back : item >= 0 && item + 1 < line->count;
}

/* The focus pill of an item. */
static Rect location_item(const LocationLine *line, int item)
{
    if (item == -1)
        return line->back.bounds;
    Rect r = line->parts[item].bounds;
    return rect_make(r.x - PILL, r.y, r.w + 2 * PILL, r.h);
}

int location_above(const LocationLine *line, Rect tile)
{
    for (int item = -1; item + 1 < line->count; item++) {
        Rect r = location_item(line, item);
        if (location_has(line, item) && r.x < tile.x + tile.w && tile.x < r.x + r.w)
            return item;
    }
    return PATH_PARTS;
}

void location_set_focus(LocationLine *line, Ui *ui, int item)
{
    if (location_has(line, line->focus))
        canvas_change(ui->canvas, location_item(line, line->focus));
    line->focus = (int8_t)item;
    line->back.focused = line->active && item == -1;
    if (location_has(line, item))
        canvas_change(ui->canvas, location_item(line, item));
}

void location_set_active(LocationLine *line, Ui *ui, bool active)
{
    line->active = active;
    location_set_focus(line, ui, line->focus);
}

LocationAction location_input(LocationLine *line, Ui *ui, const InputEvent *event, uint32_t *level)
{
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        for (int item = -1; item + 1 < line->count; item++)
            if (location_has(line, item) && rect_contains(location_item(line, item), event->x, event->y)) {
                location_set_focus(line, ui, item);
                if (event->role == ROLE_POINT)
                    return LOCATION_TAKEN;
                *level = item >= 0 ? line->parts[item].level : 0;
                return item == -1 ? LOCATION_BACK : LOCATION_LEVEL;
            }
        return LOCATION_IGNORED;
    }
    switch (event->role) {
    case ROLE_LEFT:
        if (location_has(line, line->focus - 1))
            location_set_focus(line, ui, line->focus - 1);
        return LOCATION_TAKEN;
    case ROLE_RIGHT:
        if (location_has(line, line->focus + 1))
            location_set_focus(line, ui, line->focus + 1);
        return LOCATION_TAKEN;
    case ROLE_UP:
        return LOCATION_UP;
    case ROLE_DOWN:
        return LOCATION_DOWN;
    case ROLE_A:
        *level = line->focus >= 0 ? line->parts[line->focus].level : 0;
        return line->focus == -1 ? LOCATION_BACK : LOCATION_LEVEL;
    default:
        return LOCATION_IGNORED;
    }
}

void location_draw(const LocationLine *line, Ui *ui)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    if (!rect_overlaps(canvas->clip, rect_make(0, LOCATION_Y, 1280, LOCATION_H)))
        return;
    if (line->has_back)
        back_draw(&line->back, ui);
    int y = LOCATION_Y + (LOCATION_H - fonts->label.line) / 2;
    static const char separator[] = {(char)155};
    for (int i = 0; i < line->count; i++) {
        Rect r = line->parts[i].bounds;
        bool focused = line->active && line->focus == i;
        if (focused)
            canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_14, location_item(line, i), COLOUR_TEXT);
        if (i > 0)
            canvas_text(canvas, &fonts->label, r.x - SEP - fonts->label.glyphs[155].advance, y, separator, 1,
                COLOUR_TEXT_FAINT);
        canvas_text_fit(canvas, &fonts->label, r.x, y, line->parts[i].text, r.w,
            focused ? COLOUR_BG : i + 1 == line->count ? COLOUR_TEXT : COLOUR_TEXT_DIM);
    }
    uint32_t length = (uint32_t)strlen(line->total);
    canvas_text(canvas, &fonts->meta, RIGHT - (int)font_width(&fonts->meta, line->total, length),
        LOCATION_Y + (LOCATION_H - fonts->meta.line) / 2, line->total, length, COLOUR_TEXT_DIM);
}
