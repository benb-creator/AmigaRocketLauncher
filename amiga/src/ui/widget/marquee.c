#include "ui/widget/marquee.h"

#include <stdio.h>
#include <string.h>

/* Appends text to facts after a " · " when facts has something already. */
static void marquee_add(char *facts, uint32_t size, const char *text)
{
    uint32_t used = (uint32_t)strlen(facts);
    if (text[0] && used + 1 < size)
        snprintf(facts + used, size - used, "%s%s", used ? " \xB7 " : "", text);
}

/* Sets title and facts of the library's focused entry. */
static void marquee_fill(Marquee *marquee, const Library *library)
{
    const Catalog *catalog = library->catalog;
    char *facts = marquee->facts;
    uint32_t size = sizeof marquee->facts;
    facts[0] = 0;
    marquee->title = "";
    if (library->count == 0)
        return;
    Entry entry = library_entry(library, library->focus);
    if (entry.kind != ENTRY_GAME) {
        const Category *category = &catalog->categories[entry.index];
        uint32_t games = category->all;
        marquee->title = entry.kind == ENTRY_ALL ? "All" : category->name;
        snprintf(facts, size, "%lu game%s", (unsigned long)games, games == 1 ? "" : "s");
        if (entry.kind == ENTRY_CATEGORY && category->children) {
            char more[40];
            snprintf(more, sizeof more, "%u sub-categor%s", category->children, category->children == 1 ? "y" : "ies");
            marquee_add(facts, size, more);
        }
        return;
    }
    const Game *game = &catalog->games[entry.index];
    marquee->title = game->title;
    if (game->launches == 0)
        marquee_add(facts, size, "Can't start on THEA1200");
    if (game->year) {
        char year[8];
        snprintf(year, sizeof year, "%u", game->year);
        marquee_add(facts, size, year);
    }
    /* The genre path, from the top genre down to the game's own. */
    uint16_t path[8];
    uint32_t depth = 0;
    for (uint16_t c = game->genre; c != NONE16 && depth < 8; c = catalog->categories[c].parent)
        path[depth++] = c;
    char genre[128] = "";
    for (uint32_t used = 0; depth > 0 && used + 1 < sizeof genre; used = (uint32_t)strlen(genre)) {
        depth--;
        snprintf(genre + used, sizeof genre - used, "%s%s", used ? " \x9B " : "", catalog->categories[path[depth]].name);
    }
    marquee_add(facts, size, genre);
    marquee_add(facts, size, game->publisher);
}

/* The width of its lines; the part to draw again is that of the old and the new text, so that it
   is not joined with the glow of a tile in the first row into a band across the screen. */
static int marquee_width(const Marquee *marquee, const Fonts *fonts)
{
    int title = marquee->title ? (int)font_width(&fonts->title, marquee->title, (uint32_t)strlen(marquee->title)) : 0;
    int facts = (int)font_width(&fonts->label, marquee->facts, (uint32_t)strlen(marquee->facts));
    title = title > facts ? title : facts;
    return title < 1280 - 2 * MARGIN_X ? title : 1280 - 2 * MARGIN_X;
}

void marquee_set(Marquee *marquee, Ui *ui, const Library *library)
{
    int before = marquee_width(marquee, ui->fonts);
    marquee_fill(marquee, library);
    int after = marquee_width(marquee, ui->fonts);
    canvas_change(ui->canvas, rect_make(MARGIN_X, MARQUEE_Y, before > after ? before : after, MARQUEE_H));
}

void marquee_draw(const Marquee *marquee, Ui *ui)
{
    Canvas *canvas = ui->canvas;
    const Fonts *fonts = ui->fonts;
    if (!rect_overlaps(canvas->clip, rect_make(0, MARQUEE_Y, 1280, MARQUEE_H)))
        return;
    canvas_text_fit(canvas, &fonts->title, MARGIN_X, MARQUEE_Y, marquee->title, 1280 - 2 * MARGIN_X, COLOUR_TEXT);
    canvas_text_fit(canvas, &fonts->label, MARGIN_X, MARQUEE_Y + fonts->title.line, marquee->facts, 1280 - 2 * MARGIN_X,
        COLOUR_TEXT_DIM);
}
