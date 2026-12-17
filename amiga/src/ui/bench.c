#include "ui/bench.h"

#include "base/be.h"
#include "base/clock.h"
#include "base/file.h"
#include "ui/look.h"

#include <string.h>

/* The grid of thea1200-frontend.md 1.2: tiles 144×180, 7 columns from x 64, pitch 168 and 209. */
enum { TILE_W = 144, TILE_H = 180, GRID_Y = 196, PITCH_X = 168, PITCH_Y = 209 };

typedef struct {
    Log log;
    FILE *out;
    uint32_t printed; /* bytes of the log printed to out */
    Canvas canvas;
    Display display;
    Fonts fonts;
    uint16_t *tile;
} Bench;

/* Prints the lines of the log added since the last call. */
static void bench_print(Bench *bench)
{
    fwrite(bench->log.text + bench->printed, 1, bench->log.used - bench->printed, bench->out);
    fflush(bench->out);
    bench->printed = bench->log.used;
}

/* One line "what: 12.3 ms" for times runs that took ms together. */
static void bench_report(Bench *bench, const char *what, uint32_t ms, uint32_t times)
{
    uint32_t tenths = ms * 10 / times;
    log_add(&bench->log, "bench: %s: %lu.%lu ms", what, (unsigned long)(tenths / 10), (unsigned long)(tenths % 10));
    bench_print(bench);
}

/* A tile as the Library shows it, with glow and ring when focused (thea1200-frontend.md 1.3). */
static void bench_tile(Bench *bench, int x, int y, bool focused)
{
    Canvas *canvas = &bench->canvas;
    if (focused)
        canvas_mask(canvas, &bench->fonts.shapes, SHAPE_GLOW, x - 32, y - 32, COLOUR_ACCENT, 0);
    canvas_picture(canvas, x, y, TILE_W, TILE_H, bench->tile);
    if (focused)
        canvas_mask(canvas, &bench->fonts.shapes, SHAPE_RING, x - 6, y - 6, COLOUR_TEXT, 0);
}

static void bench_marquee(Bench *bench)
{
    Canvas *canvas = &bench->canvas;
    canvas_fill(canvas, rect_make(MARGIN_X, 119, 1152, 62), COLOUR_BG);
    canvas_text(canvas, &bench->fonts.title, MARGIN_X, 119, "Cannon Fodder", 13, COLOUR_TEXT);
    const char *facts = "1993 \xB7 Strategy \x9B War \xB7 Virgin Games";
    canvas_text(canvas, &bench->fonts.meta, MARGIN_X, 158, facts, (uint32_t)strlen(facts), COLOUR_TEXT_DIM);
}

/* The grid area with 21 tiles, the fourth focused, or plates in surface-hi. */
static void bench_grid(Bench *bench, bool plates)
{
    Canvas *canvas = &bench->canvas;
    canvas_fill(canvas, rect_make(0, GRID_Y - 32, DISPLAY_WIDTH, 660 - GRID_Y + 32), COLOUR_BG);
    for (int i = 0; i < 21; i++) {
        int x = MARGIN_X + i % 7 * PITCH_X, y = GRID_Y + i / 7 * PITCH_Y;
        if (plates)
            canvas_round(canvas, &bench->fonts.shapes, SHAPE_ROUND_8, rect_make(x, y, TILE_W, TILE_H), COLOUR_SURFACE_HI);
        else
            bench_tile(bench, x, y, i == 3);
    }
}

