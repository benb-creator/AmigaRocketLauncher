#include "ui/display.h"

#include "base/clock.h"
#include "ui/look.h"

#include <string.h>

/* display_open, with the way of copying copy kept when picked. */
static DisplayError display_start(Display *display, Mem *mem, const DisplayKind *const *kinds, Log *log, bool picked,
    uint8_t copy)
{
    /* The most telling error wins: memory, then a refused screen, then no mode, then no library. */
    static const uint8_t weight[] = {[DISPLAY_NO_LIBRARY] = 1, [DISPLAY_NO_MODE] = 2, [DISPLAY_NO_SCREEN] = 3,
        [DISPLAY_NO_MEMORY] = 4};
    memset(display, 0, sizeof *display);
    display->picked = picked;
    display->copy = copy;
    display->mem = mem;
    display->width = DISPLAY_WIDTH;
    display->height = DISPLAY_HEIGHT;
    display->pixels = mem_alloc(mem, (uint32_t)DISPLAY_WIDTH * DISPLAY_HEIGHT * 2);
    if (!display->pixels)
        return DISPLAY_NO_MEMORY;
    Canvas canvas;
    canvas_init(&canvas, display->pixels, DISPLAY_WIDTH, DISPLAY_HEIGHT);
    canvas_fill(&canvas, canvas.clip, COLOUR_BG);
    DisplayError worst = DISPLAY_NO_LIBRARY;
    for (; *kinds; kinds++) {
        display->kind = *kinds;
        DisplayError error = display->kind->open(display, log);
        if (error == DISPLAY_OK) {
            log_add(log, "screen: %s, mode 0x%08lx %ux%u, depth %u, %s, copied by %s", display->kind->name,
                (unsigned long)display->mode.id, display->mode.width, display->mode.height, display->mode.depth,
                display_format_name(display->format), display->copy == COPY_LOCK ? "lock" : "pixel array");
            return DISPLAY_OK;
        }
        static const char *const reasons[] = {"", "library missing", "no mode of 1280x720", "screen refused",
            "not enough memory"};
        log_add(log, "screen: %s: %s", display->kind->name, reasons[error]);
        if (weight[error] > weight[worst])
            worst = error;
    }
    mem_free(mem, display->pixels);
    display->pixels = NULL;
    return worst;
}

DisplayError display_open(Display *display, Mem *mem, const DisplayKind *const *kinds, Log *log)
{
    return display_start(display, mem, kinds, log, false, COPY_LOCK);
}

DisplayError display_reopen(Display *display, Mem *mem, const DisplayKind *const *kinds, Log *log)
{
    /* Measuring both ways again cost 1.5 s without the JIT (B06). */
    const DisplayKind *const last[] = {display->kind, NULL};
    if (display->kind && display_start(display, mem, last, log, true, display->copy) == DISPLAY_OK)
        return DISPLAY_OK;
    return display_start(display, mem, kinds, log, false, COPY_LOCK);
}

void display_flush(Display *display, const Rect *rects, uint32_t count)
{
    if (count == 0)
        return;
    display->kind->flush(display, rects, count);
    for (uint32_t i = 0; i < count; i++)
        display->flushed += (uint32_t)rects[i].w * rects[i].h;
}

void display_close(Display *display)
{
    if (!display->pixels)
        return;
    display->kind->close(display);
    mem_free(display->mem, display->pixels);
    display->pixels = NULL;
}

void display_pick_copy(Display *display)
{
    if (display->picked)
        return;
    /* A quarter of the screen each way: long enough to tell them apart, short enough for a start
       without the JIT (opening the screen after a game counts against 1 s, thea1200-frontend.md 1.5). */
    Rect band = rect_make(0, 0, display->width, display->height / 4);
    uint32_t times[2];
    for (uint8_t copy = COPY_LOCK; copy <= COPY_PIXEL_ARRAY; copy++) {
        display->copy = copy;
        uint32_t start = clock_ms();
        display->kind->flush(display, &band, 1);
        times[copy] = clock_ms() - start;
    }
    display->copy = times[COPY_PIXEL_ARRAY] < times[COPY_LOCK] ? COPY_PIXEL_ARRAY : COPY_LOCK;
}

int display_pick_mode(const ScreenMode *modes, uint32_t count, const uint8_t *depths, uint32_t depth_count)
{
    for (uint32_t d = 0; d < depth_count; d++)
        for (uint32_t i = 0; i < count; i++)
            if (modes[i].width == DISPLAY_WIDTH && modes[i].height == DISPLAY_HEIGHT && modes[i].depth == depths[d])
                return (int)i;
    return -1;
}

