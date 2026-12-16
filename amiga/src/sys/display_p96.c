#include "sys/display.h"

#include <intuition/screens.h>
#include <libraries/Picasso96.h>
#include <proto/Picasso96.h>

static DisplayError p96_open(Display *display, Log *log)
{
    static const uint8_t depths[] = {16, 15, 24, 32};
    if (!P96Base)
        return DISPLAY_NO_LIBRARY;
    DisplayError error = amiga_screen_open(display, depths, sizeof depths);
    if (error != DISPLAY_OK)
        return error;
    struct BitMap *bitmap = ((struct Screen *)display->screen)->RastPort.BitMap;
    if (!p96GetBitMapAttr(bitmap, P96BMA_ISP96)) {
        amiga_screen_close(display);
        return DISPLAY_NO_MODE;
    }
    static const struct {
        RGBFTYPE p96;
        PixelFormat format;
    } formats[] = {{RGBFB_R5G6B5, PIXELS_RGB565}, {RGBFB_R5G6B5PC, PIXELS_RGB565PC},
        {RGBFB_B5G6R5PC, PIXELS_BGR565PC}, {RGBFB_R5G5B5, PIXELS_RGB555}, {RGBFB_R5G5B5PC, PIXELS_RGB555PC},
        {RGBFB_B5G5R5PC, PIXELS_BGR555PC}, {RGBFB_R8G8B8, PIXELS_RGB24}, {RGBFB_B8G8R8, PIXELS_BGR24},
        {RGBFB_A8R8G8B8, PIXELS_ARGB32}, {RGBFB_A8B8G8R8, PIXELS_ABGR32}, {RGBFB_R8G8B8A8, PIXELS_RGBA32},
        {RGBFB_B8G8R8A8, PIXELS_BGRA32}};
    ULONG rgb = p96GetBitMapAttr(bitmap, P96BMA_RGBFORMAT);
    display->format = PIXELS_UNKNOWN;
    for (uint32_t i = 0; i < sizeof formats / sizeof formats[0]; i++)
        if (formats[i].p96 == rgb)
            display->format = formats[i].format;
    log_add(log, "Picasso96API %u.%u, board memory %s", P96Base->lib_Version, P96Base->lib_Revision,
        p96GetBitMapAttr(bitmap, P96BMA_ISONBOARD) ? "on board" : "in RAM");
    if (display->format == PIXELS_UNKNOWN)
        display->copy = COPY_PIXEL_ARRAY;
    else
        display_pick_copy(display);
    return DISPLAY_OK;
}

static void p96_flush(Display *display, const Rect *rects, uint32_t count)
{
    struct Screen *screen = display->screen;
    struct BitMap *bitmap = screen->RastPort.BitMap;
    struct RenderInfo info;
    LONG lock = display->copy == COPY_LOCK ? p96LockBitMap(bitmap, (UBYTE *)&info, sizeof info) : 0;
    if (!lock) {
        struct RenderInfo from = {display->pixels, (WORD)(display->width * 2), 0, RGBFB_R5G6B5};
        for (uint32_t i = 0; i < count; i++)
            p96WritePixelArray(&from, rects[i].x, rects[i].y, &screen->RastPort, rects[i].x, rects[i].y, rects[i].w,
                rects[i].h);
        return;
    }
    uint32_t bytes = display_bytes(display->format);
    for (uint32_t i = 0; i < count; i++)
        for (int y = rects[i].y; y < rects[i].y + rects[i].h; y++)
            display_convert(display->format, display->pixels + y * display->width + rects[i].x,
                (uint8_t *)info.Memory + y * info.BytesPerRow + rects[i].x * bytes, rects[i].w, NULL);
    p96UnlockBitMap(bitmap, lock);
}

static void p96_close(Display *display)
{
    amiga_screen_close(display);
}

const DisplayKind display_p96 = {"p96", p96_open, p96_flush, p96_close};