static void bench_measure(Bench *bench, File *tiles, uint32_t slots)
{
    Canvas *canvas = &bench->canvas;
    Display *display = &bench->display;
    Rect all = rect_make(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT);
    uint32_t start;
    if (slots) {
        start = clock_ms();
        for (uint32_t i = 0; i < 10; i++)
            file_read(tiles, (i * 7 % slots) * (uint32_t)TILE_W * TILE_H * 2, canvas->pixels, TILE_W * TILE_H * 2);
        bench_report(bench, "read a tile of tiles.dat (target 5 ms)", clock_ms() - start, 10);
    }
    start = clock_ms();
    for (int i = 0; i < 10; i++)
        canvas_fill(canvas, all, COLOUR_BG);
    bench_report(bench, "fill 1280x720", clock_ms() - start, 10);
    start = clock_ms();
    for (int i = 0; i < 10; i++)
        for (int t = 0; t < 21; t++)
            canvas_picture(canvas, MARGIN_X + t % 7 * PITCH_X, GRID_Y + t / 7 * PITCH_Y, TILE_W, TILE_H, bench->tile);
    bench_report(bench, "blit 21 tiles of 144x180", clock_ms() - start, 10);
    static const char line[] = "The quick brown fox jumps over the lazy dog: B\xF6rje's Quest, 1992 \xB7 Psygnosis \x85";
    start = clock_ms();
    for (int i = 0; i < 10; i++)
        canvas_text(canvas, &bench->fonts.label, MARGIN_X, 300, line, sizeof line - 1, COLOUR_TEXT);
    bench_report(bench, "text, 80 glyphs of label.fnt", clock_ms() - start, 10);
    start = clock_ms();
    for (int i = 0; i < 10; i++)
        canvas_text(canvas, &bench->fonts.title_xl, MARGIN_X, 300, line, 40, COLOUR_TEXT);
    bench_report(bench, "text, 40 glyphs of title-xl.fnt", clock_ms() - start, 10);
    start = clock_ms();
    for (int i = 0; i < 10; i++)
        bench_tile(bench, 400, 300, true);
    bench_report(bench, "tile with glow and ring", clock_ms() - start, 10);
    start = clock_ms();
    for (int i = 0; i < 5; i++)
        canvas_darken(canvas, all, DARKEN_PANEL);
    bench_report(bench, "darken 1280x720", clock_ms() - start, 5);

    /* Copying to the screen, each way the backend has. */
    Rect glow = rect_make(MARGIN_X + 3 * PITCH_X - 32, GRID_Y - 32, 208, 244), marquee = rect_make(MARGIN_X, 119, 1152, 62);
    uint8_t chosen = display->copy;
    for (uint8_t copy = COPY_LOCK; copy <= COPY_PIXEL_ARRAY; copy++) {
        if (display->format == PIXELS_LUT8 || !display->screen) {
            if (copy == COPY_PIXEL_ARRAY)
                break;
        } else
            display->copy = copy;
        char what[64];
        const char *way = display->format == PIXELS_LUT8 || !display->screen ? "" : copy == COPY_LOCK ? ", lock" : ", pixel array";
        start = clock_ms();
        for (int i = 0; i < 5; i++)
            display_flush(display, &all, 1);
        snprintf(what, sizeof what, "copy 1280x720 to the screen%s", way);
        bench_report(bench, what, clock_ms() - start, 5);
        start = clock_ms();
        for (int i = 0; i < 20; i++)
            display_flush(display, &glow, 1);
        snprintf(what, sizeof what, "copy a focused tile, 208x244%s", way);
        bench_report(bench, what, clock_ms() - start, 20);
        start = clock_ms();
        for (int i = 0; i < 20; i++)
            display_flush(display, &marquee, 1);
        snprintf(what, sizeof what, "copy the marquee, 1152x62%s", way);
        bench_report(bench, what, clock_ms() - start, 20);
    }
    display->copy = chosen;

    /* What the targets of thea1200-frontend.md 1.5 are made of. */
    start = clock_ms();
    for (int i = 0; i < 10; i++) {
        Rect from = rect_make(glow.x - PITCH_X, glow.y, glow.w, glow.h), both[3] = {from, glow, marquee};
        canvas_fill(canvas, from, COLOUR_BG);
        bench_tile(bench, MARGIN_X + 2 * PITCH_X, GRID_Y, false);
        canvas_fill(canvas, glow, COLOUR_BG);
        bench_tile(bench, MARGIN_X + 3 * PITCH_X, GRID_Y, true);
        bench_marquee(bench);
        display_flush(display, both, 3);
    }
    bench_report(bench, "focus moves in a row: two tiles, marquee, copied (target 20 ms)", clock_ms() - start, 10);
    Rect grid = rect_make(0, GRID_Y - 32, DISPLAY_WIDTH, 660 - GRID_Y + 32);
    start = clock_ms();
    for (int i = 0; i < 5; i++) {
        bench_grid(bench, false);
        display_flush(display, &grid, 1);
    }
    bench_report(bench, "row scroll as a cut: 21 tiles, copied (target 60 ms)", clock_ms() - start, 5);
    start = clock_ms();
    for (int i = 0; i < 5; i++) {
        canvas_fill(canvas, all, COLOUR_BG);
        bench_marquee(bench);
        bench_grid(bench, true);
        display_flush(display, &all, 1);
    }
    bench_report(bench, "new page with plates, copied (target 100 ms)", clock_ms() - start, 5);
}

