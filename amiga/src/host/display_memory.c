#include "host/display_memory.h"

#include <stdio.h>

static DisplayError memory_open(Display *display, Log *log)
{
    (void)log;
    display->mode = (ScreenMode){0, DISPLAY_WIDTH, DISPLAY_HEIGHT, 16};
    display->format = PIXELS_RGB565;
    return DISPLAY_OK;
}

static void memory_flush(Display *display, const Rect *rects, uint32_t count)
{
    (void)display, (void)rects, (void)count;
}

static void memory_close(Display *display)
{
    (void)display;
}

const DisplayKind display_memory = {"memory", memory_open, memory_flush, memory_close};

bool display_memory_save(const Display *display, const char *path)
{
    FILE *file = fopen(path, "wb");
    if (!file)
        return false;
    fprintf(file, "P6\n%u %u\n255\n", display->width, display->height);
    for (uint32_t i = 0; i < (uint32_t)display->width * display->height; i++) {
        uint32_t p = display->pixels[i], r = p >> 11, g = p >> 5 & 63, b = p & 31;
        uint8_t rgb[3] = {(uint8_t)(r << 3 | r >> 2), (uint8_t)(g << 2 | g >> 4), (uint8_t)(b << 3 | b >> 2)};
        fwrite(rgb, 3, 1, file);
    }
    return fclose(file) == 0;
}
