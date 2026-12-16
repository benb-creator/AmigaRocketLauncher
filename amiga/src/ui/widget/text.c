#include "ui/widget/text.h"

void text_set(TextBlock *block, const Font *font, const char *text, Rect bounds, TextLine *lines, uint32_t capacity)
{
    block->text = text;
    block->font = font;
    block->bounds = bounds;
    block->lines = lines;
    block->count = font_wrap(font, text, (uint32_t)bounds.w, lines, capacity);
    block->top = 0;
}

uint32_t text_rows(const TextBlock *block)
{
    return (uint32_t)block->bounds.h / block->font->line;
}

int text_height(const TextBlock *block)
{
    uint32_t rows = text_rows(block), left = block->count - block->top;
    return (int)(left < rows ? left : rows) * block->font->line;
}

bool text_cut(const TextBlock *block)
{
    return block->count > 0 && block->lines[block->count - 1].cut;
}

void text_scroll(TextBlock *block, Ui *ui, int32_t top)
{
    uint32_t rows = text_rows(block), last = block->count > rows ? block->count - rows : 0;
    uint32_t wanted = top < 0 ? 0 : (uint32_t)top > last ? last : (uint32_t)top;
    if (wanted == block->top)
        return;
    block->top = wanted;
    canvas_change(ui->canvas, block->bounds);
}

void text_draw(const TextBlock *block, Ui *ui, uint16_t colour)
{
    static const char ellipsis[] = {(char)FONT_ELLIPSIS};
    Canvas *canvas = ui->canvas;
    if (!rect_overlaps(block->bounds, canvas->clip))
        return;
    uint32_t end = block->top + text_rows(block);
    int y = block->bounds.y;
    for (uint32_t i = block->top; i < block->count && i < end; i++, y += block->font->line) {
        const TextLine *line = &block->lines[i];
        int x = canvas_text(canvas, block->font, block->bounds.x, y, block->text + line->start, line->length, colour);
        if (line->cut)
            canvas_text(canvas, block->font, x, y, ellipsis, 1, colour);
    }
}