/* What the backend shows of colours, pictures, fonts, icons and shapes. */
static void bench_page(Bench *bench)
{
    Canvas *canvas = &bench->canvas;
    const Fonts *fonts = &bench->fonts;
    canvas_fill(canvas, rect_make(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT), COLOUR_BG);
    char line[128];
    snprintf(line, sizeof line, "Test page: %s, mode 0x%08lx, depth %u, %s", bench->display.kind->name,
        (unsigned long)bench->display.mode.id, bench->display.mode.depth, display_format_name(bench->display.format));
    canvas_text(canvas, &fonts->title, MARGIN_X, MARGIN_Y, line, (uint32_t)strlen(line), COLOUR_TEXT);
    static const uint16_t colours[] = {COLOUR_SURFACE, COLOUR_SURFACE_HI, COLOUR_LINE, COLOUR_TEXT, COLOUR_TEXT_DIM,
        COLOUR_TEXT_FAINT, COLOUR_ACCENT, COLOUR_OK, COLOUR_ERROR};
    for (int i = 0; i < 9; i++)
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, rect_make(MARGIN_X + i * 96, 90, 80, 43), colours[i]);
    /* A ramp of each channel and of grey: banding shows the depth. */
    for (int x = 0; x < 1152; x++) {
        int level = x * 256 / 1152;
        uint16_t ramp[4] = {RGB565(level, 0, 0), RGB565(0, level, 0), RGB565(0, 0, level), RGB565(level, level, level)};
        for (int i = 0; i < 4; i++)
            canvas_fill(canvas, rect_make(MARGIN_X + x, 145 + i * 12, 1, 12), ramp[i]);
    }
    for (int i = 0; i < 3; i++)
        bench_tile(bench, MARGIN_X + 32 + i * PITCH_X, 240, i == 1);
    int y = 220;
    static const char *const samples[] = {"Title XL: B\xF6rje's Quest", "Title: Cannon Fodder \x85",
        "Body: Descriptions \x96 \xC4\xD6\xDC\xE4\xF6\xFC\xDF \xA9 1992", "Label: Genres \x9B Shooter \x9B Run and gun",
        "Meta: 1993 \xB7 214 games \xB7 Back to ARL: F10"};
    const Font *sample_fonts[] = {&fonts->title_xl, &fonts->title, &fonts->body, &fonts->label, &fonts->meta};
    for (int i = 0; i < 5; i++) {
        canvas_text(canvas, sample_fonts[i], 640, y, samples[i], (uint32_t)strlen(samples[i]), COLOUR_TEXT);
        y += sample_fonts[i]->line + 8;
    }
    for (int i = 1; i <= 12; i++) {
        canvas_mask(canvas, &fonts->icons24, (uint8_t)i, 640 + (i - 1) * 36, 480, COLOUR_TEXT, 0);
        canvas_mask(canvas, &fonts->icons19, (uint8_t)i, 640 + (i - 1) * 36, 516, COLOUR_ACCENT, 0);
    }
    for (int i = 32; i <= 41; i++)
        canvas_mask(canvas, &fonts->icons19, (uint8_t)i, 640 + (i - 32) * 36, 548, COLOUR_TEXT_DIM, 0);
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, rect_make(MARGIN_X + 32, 480, 120, 43), COLOUR_TEXT);
    canvas_text(canvas, &fonts->label, MARGIN_X + 32 + 21, 491, "Play", 4, COLOUR_BG);
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, rect_make(MARGIN_X + 168, 480, 150, 43), COLOUR_SURFACE_HI);
    canvas_text(canvas, &fonts->label, MARGIN_X + 168 + 21, 491, "Favourite", 9, COLOUR_TEXT);
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_14, rect_make(MARGIN_X + 340, 487, 28, 28), COLOUR_SURFACE_HI);
    canvas_mask(canvas, &fonts->icons19, ICON_ARROW_LEFT, MARGIN_X + 344, 491, COLOUR_TEXT, 0);
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_16, rect_make(MARGIN_X + 32, 560, 400, 100), COLOUR_SURFACE);
    canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_21, rect_make(MARGIN_X + 460, 580, 120, 43), COLOUR_SURFACE_HI);
}

