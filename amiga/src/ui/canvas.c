#include "ui/canvas.h"

#include <string.h>

Rect rect_cut(Rect a, Rect b)
{
    int left = a.x > b.x ? a.x : b.x, top = a.y > b.y ? a.y : b.y;
    int right = a.x + a.w < b.x + b.w ? a.x + a.w : b.x + b.w;
    int bottom = a.y + a.h < b.y + b.h ? a.y + a.h : b.y + b.h;
    return right > left && bottom > top ? rect_make(left, top, right - left, bottom - top) : rect_make(left, top, 0, 0);
}

/* The smallest rectangle around both. */
static Rect rect_join(Rect a, Rect b)
{
    int left = a.x < b.x ? a.x : b.x, top = a.y < b.y ? a.y : b.y;
    int right = a.x + a.w > b.x + b.w ? a.x + a.w : b.x + b.w;
    int bottom = a.y + a.h > b.y + b.h ? a.y + a.h : b.y + b.h;
    return rect_make(left, top, right - left, bottom - top);
}

void canvas_init(Canvas *canvas, uint16_t *pixels, uint16_t width, uint16_t height)
{
    canvas->pixels = pixels;
    canvas->width = width;
    canvas->height = height;
    canvas->clip = rect_make(0, 0, width, height);
    canvas->change_count = 0;
}

void canvas_change(Canvas *canvas, Rect r)
{
    r = rect_cut(r, rect_make(0, 0, canvas->width, canvas->height));
    if (r.w == 0)
        return;
    uint32_t best = 0, growth = UINT32_MAX;
    for (uint32_t i = 0; i < canvas->change_count; i++) {
        Rect joined = rect_join(canvas->changes[i], r);
        uint32_t more = (uint32_t)joined.w * joined.h - (uint32_t)canvas->changes[i].w * canvas->changes[i].h;
        if (rect_overlaps(canvas->changes[i], r)) {
            canvas->changes[i] = joined;
            return;
        }
        if (more < growth)
            best = i, growth = more;
    }
    if (canvas->change_count < CANVAS_CHANGES)
        canvas->changes[canvas->change_count++] = r;
    else
        canvas->changes[best] = rect_join(canvas->changes[best], r);
}

void canvas_change_all(Canvas *canvas)
{
    canvas->changes[0] = rect_make(0, 0, canvas->width, canvas->height);
    canvas->change_count = 1;
}

void canvas_set_clip(Canvas *canvas, Rect clip)
{
    canvas->clip = rect_cut(clip, rect_make(0, 0, canvas->width, canvas->height));
}

void canvas_fill(Canvas *canvas, Rect r, uint16_t colour)
{
    r = rect_cut(r, canvas->clip);
    uint32_t pair = (uint32_t)colour << 16 | colour;
    for (int y = r.y; y < r.y + r.h; y++) {
        uint16_t *row = canvas->pixels + y * canvas->width + r.x;
        int count = r.w;
        if ((uintptr_t)row & 2)
            *row++ = colour, count--;
        uint32_t *row32 = (uint32_t *)(void *)row;
        for (int i = 0; i < count / 2; i++)
            row32[i] = pair;
        if (count & 1)
            row[count - 1] = colour;
    }
}

void canvas_picture(Canvas *canvas, int x, int y, int w, int h, const uint16_t *pixels)
{
    Rect r = rect_cut(rect_make(x, y, w, h), canvas->clip);
    for (int row = 0; row < r.h; row++) {
        uint16_t *to = canvas->pixels + (r.y + row) * canvas->width + r.x;
        const uint16_t *from = pixels + (r.y - y + row) * w + (r.x - x);
        int count = r.w;
        /* 32 bits at a time where both sides allow it: exec's CopyMem, which libnix's memcpy calls,
           was several times slower for rows like these under the JIT (arl bench). */
        if (((uintptr_t)to ^ (uintptr_t)from) & 2) {
            for (int i = 0; i < count; i++)
                to[i] = from[i];
            continue;
        }
        if ((uintptr_t)to & 2)
            *to++ = *from++, count--;
        uint32_t *to32 = (uint32_t *)(void *)to;
        const uint32_t *from32 = (const uint32_t *)(const void *)from;
        for (int i = 0; i < count / 2; i++)
            to32[i] = from32[i];
        if (count & 1)
            to[count - 1] = from[count - 1];
    }
}

