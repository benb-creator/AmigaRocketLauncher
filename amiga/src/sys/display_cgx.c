#include "sys/display.h"

#include <cybergraphx/cybergraphics.h>
#include <exec/libraries.h>
#include <intuition/screens.h>
#include <proto/cybergraphics.h>

static DisplayError cgx_open(Display *display, Log *log)
{
    static const uint8_t depths[] = {16, 15, 24, 32};
    if (!CyberGfxBase)
        return DISPLAY_NO_LIBRARY;
    DisplayError error = amiga_screen_open(display, depths, sizeof depths);
    if (error != DISPLAY_OK)
        return error;
    struct BitMap *bitmap = ((struct Screen *)display->screen)->RastPort.BitMap;
    if (!GetCyberMapAttr(bitmap, CYBRMATTR_ISCYBERGFX)) {
        amiga_screen_close(display);
        return DISPLAY_NO_MODE;
    }
    /* By PIXFMT_ number; BGR16 and BGR15 (big-endian) are not known here. */
    static const PixelFormat formats[] = {PIXELS_LUT8, PIXELS_RGB555, PIXELS_UNKNOWN, PIXELS_RGB555PC,
        PIXELS_BGR555PC, PIXELS_RGB565, PIXELS_UNKNOWN, PIXELS_RGB565PC, PIXELS_BGR565PC, PIXELS_RGB24, PIXELS_BGR24,
        PIXELS_ARGB32, PIXELS_BGRA32, PIXELS_RGBA32};
    ULONG format = GetCyberMapAttr(bitmap, CYBRMATTR_PIXFMT);
    display->format = format < sizeof formats / sizeof formats[0] ? formats[format] : PIXELS_UNKNOWN;
    /* The other way: rows as 24-bit RGB through WritePixelArray. */
    display->line = mem_alloc(display->mem, display->width * 3);
    if (!display->line) {
        amiga_screen_close(display);
        return DISPLAY_NO_MEMORY;
    }
    log_add(log, "cybergraphics %u.%u", CyberGfxBase->lib_Version, CyberGfxBase->lib_Revision);
    if (display->format == PIXELS_UNKNOWN || display->format == PIXELS_LUT8)
        display->copy = COPY_PIXEL_ARRAY;
    else
        display_pick_copy(display);
    return DISPLAY_OK;
}

static void cgx_flush(Display *display, const Rect *rects, uint32_t count)
{
    struct Screen *screen = display->screen;
    APTR base = NULL;
    ULONG row_bytes = 0;
    APTR lock = display->copy == COPY_LOCK ? LockBitMapTags(screen->RastPort.BitMap, LBMI_BASEADDRESS, (ULONG)&base,
        LBMI_BYTESPERROW, (ULONG)&row_bytes, TAG_DONE) : NULL;
    uint32_t bytes = display_bytes(display->format);
    for (uint32_t i = 0; i < count; i++)
        for (int y = rects[i].y; y < rects[i].y + rects[i].h; y++) {
            const uint16_t *from = display->pixels + y * display->width + rects[i].x;
            if (lock) {
                display_convert(display->format, from, (uint8_t *)base + y * row_bytes + rects[i].x * bytes,
                    rects[i].w, NULL);
                continue;
            }
            display_convert(PIXELS_RGB24, from, display->line, rects[i].w, NULL);
            WritePixelArray(display->line, 0, 0, (UWORD)(rects[i].w * 3), &screen->RastPort, rects[i].x, y,
                rects[i].w, 1, RECTFMT_RGB);
        }
    if (lock)
        UnLockBitMap(lock);
}

static void cgx_close(Display *display)
{
    amiga_screen_close(display);
    mem_free(display->mem, display->line);
    display->line = NULL;
}

const DisplayKind display_cgx = {"cgx", cgx_open, cgx_flush, cgx_close};