int bench_run(const DisplayKind *const *kinds, Mem *mem, const char *folder, const char *system,
    void (*pause)(uint32_t ms), FILE *out)
{
    char path[256], state[256];
    if (!file_join(path, sizeof path, folder, "ui") || !file_join(state, sizeof state, folder, "state"))
        return 10;
    /* Off the stack: fonts and log are some 30 KB. */
    Bench *bench = mem_alloc(mem, sizeof *bench);
    if (!bench)
        return 20;
    bench->out = out;
    bench->printed = 0;
    log_init(&bench->log);
    log_add(&bench->log, "Amiga Rocket Launcher %s (%s): bench", ARL_VERSION, ARL_DATE);
    log_add(&bench->log, "%s", system);
    if (fonts_open(&bench->fonts, mem, path) != FONT_OK) {
        fprintf(out, "arl bench needs ARL's fonts in %s.\n", path);
        mem_free(mem, bench);
        return 10;
    }
    bench->tile = mem_alloc(mem, TILE_W * TILE_H * 2);
    DisplayError error = bench->tile ? display_open(&bench->display, mem, kinds, &bench->log) : DISPLAY_NO_MEMORY;
    bench_print(bench);
    if (error != DISPLAY_OK) {
        fprintf(out, "arl bench: no screen.\n");
        log_save_as(&bench->log, state, "bench");
        mem_free(mem, bench->tile);
        fonts_close(&bench->fonts);
        mem_free(mem, bench);
        return error == DISPLAY_NO_MEMORY ? 20 : 10;
    }
    canvas_init(&bench->canvas, bench->display.pixels, DISPLAY_WIDTH, DISPLAY_HEIGHT);
    /* The tiles of the stick's catalog, else a made-up one. */
    File tiles;
    uint32_t slots = 0;
    if (file_join(path, sizeof path, folder, "catalog/tiles.dat") && file_open(&tiles, path))
        slots = tiles.size / (TILE_W * TILE_H * 2);
    if (slots == 0 || !file_read(&tiles, 0, bench->tile, TILE_W * TILE_H * 2))
        for (int i = 0; i < TILE_W * TILE_H; i++)
            bench->tile[i] = RGB565(i % TILE_W * 255 / TILE_W, i / TILE_W * 255 / TILE_H, 160);
    else
        /* The pack holds big-endian pixels; the buffer has the processor's order. */
        for (int i = 0; i < TILE_W * TILE_H; i++)
            bench->tile[i] = be16((const uint8_t *)&bench->tile[i]);
    log_add(&bench->log, "bench: tile from %s", slots ? "tiles.dat" : "nowhere: made up");
    bench_print(bench);
    bench_measure(bench, &tiles, slots);
    if (slots)
        file_close(&tiles);
    log_add(&bench->log, "bench: memory in use %lu", (unsigned long)mem->used);
    bench_page(bench);
    Rect all = rect_make(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT);
    display_flush(&bench->display, &all, 1);
    bench_print(bench);
    if (!log_save_as(&bench->log, state, "bench"))
        fprintf(out, "arl bench: can't write %s/bench.txt\n", state);
    pause(5000);
    display_close(&bench->display);
    mem_free(mem, bench->tile);
    fonts_close(&bench->fonts);
    mem_free(mem, bench);
    return 0;
}
