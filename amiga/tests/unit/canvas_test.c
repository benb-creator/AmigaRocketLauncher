#include "check.h"

#include "ui/look.h"

#include <stdlib.h>
#include <string.h>

static uint16_t pixels[64 * 32];

static Canvas make_canvas(void)
{
    Canvas canvas;
    canvas_init(&canvas, pixels, 64, 32);
    canvas_fill(&canvas, canvas.clip, COLOUR_BG);
    return canvas;
}

void test_canvas_fills_within_the_clip(void)
{
    Canvas canvas = make_canvas();
    canvas_set_clip(&canvas, rect_make(10, 10, 20, 5));
    canvas_fill(&canvas, rect_make(0, 0, 64, 32), COLOUR_TEXT);
    CHECK(pixels[10 * 64 + 10] == COLOUR_TEXT && pixels[14 * 64 + 29] == COLOUR_TEXT);
    CHECK(pixels[9 * 64 + 10] == COLOUR_BG && pixels[10 * 64 + 30] == COLOUR_BG && pixels[15 * 64 + 10] == COLOUR_BG);
    /* Outside the buffer nothing is drawn. */
    canvas_set_clip(&canvas, rect_make(-100, -100, 1000, 1000));
    canvas_fill(&canvas, rect_make(60, 30, 100, 100), COLOUR_ACCENT);
    CHECK(pixels[31 * 64 + 63] == COLOUR_ACCENT && pixels[29 * 64 + 63] == COLOUR_BG);
    uint16_t picture[4] = {1, 2, 3, 4};
    canvas_picture(&canvas, -1, -1, 2, 2, picture);
    CHECK(pixels[0] == 4);
}

void test_canvas_joins_changed_rectangles(void)
{
    Canvas canvas = make_canvas();
    canvas_change(&canvas, rect_make(0, 0, 10, 10));
    canvas_change(&canvas, rect_make(5, 5, 10, 10));
    CHECK(canvas.change_count == 1 && canvas.changes[0].w == 15 && canvas.changes[0].h == 15);
    canvas_change(&canvas, rect_make(40, 20, 4, 4));
    canvas_change(&canvas, rect_make(100, 100, 4, 4));
    CHECK(canvas.change_count == 2);
    for (int i = 0; i < 40; i++)
        canvas_change(&canvas, rect_make(i % 8 * 8, i / 8 * 6, 3, 3));
    CHECK(canvas.change_count <= CANVAS_CHANGES);
    /* Every changed pixel is still in some rectangle. */
    bool covered = false;
    for (int i = 0; i < canvas.change_count; i++)
        covered |= rect_contains(canvas.changes[i], 7 * 8 + 1, 4 * 6 + 1);
    CHECK(covered);
    canvas_change_all(&canvas);
    CHECK(canvas.change_count == 1 && canvas.changes[0].w == 64);
}

void test_canvas_blends_masks_like_exact_arithmetic(void)
{
    /* A glyph with all coverage values, drawn over random colours. */
    static uint8_t data[16 + 256 * 12 + 256];
    Font font = {.pixels = data};
    font.glyphs[1] = (Glyph){0, 64, 4, 0, 0, 64};
    for (int i = 0; i < 256; i++)
        data[i] = (uint8_t)i;
    srand(7);
    for (int round = 0; round < 20; round++) {
        Canvas canvas = make_canvas();
        for (int i = 0; i < 64 * 4; i++)
            pixels[i] = (uint16_t)rand();
        uint16_t before[64 * 4], colour = (uint16_t)rand();
        memcpy(before, pixels, sizeof before);
        canvas_mask(&canvas, &font, 1, 0, 0, colour, 0);
        for (int i = 0; i < 64 * 4; i++) {
            int shifts[3] = {11, 5, 0}, masks[3] = {31, 63, 31};
            for (int c = 0; c < 3; c++) {
                int under = before[i] >> shifts[c] & masks[c], over = colour >> shifts[c] & masks[c];
                int exact = under + (over - under) * i / 255, got = pixels[i] >> shifts[c] & masks[c];
                CHECK(abs(got - exact) <= 1 + masks[c] / 31);
            }
        }
    }
}

