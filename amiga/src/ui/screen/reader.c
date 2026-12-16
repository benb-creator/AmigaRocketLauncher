#include "ui/screen/reader.h"

#include "ui/app.h"

#include <stdio.h>
#include <string.h>

/* One column of 1000 units at 2/3, from under the top bar's row to above the hint bar. */
enum { TOP_H = 44, TITLE_X = MARGIN_X + 45, COLUMN_W = 667, COLUMN_X = (1280 - COLUMN_W) / 2, TEXT_Y = 96,
    TEXT_BOTTOM = 648 };

void reader_close(ReaderScreen *reader)
{
    mem_free(reader->mem, reader->lines);
    mem_free(reader->mem, reader->text);
    reader->lines = NULL;
    reader->text = NULL;
}

static void reader_scroll(ReaderScreen *reader, Ui *ui, int32_t lines)
{
    text_scroll(&reader->block, ui, (int32_t)reader->block.top + lines);
    canvas_change(ui->canvas, rect_make(COLUMN_X, MARGIN_Y, 1280 - MARGIN_X - COLUMN_X, TOP_H));
}

static void reader_input(Screen *screen, App *app, const InputEvent *event)
{
    ReaderScreen *reader = (ReaderScreen *)screen;
    Ui *ui = app_ui(app);
    int32_t rows = (int32_t)text_rows(&reader->block);
    int back = back_input(&reader->back, ui, event);
    if (back == 0 || event->role == ROLE_B) {
        reader_close(reader);
        app_pop(app);
        return;
    }
    if (back != BUTTONS_IGNORED)
        return;
    switch (event->role) {
    case ROLE_UP:
        if (reader->block.top == 0)
            back_set_focused(&reader->back, ui, true);
        reader_scroll(reader, ui, -1);
        break;
    case ROLE_DOWN:
        if (reader->back.focused)
            back_set_focused(&reader->back, ui, false);
        else
            reader_scroll(reader, ui, 1);
        break;
    case ROLE_L:
        reader_scroll(reader, ui, -rows);
        break;
    case ROLE_R:
        reader_scroll(reader, ui, rows);
        break;
    case ROLE_WHEEL:
        reader_scroll(reader, ui, 3 * event->y);
        break;
    case ROLE_POINT:
        back_set_focused(&reader->back, ui, false);
        break;
    default:
        break;
    }
}

static void reader_draw(Screen *screen, Ui *ui)
{
    ReaderScreen *reader = (ReaderScreen *)screen;
    const Fonts *fonts = ui->fonts;
    const TextBlock *block = &reader->block;
    uint32_t rows = text_rows(block), pages = (block->count + rows - 1) / rows;
    uint32_t page = block->count > rows && block->top + rows >= block->count ? pages : block->top / rows + 1;
    int y = MARGIN_Y + (TOP_H - fonts->label.line) / 2;
    back_draw(&reader->back, ui);
    snprintf(reader->page, sizeof reader->page, pages > 1 ? "Page %lu of %lu" : "", (unsigned long)page,
        (unsigned long)pages);
    int width = (int)font_width(&fonts->meta, reader->page, (uint32_t)strlen(reader->page));
    canvas_text(ui->canvas, &fonts->meta, 1280 - MARGIN_X - width, y, reader->page, (uint32_t)strlen(reader->page),
        COLOUR_TEXT_DIM);
    canvas_text_fit(ui->canvas, &fonts->label, TITLE_X, y, reader->title, 1280 - MARGIN_X - 160 - TITLE_X,
        COLOUR_TEXT_DIM);
    text_draw(block, ui, COLOUR_TEXT);
}

static uint32_t reader_hints(Screen *screen, Hint *hints)
{
    ReaderScreen *reader = (ReaderScreen *)screen;
    uint32_t count = 0;
    if (reader->back.focused)
        hints[count++] = (Hint){ROLE_A, 0, "Back"};
    else if (reader->block.count > text_rows(&reader->block))
        hints[count++] = (Hint){ROLE_DOWN, 0, "Scroll"};
    hints[count++] = (Hint){ROLE_B, 0, "Back"};
    return count;
}

static const ScreenKind reader_kind = {reader_input, reader_draw, reader_hints, NULL, NULL, 0};

void reader_open(ReaderScreen *reader, App *app, const char *title, const char *text, const char *credit)
{
    Ui *ui = app_ui(app);
    const Font *body = &ui->fonts->body;
    /* Paragraphs get an empty line between them, which font_wrap gives for "\n\n". */
    uint32_t length = 0, breaks = 0;
    for (; text[length]; length++)
        breaks += text[length] == '\n';
    uint32_t size = length + breaks + 2 + (uint32_t)strlen(credit) + 1;
    /* A line holds some 70 letters; 24 is a bound for any sensible text. */
    uint32_t capacity = size / 24 + 2 * breaks + 8;
    memset(reader, 0, sizeof *reader);
    reader->screen.kind = &reader_kind;
    reader->screen.bounds = rect_make(0, 0, 1280, 720);
    reader->mem = app->mem;
    reader->title = title;
    reader->text = mem_alloc(app->mem, size);
    reader->lines = mem_alloc(app->mem, capacity * (uint32_t)sizeof *reader->lines);
    if (!reader->text || !reader->lines) {
        reader_close(reader);
        return;
    }
    char *out = reader->text;
    for (const char *c = text; *c; c++) {
        *out++ = *c;
        if (*c == '\n')
            *out++ = '\n';
    }
    snprintf(out, size - (uint32_t)(out - reader->text), credit[0] ? "\n\n%s" : "%s", credit);
    back_place(&reader->back, MARGIN_X, MARGIN_Y + (TOP_H - BACK_SIZE) / 2);
    int rows = (TEXT_BOTTOM - TEXT_Y) / body->line;
    text_set(&reader->block, body, reader->text, rect_make(COLUMN_X, TEXT_Y, COLUMN_W, rows * body->line), reader->lines,
        capacity);
    app_push(app, &reader->screen);
}
