#include "sys/display.h"

#include <graphics/view.h>
#include <intuition/screens.h>
#include <proto/graphics.h>

enum { BAND = 32768 }; /* bytes of converted rows per WriteChunkyPixels */

static DisplayError chunky8_open(Display *display, Log *log)
{
    static const uint8_t depths[] = {8};
    DisplayError error = amiga_screen_open(display, depths, sizeof depths);
    if (error != DISPLAY_OK)
        return error;
    display->table = mem_alloc(display->mem, 65536);
    display->line = mem_alloc(display->mem, BAND);
    if (!display->table || !display->line) {
        mem_free(display->mem, display->table);
        mem_free(display->mem, display->line);
        amiga_screen_close(display);
        return DISPLAY_NO_MEMORY;
    }
    display_make_table(display->table);
    /* LoadRGB32: count and first pen, then 32-bit left-justified red, green, blue per pen, then 0. */
    uint32_t colours[256];
    ULONG table[1 + 3 * 256 + 1];
    display_palette(colours);
    table[0] = 256ul << 16;
    for (uint32_t i = 0; i < 256; i++) {
        table[1 + 3 * i] = (colours[i] >> 16) * 0x01010101ul;
        table[2 + 3 * i] = (colours[i] >> 8 & 255) * 0x01010101ul;
        table[3 + 3 * i] = (colours[i] & 255) * 0x01010101ul;
    }
    table[1 + 3 * 256] = 0;
    LoadRGB32(&((struct Screen *)display->screen)->ViewPort, table);
    display->format = PIXELS_LUT8;
    display->copy = COPY_PIXEL_ARRAY;
    (void)log;
    return DISPLAY_OK;
}

static void chunky8_flush(Display *display, const Rect *rects, uint32_t count)
{
    struct RastPort *port = &((struct Screen *)display->screen)->RastPort;
    for (uint32_t i = 0; i < count; i++) {
        int rows = BAND / rects[i].w;
        for (int y = rects[i].y; y < rects[i].y + rects[i].h; y += rows) {
            int band = rects[i].y + rects[i].h - y < rows ? rects[i].y + rects[i].h - y : rows;
            for (int row = 0; row < band; row++)
                display_convert(PIXELS_LUT8, display->pixels + (y + row) * display->width + rects[i].x,
                    display->line + row * rects[i].w, rects[i].w, display->table);
            WriteChunkyPixels(port, rects[i].x, y, rects[i].x + rects[i].w - 1, y + band - 1, display->line, rects[i].w);
        }
    }
}

static void chunky8_close(Display *display)
{
    amiga_screen_close(display);
    mem_free(display->mem, display->table);
    mem_free(display->mem, display->line);
    display->table = display->line = NULL;
}

const DisplayKind display_chunky8 = {"chunky8", chunky8_open, chunky8_flush, chunky8_close};