void test_canvas_mirrors_masks_and_rounds_corners(void)
{
    static uint8_t data[16];
    Font shapes = {.pixels = data};
    /* A quarter circle 2×2: only the inner corner is covered. */
    data[3] = 255;
    shapes.glyphs[SHAPE_ROUND_8] = (Glyph){0, 2, 2, 0, 0, 2};
    Canvas canvas = make_canvas();
    canvas_round(&canvas, &shapes, SHAPE_ROUND_8, rect_make(4, 4, 10, 6), COLOUR_TEXT);
    CHECK(pixels[4 * 64 + 4] == COLOUR_BG && pixels[4 * 64 + 13] == COLOUR_BG);
    CHECK(pixels[9 * 64 + 4] == COLOUR_BG && pixels[9 * 64 + 13] == COLOUR_BG);
    CHECK(pixels[5 * 64 + 5] == COLOUR_TEXT && pixels[8 * 64 + 12] == COLOUR_TEXT);
    CHECK(pixels[4 * 64 + 6] == COLOUR_TEXT && pixels[7 * 64 + 4] == COLOUR_TEXT);
    CHECK(pixels[3 * 64 + 6] == COLOUR_BG && pixels[10 * 64 + 6] == COLOUR_BG && pixels[7 * 64 + 14] == COLOUR_BG);
}

void test_canvas_darkens_under_overlays(void)
{
    Canvas canvas = make_canvas();
    canvas_fill(&canvas, canvas.clip, RGB565(255, 255, 255));
    canvas_darken(&canvas, rect_make(0, 0, 32, 32), DARKEN_PANEL);
    canvas_darken(&canvas, rect_make(32, 0, 32, 32), DARKEN_DIALOG);
    uint16_t panel = pixels[0], dialog = pixels[63];
    CHECK((panel >> 11) == 13 && (panel >> 5 & 63) == 26 && (panel & 31) == 13);
    CHECK((dialog >> 11) == 10 && (dialog >> 5 & 63) == 20 && (dialog & 31) == 10);
    /* A grey stays grey. */
    canvas_fill(&canvas, canvas.clip, COLOUR_SURFACE_HI);
    canvas_darken(&canvas, rect_make(0, 0, 64, 32), DARKEN_PANEL);
    int red = pixels[0] >> 11, green = pixels[0] >> 5 & 63, blue = pixels[0] & 31;
    CHECK(abs(green - 2 * red) <= 1 && blue >= red);
}

void test_canvas_draws_text_and_cuts_it(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    Font font;
    CHECK(font_open(&font, &mem, "tests/fixtures/ui/meta.fnt") == FONT_OK);
    static uint16_t big[400 * 40];
    Canvas canvas;
    canvas_init(&canvas, big, 400, 40);
    canvas_fill(&canvas, canvas.clip, COLOUR_BG);
    int end = canvas_text(&canvas, &font, 0, 0, "Agony", 5, COLOUR_TEXT);
    CHECK(end == (int)font_width(&font, "Agony", 5));
    int lit = 0;
    for (int i = 0; i < 400 * 40; i++)
        lit += big[i] != COLOUR_BG;
    CHECK(lit > 30);
    canvas_fill(&canvas, canvas.clip, COLOUR_BG);
    end = canvas_text_fit(&canvas, &font, 0, 0, "A title much too long for this narrow place", 80, COLOUR_TEXT);
    CHECK(end <= 80 && end > 40);
    for (int y = 0; y < 40; y++)
        CHECK(big[y * 400 + 90] == COLOUR_BG);
    font_close(&font);
    CHECK(mem.used == 0);
}