void canvas_mask(Canvas *canvas, const Font *font, uint8_t number, int x, int y, uint16_t colour, uint8_t mirror)
{
    const Glyph *glyph = &font->glyphs[number];
    Rect r = rect_cut(rect_make(x, y, glyph->width, glyph->height), canvas->clip);
    if (r.w == 0)
        return;
    /* Channels spread over 32 bits with room between them, so one multiplication blends all three. */
    uint32_t spread = (colour | (uint32_t)colour << 16) & 0x07E0F81Fu;
    const uint8_t *coverage = font->pixels + glyph->offset;
    int step = mirror & MIRROR_X ? -1 : 1;
    for (int row = r.y; row < r.y + r.h; row++) {
        int from_row = mirror & MIRROR_Y ? glyph->height - 1 - (row - y) : row - y;
        int from_x = mirror & MIRROR_X ? glyph->width - 1 - (r.x - x) : r.x - x;
        const uint8_t *from = coverage + from_row * glyph->width + from_x;
        uint16_t *to = canvas->pixels + row * canvas->width + r.x;
        for (int i = 0; i < r.w; i++, from += step, to++) {
            uint32_t alpha = *from;
            if (alpha == 0)
                continue;
            if (alpha == 255) {
                *to = colour;
                continue;
            }
            uint32_t under = (*to | (uint32_t)*to << 16) & 0x07E0F81Fu;
            uint32_t blended = ((((spread - under) * ((alpha + 4) >> 3)) >> 5) + under) & 0x07E0F81Fu;
            *to = (uint16_t)(blended | blended >> 16);
        }
    }
}

void canvas_round(Canvas *canvas, const Font *shapes, uint8_t corner, Rect r, uint16_t colour)
{
    int radius = shapes->glyphs[corner].height;
    if (radius * 2 > r.w || radius * 2 > r.h)
        radius = 0;
    canvas_fill(canvas, rect_make(r.x + radius, r.y, r.w - 2 * radius, radius), colour);
    canvas_fill(canvas, rect_make(r.x, r.y + radius, r.w, r.h - 2 * radius), colour);
    canvas_fill(canvas, rect_make(r.x + radius, r.y + r.h - radius, r.w - 2 * radius, radius), colour);
    if (radius == 0)
        return;
    int right = r.x + r.w - radius, bottom = r.y + r.h - radius;
    canvas_mask(canvas, shapes, corner, r.x, r.y, colour, 0);
    canvas_mask(canvas, shapes, corner, right, r.y, colour, MIRROR_X);
    canvas_mask(canvas, shapes, corner, r.x, bottom, colour, MIRROR_Y);
    canvas_mask(canvas, shapes, corner, right, bottom, colour, MIRROR_X | MIRROR_Y);
}

int canvas_text(Canvas *canvas, const Font *font, int x, int y, const char *text, uint32_t length, uint16_t colour)
{
    int baseline = y + font->ascent;
    if (y >= canvas->clip.y + canvas->clip.h || y + font->line <= canvas->clip.y)
        return x + (int)font_width(font, text, length);
    for (uint32_t i = 0; i < length; i++) {
        uint8_t code = (uint8_t)text[i];
        const Glyph *glyph = &font->glyphs[code];
        canvas_mask(canvas, font, code, x + glyph->left, baseline - glyph->top, colour, 0);
        x += glyph->advance;
    }
    return x;
}

int canvas_text_fit(Canvas *canvas, const Font *font, int x, int y, const char *text, int width, uint16_t colour)
{
    uint32_t length = (uint32_t)strlen(text);
    uint32_t fit = font_fit(font, text, length, width > 0 ? (uint32_t)width : 0);
    x = canvas_text(canvas, font, x, y, text, fit, colour);
    if (fit == length)
        return x;
    static const char ellipsis[] = {(char)FONT_ELLIPSIS};
    return canvas_text(canvas, font, x, y, ellipsis, 1, colour);
}

void canvas_darken(Canvas *canvas, Rect r, uint8_t level)
{
    /* What stays, in 32nds: 13 under a panel, 10 under a dialog (scrims of 60 % and 70 %, ux.md 1.1).
       One multiplication on the spread channels, rounded, so greys stay grey. */
    uint32_t keep = level == DARKEN_PANEL ? 13 : 10;
    r = rect_cut(r, canvas->clip);
    for (int y = r.y; y < r.y + r.h; y++) {
        uint16_t *p = canvas->pixels + y * canvas->width + r.x;
        for (int i = 0; i < r.w; i++) {
            uint32_t spread = (p[i] | (uint32_t)p[i] << 16) & 0x07E0F81Fu;
            spread = ((spread * keep + 0x02008010u) >> 5) & 0x07E0F81Fu;
            p[i] = (uint16_t)(spread | spread >> 16);
        }
    }
}
