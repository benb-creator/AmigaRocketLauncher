#include "ui/font.h"

#include "base/be.h"
#include "base/file.h"

#include <string.h>

FontError font_open(Font *font, Mem *mem, const char *path)
{
    enum { HEADER = 16, RECORD = 12 };
    File file;
    if (!file_open(&file, path))
        return FONT_MISSING;
    memset(font, 0, sizeof *font);
    font->mem = mem;
    font->data = file.size >= HEADER + 256 * RECORD ? mem_alloc(mem, file.size) : NULL;
    FontError error = file.size < HEADER + 256 * RECORD ? FONT_DAMAGED : !font->data ? FONT_NO_MEMORY
        : file_read(&file, 0, font->data, file.size) ? FONT_OK : FONT_DAMAGED;
    file_close(&file);
    const uint8_t *data = font->data;
    if (error == FONT_OK && (memcmp(data, "ARLF", 4) != 0 || be16(data + 4) != 1 || be16(data + 6) != 256
        || be32(data + 12) > file.size - HEADER - 256 * RECORD))
        error = FONT_DAMAGED;
    if (error != FONT_OK) {
        font_close(font);
        return error;
    }
    font->line = be16(data + 8);
    font->ascent = be16(data + 10);
    font->pixels = data + HEADER + 256 * RECORD;
    uint32_t size = be32(data + 12);
    for (int code = 0; code < 256; code++) {
        const uint8_t *record = data + HEADER + RECORD * code;
        Glyph *glyph = &font->glyphs[code];
        glyph->offset = be32(record);
        glyph->width = be16(record + 4);
        glyph->height = be16(record + 6);
        glyph->left = (int8_t)record[8];
        glyph->top = (int8_t)record[9];
        glyph->advance = be16(record + 10);
        /* A picture outside the pixel data is left out; its advance stays. */
        if (glyph->offset > size || (uint32_t)glyph->width * glyph->height > size - glyph->offset)
            glyph->width = glyph->height = 0;
    }
    return FONT_OK;
}

void font_close(Font *font)
{
    mem_free(font->mem, font->data);
    font->data = NULL;
}

uint32_t font_width(const Font *font, const char *text, uint32_t length)
{
    uint32_t width = 0;
    for (uint32_t i = 0; i < length; i++)
        width += font->glyphs[(uint8_t)text[i]].advance;
    return width;
}

/* How many bytes of text fit into width with "..." after them. */
static uint32_t cut(const Font *font, const char *text, uint32_t length, uint32_t width)
{
    uint32_t room = width - (width < font->glyphs[FONT_ELLIPSIS].advance ? width : font->glyphs[FONT_ELLIPSIS].advance);
    uint32_t fit = 0, used = 0;
    while (fit < length && used + font->glyphs[(uint8_t)text[fit]].advance <= room)
        used += font->glyphs[(uint8_t)text[fit++]].advance;
    while (fit > 0 && text[fit - 1] == ' ')
        fit--;
    return fit;
}

uint32_t font_fit(const Font *font, const char *text, uint32_t length, uint32_t width)
{
    return font_width(font, text, length) <= width ? length : cut(font, text, length, width);
}

uint32_t font_wrap(const Font *font, const char *text, uint32_t width, TextLine *lines, uint32_t max)
{
    uint32_t count = 0, at = 0;
    while (text[at] && count < max) {
        uint32_t end = at, space = at, used = 0;
        while (text[end] && text[end] != '\n') {
            used += font->glyphs[(uint8_t)text[end]].advance;
            if (used > width)
                break;
            if (text[end] == ' ')
                space = end;
            end++;
        }
        uint32_t next;
        if (!text[end] || text[end] == '\n' || text[end] == ' ')
            next = text[end] ? end + 1 : end;
        else if (space > at) /* the line breaks at its last space, which goes */
            end = space, next = space + 1;
        else /* a word longer than the line breaks anywhere */
            end = end > at ? end : at + 1, next = end;
        lines[count++] = (TextLine){at, end - at, false};
        at = next;
    }
    if (text[at] && count > 0) {
        TextLine *last = &lines[count - 1];
        last->length = cut(font, text + last->start, last->length, width);
        last->cut = true;
    }
    return count;
}

FontError fonts_open(Fonts *fonts, Mem *mem, const char *folder)
{
    static const char *const names[] = {"title-xl.fnt", "title.fnt", "body.fnt", "label.fnt", "meta.fnt",
        "icons-24.fnt", "icons-19.fnt", "shapes.fnt"};
    Font *all[] = {&fonts->title_xl, &fonts->title, &fonts->body, &fonts->label, &fonts->meta, &fonts->icons24,
        &fonts->icons19, &fonts->shapes};
    for (int i = 0; i < 8; i++) {
        char path[256];
        FontError error = file_join(path, sizeof path, folder, names[i]) ? font_open(all[i], mem, path) : FONT_MISSING;
        if (error != FONT_OK) {
            while (i-- > 0)
                font_close(all[i]);
            return error;
        }
    }
    return FONT_OK;
}

void fonts_close(Fonts *fonts)
{
    Font *all[] = {&fonts->title_xl, &fonts->title, &fonts->body, &fonts->label, &fonts->meta, &fonts->icons24,
        &fonts->icons19, &fonts->shapes};
    for (int i = 0; i < 8; i++)
        font_close(all[i]);
}
