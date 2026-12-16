/* ARLF files of ARL/ui/ (stick-catalog.md 7): fonts, icons and shapes as coverage pictures,
   indexed by a byte. Texts are ISO-8859-1 with four codes of Windows-1252 (133 "...", 139, 150, 155). */
#ifndef ARL_UI_FONT_H
#define ARL_UI_FONT_H

#include "base/mem.h"

enum { FONT_ELLIPSIS = 133 };

/* One picture; nothing to draw when height is 0. */
typedef struct {
    uint32_t offset; /* of its coverage in Font.pixels, checked against the file */
    uint16_t width, height;
    int8_t left, top; /* from the pen to its left edge; from the baseline up to its top edge */
    uint16_t advance;
} Glyph;

typedef struct {
    Mem *mem;
    uint8_t *data; /* the whole file */
    const uint8_t *pixels;
    uint16_t line, ascent;
    Glyph glyphs[256];
} Font;

typedef enum {
    FONT_OK,
    FONT_MISSING,
    FONT_DAMAGED,
    FONT_NO_MEMORY,
} FontError;

/* A line of wrapped text: bytes of the text, and whether "..." follows because text was left out. */
typedef struct {
    uint32_t start, length;
    bool cut;
} TextLine;

FontError font_open(Font *font, Mem *mem, const char *path);
void font_close(Font *font);
/* Width of length bytes of text in pixels. */
uint32_t font_width(const Font *font, const char *text, uint32_t length);
/* How many bytes of text fit into width; when not all do, as many as fit with "..." after them. */
uint32_t font_fit(const Font *font, const char *text, uint32_t length, uint32_t width);
/* Breaks text into at most max lines of width at spaces and line feeds; returns the number of
   lines. The last line is cut with "..." when text is left over. */
uint32_t font_wrap(const Font *font, const char *text, uint32_t width, TextLine *lines, uint32_t max);

/* The files of ARL/ui/ (stick-catalog.md 7). */
typedef struct {
    Font title_xl, title, body, label, meta, icons24, icons19, shapes;
} Fonts;

/* Opens all files from folder; on failure none stays open. */
FontError fonts_open(Fonts *fonts, Mem *mem, const char *folder);
void fonts_close(Fonts *fonts);

#endif
