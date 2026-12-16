/* The back buffer as something to draw into (thea1200-frontend.md 5.4): fills, pictures, coverage
   masks in a colour, text, darkening; all clipped. It keeps the list of rectangles that changed. */
#ifndef ARL_UI_CANVAS_H
#define ARL_UI_CANVAS_H

#include "ui/font.h"

typedef struct {
    int16_t x, y, w, h;
} Rect;

static inline Rect rect_make(int x, int y, int w, int h)
{
    Rect r = {(int16_t)x, (int16_t)y, (int16_t)w, (int16_t)h};
    return r;
}

static inline bool rect_contains(Rect r, int x, int y)
{
    return x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h;
}

static inline bool rect_overlaps(Rect a, Rect b)
{
    return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/* The part of a inside b; empty (w or h 0) when they don't overlap. */
Rect rect_cut(Rect a, Rect b);

/* Mirroring of a mask: quarter circles are stored as the top left corner. */
enum { MIRROR_X = 1, MIRROR_Y = 2 };

/* Darkening under an overlay: what stays of the page (ux.md 1.1 scrim). */
enum { DARKEN_PANEL = 1, DARKEN_DIALOG = 2 };

/* RGB565 from 8-bit channels. */
#define RGB565(r, g, b) ((uint16_t)(((r) >> 3) << 11 | ((g) >> 2) << 5 | (b) >> 3))

enum { CANVAS_CHANGES = 16 };

typedef struct {
    uint16_t *pixels; /* width × height, RGB565 in the processor's byte order */
    uint16_t width, height;
    Rect clip;
    Rect changes[CANVAS_CHANGES];
    uint8_t change_count;
} Canvas;

void canvas_init(Canvas *canvas, uint16_t *pixels, uint16_t width, uint16_t height);
/* Marks r to be drawn again and copied to the screen. Overlapping rectangles are joined; when the
   list is full the new one joins the one it grows least. */
void canvas_change(Canvas *canvas, Rect r);
void canvas_change_all(Canvas *canvas);
void canvas_set_clip(Canvas *canvas, Rect clip);
void canvas_fill(Canvas *canvas, Rect r, uint16_t colour);
/* A picture of w × h pixels in the processor's byte order. */
void canvas_picture(Canvas *canvas, int x, int y, int w, int h, const uint16_t *pixels);
/* A glyph of font as a coverage mask in colour, its top left corner at x, y. */
void canvas_mask(Canvas *canvas, const Font *font, uint8_t number, int x, int y, uint16_t colour, uint8_t mirror);
/* r with rounded corners: the quarter circle number of shapes in each corner (stick-catalog.md 7). */
void canvas_round(Canvas *canvas, const Font *shapes, uint8_t corner, Rect r, uint16_t colour);
/* length bytes of text, the line's top at y; returns the pen position after it. */
int canvas_text(Canvas *canvas, const Font *font, int x, int y, const char *text, uint32_t length, uint16_t colour);
/* text cut with "..." to fit width. */
int canvas_text_fit(Canvas *canvas, const Font *font, int x, int y, const char *text, int width, uint16_t colour);
void canvas_darken(Canvas *canvas, Rect r, uint8_t level);

#endif