uint32_t display_bytes(PixelFormat format)
{
    return format == PIXELS_LUT8 ? 1 : format <= PIXELS_BGR555PC ? 2 : format <= PIXELS_BGR24 ? 3 : 4;
}

const char *display_format_name(PixelFormat format)
{
    static const char *const names[] = {"R5G6B5", "R5G6B5PC", "B5G6R5PC", "R5G5B5", "R5G5B5PC", "B5G5R5PC",
        "R8G8B8", "B8G8R8", "A8R8G8B8", "A8B8G8R8", "R8G8B8A8", "B8G8R8A8", "LUT8", "unknown"};
    return names[format];
}

void display_convert(PixelFormat format, const uint16_t *from, uint8_t *to, uint32_t count, const uint8_t *table)
{
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
    if (format == PIXELS_RGB565) {
        memcpy(to, from, count * 2);
        return;
    }
#endif
    for (uint32_t i = 0; i < count; i++) {
        uint32_t p = from[i];
        uint32_t r = p >> 11, g = p >> 5 & 63, b = p & 31, q;
        switch (format) {
        case PIXELS_RGB565:
            *to++ = (uint8_t)(p >> 8), *to++ = (uint8_t)p;
            break;
        case PIXELS_RGB565PC:
            *to++ = (uint8_t)p, *to++ = (uint8_t)(p >> 8);
            break;
        case PIXELS_BGR565PC:
            q = b << 11 | g << 5 | r;
            *to++ = (uint8_t)q, *to++ = (uint8_t)(q >> 8);
            break;
        case PIXELS_RGB555:
            q = r << 10 | (g >> 1) << 5 | b;
            *to++ = (uint8_t)(q >> 8), *to++ = (uint8_t)q;
            break;
        case PIXELS_RGB555PC:
            q = r << 10 | (g >> 1) << 5 | b;
            *to++ = (uint8_t)q, *to++ = (uint8_t)(q >> 8);
            break;
        case PIXELS_BGR555PC:
            q = b << 10 | (g >> 1) << 5 | r;
            *to++ = (uint8_t)q, *to++ = (uint8_t)(q >> 8);
            break;
        case PIXELS_LUT8:
            *to++ = table[p];
            break;
        default: {
            /* 8 bits per channel: the top bits repeated in the bottom, so white stays white. */
            uint8_t r8 = (uint8_t)(r << 3 | r >> 2), g8 = (uint8_t)(g << 2 | g >> 4), b8 = (uint8_t)(b << 3 | b >> 2);
            if (format == PIXELS_RGB24)
                *to++ = r8, *to++ = g8, *to++ = b8;
            else if (format == PIXELS_BGR24)
                *to++ = b8, *to++ = g8, *to++ = r8;
            else if (format == PIXELS_ARGB32)
                *to++ = 0, *to++ = r8, *to++ = g8, *to++ = b8;
            else if (format == PIXELS_ABGR32)
                *to++ = 0, *to++ = b8, *to++ = g8, *to++ = r8;
            else if (format == PIXELS_RGBA32)
                *to++ = r8, *to++ = g8, *to++ = b8, *to++ = 0;
            else
                *to++ = b8, *to++ = g8, *to++ = r8, *to++ = 0;
        }
        }
    }
}

/* The colours of the UI that an 8-bit screen shows exactly: bg, surface, surface-hi, line. */
static const uint32_t exact[4] = {0x111218, 0x1C1E28, 0x2A2D3A, 0x3A3E4E};

void display_palette(uint32_t colours[256])
{
    memcpy(colours, exact, sizeof exact);
    for (uint32_t r = 0; r < 6; r++)
        for (uint32_t g = 0; g < 7; g++)
            for (uint32_t b = 0; b < 6; b++)
                colours[4 + (r * 7 + g) * 6 + b] = (r * 255 / 5) << 16 | (g * 255 / 6) << 8 | b * 255 / 5;
}

void display_make_table(uint8_t *table)
{
    for (uint32_t p = 0; p < 65536; p++) {
        uint32_t r = p >> 11, g = p >> 5 & 63, b = p & 31;
        table[p] = (uint8_t)(4 + (((r * 5 + 15) / 31) * 7 + (g * 6 + 31) / 63) * 6 + (b * 5 + 15) / 31);
    }
    for (uint32_t i = 0; i < 4; i++)
        table[RGB565(exact[i] >> 16, exact[i] >> 8 & 255, exact[i] & 255)] = (uint8_t)i;
}
