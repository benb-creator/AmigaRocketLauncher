#include "check.h"

#include "host/display_memory.h"
#include "ui/look.h"

#include <string.h>

void test_display_picks_1280x720_in_16_bit_first(void)
{
    static const uint8_t depths[] = {16, 15, 24, 32};
    ScreenMode modes[] = {{1, 640, 400, 16}, {2, 1280, 720, 32}, {3, 1280, 720, 8}, {4, 1280, 720, 16}, {5, 1920, 1080, 16}};
    CHECK(display_pick_mode(modes, 5, depths, 4) == 3);
    CHECK(display_pick_mode(modes, 3, depths, 4) == 1);
    CHECK(display_pick_mode(modes, 1, depths, 4) == -1);
    static const uint8_t eight[] = {8};
    CHECK(display_pick_mode(modes, 5, eight, 1) == 2);
}

void test_display_converts_rows_to_each_format(void)
{
    uint16_t row[2] = {RGB565(255, 0, 0), RGB565(0, 0, 255)};
    uint8_t out[8];
    display_convert(PIXELS_RGB565, row, out, 1, NULL);
    CHECK(out[0] == 0xF8 && out[1] == 0x00);
    display_convert(PIXELS_RGB565PC, row, out, 1, NULL);
    CHECK(out[0] == 0x00 && out[1] == 0xF8);
    display_convert(PIXELS_BGR565PC, row, out, 1, NULL);
    CHECK(out[0] == 0x1F && out[1] == 0x00);
    display_convert(PIXELS_RGB555, row, out, 1, NULL);
    CHECK(out[0] == 0x7C && out[1] == 0x00);
    display_convert(PIXELS_RGB24, row, out, 2, NULL);
    CHECK(out[0] == 255 && out[1] == 0 && out[2] == 0 && out[5] == 255);
    display_convert(PIXELS_BGRA32, row, out, 2, NULL);
    CHECK(out[2] == 255 && out[4] == 255 && out[6] == 0);
    display_convert(PIXELS_ARGB32, row + 1, out, 1, NULL);
    CHECK(out[0] == 0 && out[3] == 255);
    CHECK(display_bytes(PIXELS_LUT8) == 1 && display_bytes(PIXELS_RGB555PC) == 2 && display_bytes(PIXELS_BGR24) == 3
        && display_bytes(PIXELS_ABGR32) == 4);
}

void test_display_8_bit_table_keeps_the_ui_colours(void)
{
    static uint8_t table[65536];
    uint32_t palette[256];
    display_make_table(table);
    display_palette(palette);
    CHECK(palette[table[COLOUR_BG]] == 0x111218);
    CHECK(palette[table[COLOUR_SURFACE]] == 0x1C1E28);
    CHECK(palette[table[RGB565(255, 255, 255)]] == 0xFFFFFF);
    CHECK(palette[table[RGB565(255, 0, 0)]] == 0xFF0000);
    /* Every pen is near the colour it stands for. */
    for (uint32_t p = 0; p < 65536; p += 97) {
        uint32_t colour = palette[table[p]];
        int dr = (int)(colour >> 16) - (int)((p >> 11) * 255 / 31);
        int dg = (int)(colour >> 8 & 255) - (int)((p >> 5 & 63) * 255 / 63);
        CHECK(dr > -30 && dr < 30 && dg > -30 && dg < 30);
    }
    uint16_t row[1] = {COLOUR_SURFACE_HI};
    uint8_t pen;
    display_convert(PIXELS_LUT8, row, &pen, 1, table);
    CHECK(pen == table[COLOUR_SURFACE_HI]);
}

static DisplayError refuse_open(Display *display, Log *log)
{
    (void)display, (void)log;
    return DISPLAY_NO_MODE;
}

static const DisplayKind refusing = {"refusing", refuse_open, NULL, NULL};

void test_display_opens_the_first_kind_that_can(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Log log;
    log_init(&log);
    Display display;
    const DisplayKind *kinds[] = {&refusing, &display_memory, NULL};
    CHECK(display_open(&display, &mem, kinds, &log) == DISPLAY_OK);
    CHECK(display.kind == &display_memory && display.width == 1280 && display.height == 720);
    CHECK(display.pixels[0] == COLOUR_BG && display.pixels[1280 * 720 - 1] == COLOUR_BG);
    log.text[log.used] = 0;
    CHECK(strstr(log.text, "refusing") != NULL && strstr(log.text, "memory") != NULL);
    Rect rects[2] = {rect_make(0, 0, 10, 10), rect_make(20, 20, 5, 4)};
    display_flush(&display, rects, 2);
    CHECK(display.flushed == 120);
    CHECK(display_memory_save(&display, test_path("display.ppm")));
    display_close(&display);
    CHECK(mem.used == 0);
    /* After a game: the same kind, its way of copying kept, not measured again. */
    display.copy = COPY_PIXEL_ARRAY;
    CHECK(display_reopen(&display, &mem, kinds, &log) == DISPLAY_OK);
    CHECK(display.kind == &display_memory && display.picked && display.copy == COPY_PIXEL_ARRAY);
    display_close(&display);

    const DisplayKind *none[] = {&refusing, NULL};
    CHECK(display_open(&display, &mem, none, &log) == DISPLAY_NO_MODE);
    CHECK(mem.used == 0);
    mem_init(&mem, 1000);
    CHECK(display_open(&display, &mem, kinds, &log) == DISPLAY_NO_MEMORY);
}
