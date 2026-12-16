#include "check.h"

#include "base/file.h"
#include "ui/font.h"

#include <stdio.h>
#include <string.h>

static Mem mem;

static Font meta(void)
{
    mem_init(&mem, UINT32_MAX);
    Font font;
    CHECK(font_open(&font, &mem, "tests/fixtures/ui/meta.fnt") == FONT_OK);
    return font;
}

void test_font_reads_the_sample(void)
{
    Font font = meta();
    CHECK(font.line == 21 && font.ascent > 0 && font.ascent < font.line);
    CHECK(font.glyphs['A'].height > 0 && font.glyphs['A'].advance > 0);
    CHECK(font.glyphs[' '].height == 0 && font.glyphs[' '].advance > 0);
    CHECK(font.glyphs['g'].top < font.glyphs['A'].top);
    CHECK(font.glyphs[0xF6].height > 0 && font.glyphs[FONT_ELLIPSIS].height > 0);
    CHECK(font_width(&font, "ii", 2) < font_width(&font, "WW", 2));
    font_close(&font);
    Font icons;
    CHECK(font_open(&icons, &mem, "tests/fixtures/ui/icons-19.fnt") == FONT_OK);
    CHECK(icons.glyphs[1].width == 19 && icons.glyphs[41].height == 19 && icons.glyphs[0].height == 0);
    font_close(&icons);
    CHECK(mem.used == 0);
}

void test_font_refuses_damaged_files(void)
{
    mem_init(&mem, UINT32_MAX);
    File file;
    CHECK(file_open(&file, "tests/fixtures/ui/meta.fnt"));
    static uint8_t data[64 * 1024];
    uint32_t size = file.size < sizeof data ? file.size : 0;
    CHECK(size > 0 && file_read(&file, 0, data, size));
    file_close(&file);
    Font font;
    CHECK(font_open(&font, &mem, "tests/fixtures/ui/none.fnt") == FONT_MISSING);
    const char *path = test_path("damaged.fnt");
    CHECK(file_replace(path, test_path("damaged.tmp"), data, size - 1));
    CHECK(font_open(&font, &mem, path) == FONT_DAMAGED);
    CHECK(file_replace(path, test_path("damaged.tmp"), data, 100));
    CHECK(font_open(&font, &mem, path) == FONT_DAMAGED);
    data[5] = 2;
    CHECK(file_replace(path, test_path("damaged.tmp"), data, size));
    CHECK(font_open(&font, &mem, path) == FONT_DAMAGED);
    data[5] = 1;
    /* A glyph that points outside the pixels is left out; the font still opens. */
    data[16 + 12 * 'A'] = 0x7F;
    CHECK(file_replace(path, test_path("damaged.tmp"), data, size));
    CHECK(font_open(&font, &mem, path) == FONT_OK);
    CHECK(font.glyphs['A'].height == 0 && font.glyphs['B'].height > 0);
    font_close(&font);
    mem_init(&mem, 1000);
    CHECK(font_open(&font, &mem, "tests/fixtures/ui/meta.fnt") == FONT_NO_MEMORY);
    CHECK(mem.used == 0);
}

void test_font_cuts_with_an_ellipsis(void)
{
    Font font = meta();
    const char *text = "Cannon Fodder";
    uint32_t length = (uint32_t)strlen(text), width = font_width(&font, text, length);
    CHECK(font_fit(&font, text, length, width) == length);
    uint32_t fit = font_fit(&font, text, length, width - 1);
    CHECK(fit < length && font_width(&font, text, fit) + font.glyphs[FONT_ELLIPSIS].advance <= width - 1);
    /* No space before the ellipsis. */
    fit = font_fit(&font, text, length, font_width(&font, "Cannon F", 8));
    CHECK(fit > 0 && text[fit - 1] != ' ');
    CHECK(font_fit(&font, text, length, 0) == 0);
    font_close(&font);
}

void test_font_wraps_at_spaces_and_line_feeds(void)
{
    Font font = meta();
    const char *text = "Agony is a horizontal shooter by Psygnosis.\nIt has an owl as its hero.";
    uint32_t width = font_width(&font, "Agony is a horizontal", 21);
    TextLine lines[8];
    uint32_t count = font_wrap(&font, text, width, lines, 8);
    CHECK(count >= 4);
    for (uint32_t i = 0; i < count; i++) {
        CHECK(font_width(&font, text + lines[i].start, lines[i].length) <= width);
        CHECK(!lines[i].cut);
        CHECK(text[lines[i].start] != ' ' && text[lines[i].start + lines[i].length] != 'x');
    }
    CHECK(lines[0].length == 21);
    /* The paragraph starts a line of its own. */
    bool paragraph = false;
    for (uint32_t i = 0; i < count; i++)
        paragraph |= strncmp(text + lines[i].start, "It has", 6) == 0;
    CHECK(paragraph);
    /* Too little room: the last line is cut and has room for its "...". */
    count = font_wrap(&font, text, width, lines, 2);
    CHECK(count == 2 && lines[1].cut && !lines[0].cut);
    CHECK(font_width(&font, text + lines[1].start, lines[1].length) + font.glyphs[FONT_ELLIPSIS].advance <= width);
    /* A word longer than the line is broken. */
    count = font_wrap(&font, "Supercalifragilistic", font_width(&font, "Super", 5), lines, 8);
    CHECK(count >= 3 && lines[0].length == 5);
    CHECK(font_wrap(&font, "", 100, lines, 8) == 0);
    font_close(&font);
}

void test_fonts_open_all_or_none(void)
{
    mem_init(&mem, UINT32_MAX);
    Fonts fonts;
    CHECK(fonts_open(&fonts, &mem, "tests/fixtures/ui") == FONT_MISSING);
    CHECK(mem.used == 0);
}
