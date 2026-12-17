#include "ui/screen/details.h"

#include "base/be.h"
#include "ui/app.h"
#include "ui/screen/launch.h"

#include <stdarg.h>
#include <stdio.h>
#include <string.h>

/* Places at 1280×720 (thea1200-frontend.md 1.2): the top bar's row holds the Back button and the
   path; the text column starts right of the cover. */
enum {
    TOP_H = 44, PATH_X = MARGIN_X + 45, COVER_X = MARGIN_X, COVER_Y = 88, COLUMN_X = 320,
    COLUMN_W = 1280 - MARGIN_X - COLUMN_X, TEXT_W = 640, CHIP_H = 29,
};
enum { FOCUS_BACK, FOCUS_TEXT, FOCUS_BUTTONS };
enum { BUTTON_PLAY, BUTTON_FAVOURITE };

/* Appends to the string in out, cut at size. */
__attribute__((format(printf, 3, 4))) static void add(char *out, size_t size, const char *format, ...)
{
    size_t used = strlen(out);
    if (used + 1 >= size)
        return;
    va_list args;
    va_start(args, format);
    vsnprintf(out + used, size - used, format, args);
    va_end(args);
}

void cover_draw(Ui *ui, const uint16_t *cover, const char *title, int x, int y)
{
    Canvas *canvas = ui->canvas;
    Rect r = rect_make(x, y, COVER_W, COVER_H);
    if (!rect_overlaps(r, canvas->clip))
        return;
    if (cover) {
        canvas_picture(canvas, x, y, COVER_W, COVER_H, cover);
        return;
    }
    /* A plate with the title (thea1200-frontend.md 3.6, ux.md 7). */
    const Font *font = &ui->fonts->title;
    canvas_round(canvas, &ui->fonts->shapes, SHAPE_ROUND_8, r, COLOUR_SURFACE_HI);
    TextLine lines[4];
    uint32_t count = font_wrap(font, title, COVER_W - 32, lines, 4);
    int line_y = y + (COVER_H - (int)count * font->line) / 2;
    for (uint32_t i = 0; i < count; i++, line_y += font->line) {
        int width = (int)font_width(font, title + lines[i].start, lines[i].length)
            + (lines[i].cut ? font->glyphs[FONT_ELLIPSIS].advance : 0);
        int end = canvas_text(canvas, font, x + (COVER_W - width) / 2, line_y, title + lines[i].start, lines[i].length,
            COLOUR_TEXT_DIM);
        if (lines[i].cut)
            canvas_text(canvas, font, end, line_y, (const char[]){(char)FONT_ELLIPSIS}, 1, COLOUR_TEXT_DIM);
    }
}

/* Reads the game's cover from covers.dat; none when it has none, the pack has another size, or
   the read fails: then the plate shows. */
static void details_read_cover(DetailsScreen *details, App *app)
{
    const Catalog *catalog = &app->catalog;
    const Game *game = &catalog->games[details->game];
    uint32_t size = COVER_W * COVER_H * 2;
    if (game->cover == NONE32 || catalog->cover_width != COVER_W || catalog->cover_height != COVER_H || details->cover)
        return;
    char path[256];
    File file;
    details->cover = mem_alloc(app->mem, size);
    bool read = details->cover && file_join(path, sizeof path, app->setup.folder, "catalog/covers.dat")
        && file_open(&file, path);
    if (read) {
        read = file_read(&file, game->cover * size, details->cover, size);
        file_close(&file);
    }
    if (!read) {
        log_add(&app->log, "%s: cover not read", game->title);
        mem_free(app->mem, details->cover);
        details->cover = NULL;
        return;
    }
#if !defined(__BYTE_ORDER__) || __BYTE_ORDER__ != __ORDER_BIG_ENDIAN__
    /* The pack holds big-endian pixels; the canvas takes the processor's order. */
    for (uint32_t i = 0; i < COVER_W * COVER_H; i++)
        details->cover[i] = be16((const uint8_t *)&details->cover[i]);
#endif
}

/* The launch record that starts first: the one that ran last without error, else the first
   (thea1200-frontend.md 3.4). Its keys, whether it returns, and where it is. */
static void details_set_record(DetailsScreen *details, App *app)
{
    const Catalog *catalog = &app->catalog;
    const Game *game = &catalog->games[details->game];
    details->keys[0] = details->source[0] = 0;
    details->stays = false;
    if (game->launches == 0)
        return;
    StateGame last = state_game(&app->state, game->id);
    const Launch *launch = &catalog->launches[game->launch + (last.result == 0 && last.launch < game->launches ? last.launch : 0)];
    details->stays = launch->returns == DOES_NOT_RETURN;
    launch_keys(details->keys, sizeof details->keys, launch);
    for (const char *c = launch->method == METHOD_ARCHIVE ? launch->archive : launch->drawer; *c; c++) {
        if (*c == '/')
            add(details->source, sizeof details->source, " \x9B ");
        else
            add(details->source, sizeof details->source, "%c", *c);
    }
    if (launch->made_from == MADE_FROM_GENERIC_SLAVE)
        add(details->source, sizeof details->source, " \xB7 %u disk image%s through ARL's WHDLoad slave", launch->disks,
            launch->disks == 1 ? "" : "s");
    else
        add(details->source, sizeof details->source, " \xB7 WHDLoad install%s",
            launch->made_from == MADE_FROM_FILLED_INSTALL ? " with your disk images" : "");
}

/* The path of the Library's node, where Back leads (thea1200-frontend.md 2). */
static void details_set_path(DetailsScreen *details, const Library *library)
{
    const Catalog *catalog = library->catalog;
    uint16_t path[8];
    uint32_t count = library_path(library, path, 8);
    details->path[0] = 0;
    if (library->tree != NONE16)
        add(details->path, sizeof details->path, "%s", catalog->trees[library->tree].name);
    for (uint32_t i = 0; i < count; i++)
        add(details->path, sizeof details->path, " \x9B %s", catalog->categories[path[i]].name);
    if (library->all)
        add(details->path, sizeof details->path, " \x9B All");
}

/* Fact line `year · publisher · genre path` and the chips (ux.md 2.5). */
static void details_set_facts(DetailsScreen *details, const Catalog *catalog, const Game *game)
{
    static const char *const models[] = {"A500", "A500+", "A600", "A1200", "A4000", "CD32", "CDTV"};
    static const char *const chipsets[] = {"OCS", "ECS", "AGA"};
    static const char *const media[] = {"", "CD", "WHDLoad", "Hard file"};
    char *facts = details->facts;
    facts[0] = 0;
    if (game->year)
        add(facts, sizeof details->facts, "%u", game->year);
    if (game->publisher[0])
        add(facts, sizeof details->facts, "%s%s", facts[0] ? " \xB7 " : "", game->publisher);
    uint16_t genres[4];
    uint32_t depth = 0;
    for (uint16_t c = game->genre; c != NONE16 && depth < 4; c = catalog->categories[c].parent)
        genres[depth++] = c;
    const char *separator = facts[0] ? " \xB7 " : "";
    while (depth-- > 0) {
        add(facts, sizeof details->facts, "%s%s", separator, catalog->categories[genres[depth]].name);
        separator = " \x9B ";
    }

    char(*chips)[24] = details->chips;
    uint8_t count = 0;
    bool model = game->model < 7, chipset = game->chipset < 3;
    if (model || chipset)
        snprintf(chips[count++], 24, "%s%s%s", model ? models[game->model] : "", model && chipset ? " \xB7 " : "",
            chipset ? chipsets[game->chipset] : "");
    if (game->players)
        snprintf(chips[count++], 24, "%s", game->players == 1 ? "1 player" : game->players == 2 ? "2 players"
            : "3 or more players");
    if (game->media == MEDIA_FLOPPIES && game->disks)
        snprintf(chips[count++], 24, "%u disk%s", game->disks, game->disks == 1 ? "" : "s");
    else if (game->media > MEDIA_FLOPPIES && game->media <= MEDIA_HARD_FILE)
        snprintf(chips[count++], 24, "%s", media[game->media]);
    if (game->flags & FLAG_NTSC)
        snprintf(chips[count++], 24, "NTSC");
    if (game->flags & FLAG_CD32_PAD)
        snprintf(chips[count++], 24, "CD32 pad");
    if (game->flags & FLAG_MOUSE)
        snprintf(chips[count++], 24, "Mouse");
    details->chip_count = count;
}

/* The column right of the cover: title in one or two lines, then everything below it; the
   description keeps the room of 6 lines, so Play stays in its place. */
static void details_layout(DetailsScreen *details, const Fonts *fonts, const Game *game)
{
    text_set(&details->title, &fonts->title_xl, game->title,
        rect_make(COLUMN_X, COVER_Y, COLUMN_W, 2 * fonts->title_xl.line), details->title_lines, 2);
    int y = COVER_Y + text_height(&details->title) + 4;
    details->facts_y = (int16_t)y;
    y += fonts->label.line + 12;
    details->chips_y = (int16_t)y;
    y += CHIP_H + 16;
    text_set(&details->description, &fonts->body, details->text ? details->text : "",
        rect_make(COLUMN_X, y, TEXT_W, 6 * fonts->body.line), details->description_lines, 6);
    details->credit_y = (int16_t)(y + text_height(&details->description) + 4);
    y += 6 * fonts->body.line + 4 + fonts->meta.line + 16;
    buttons_place(&details->buttons, COLUMN_X, y);
    y += BUTTON_HEIGHT + 12;
    details->below_y = (int16_t)y;
    text_set(&details->note, &fonts->meta, game->reason, rect_make(COLUMN_X, y, COLUMN_W, 2 * fonts->meta.line),
        details->note_lines, 2);
}

/* The description with the ring of its focus around it. */
static Rect details_ring(const DetailsScreen *details)
{
    Rect r = details->description.bounds;
    return rect_make(r.x - 10, r.y - 6, r.w + 20, text_height(&details->description) + 12);
}

static void details_set_focus(DetailsScreen *details, Ui *ui, uint8_t focus)
{
    if (details->focus == FOCUS_TEXT || focus == FOCUS_TEXT)
        canvas_change(ui->canvas, details_ring(details));
    details->focus = focus;
    back_set_focused(&details->back, ui, focus == FOCUS_BACK);
    buttons_set_active(&details->buttons, ui, focus == FOCUS_BUTTONS);
}

static void details_leave(DetailsScreen *details, App *app)
{
    details_close(details, app->mem);
    app_pop(app);
}

static void details_choose(DetailsScreen *details, App *app, int button)
{
    if (button == BUTTON_FAVOURITE) {
        app_toggle_favourite(app, details->game);
        canvas_change(app_ui(app)->canvas, details->buttons.bounds[BUTTON_FAVOURITE]);
        return;
    }
    LaunchResult result = launcher_play(&app->launcher, details->game, app->input.now);
    if (result != LAUNCH_STARTED)
        details_set_result(details, app, result, 0, 0);
}

static void details_read(DetailsScreen *details, App *app)
{
    const Game *game = &app->catalog.games[details->game];
    reader_open(&app->reader, app, game->title, details->text, game->credit);
}

static void details_input(Screen *screen, App *app, const InputEvent *event)
{
    DetailsScreen *details = (DetailsScreen *)screen;
    Ui *ui = app_ui(app);
    bool cut = text_cut(&details->description);
    int chosen;
    if (event->device == DEVICE_MOUSE && (event->role == ROLE_POINT || event->role == ROLE_A)) {
        bool click = event->role == ROLE_A;
        if (back_input(&details->back, ui, event) != BUTTONS_IGNORED) {
            details_set_focus(details, ui, FOCUS_BACK);
            if (click)
                details_leave(details, app);
        } else if (cut && rect_contains(details_ring(details), event->x, event->y)) {
            details_set_focus(details, ui, FOCUS_TEXT);
            if (click)
                details_read(details, app);
        } else if ((chosen = buttons_input(&details->buttons, ui, event)) != BUTTONS_IGNORED) {
            details_set_focus(details, ui, FOCUS_BUTTONS);
            if (chosen >= 0)
                details_choose(details, app, chosen);
        }
        return;
    }
    switch (event->role) {
    case ROLE_A:
        if (details->focus == FOCUS_BACK)
            details_leave(details, app);
        else if (details->focus == FOCUS_TEXT)
            details_read(details, app);
        else if ((chosen = buttons_input(&details->buttons, ui, event)) >= 0)
            details_choose(details, app, chosen);
        break;
    case ROLE_B:
        details_leave(details, app);
        break;
    case ROLE_UP:
        details_set_focus(details, ui, details->focus == FOCUS_BUTTONS && cut ? FOCUS_TEXT : FOCUS_BACK);
        break;
    case ROLE_DOWN:
        details_set_focus(details, ui, details->focus == FOCUS_BACK && cut ? FOCUS_TEXT : FOCUS_BUTTONS);
        break;
    case ROLE_LEFT:
    case ROLE_RIGHT:
        if (details->focus == FOCUS_BUTTONS)
            buttons_input(&details->buttons, ui, event);
        break;
    case ROLE_FAVOURITE:
        details_choose(details, app, BUTTON_FAVOURITE);
        break;
    case ROLE_MENU:
        app_open_menu(app, details->game);
        break;
    case ROLE_HOME: {
        /* Library, focus on the current tree's tab (ux.md 5): the page below takes it from here. */
        details_leave(details, app);
        Screen *below = app_top(app);
        below->kind->input(below, app, event);
        break;
    }
    default:
        break;
    }
}

static void details_draw(Screen *screen, Ui *ui)
{
    DetailsScreen *details = (DetailsScreen *)screen;
    const Fonts *fonts = ui->fonts;
    Canvas *canvas = ui->canvas;
    const Game *game = &details->library->catalog->games[details->game];
    back_draw(&details->back, ui);
    canvas_text_fit(canvas, &fonts->label, PATH_X, MARGIN_Y + (TOP_H - fonts->label.line) / 2, details->path,
        1280 - MARGIN_X - PATH_X, COLOUR_TEXT_DIM);
    cover_draw(ui, details->cover, game->title, COVER_X, COVER_Y);
    text_draw(&details->title, ui, COLOUR_TEXT);
    canvas_text_fit(canvas, &fonts->label, COLUMN_X, details->facts_y, details->facts, COLUMN_W, COLOUR_TEXT_DIM);
    int x = COLUMN_X;
    for (uint8_t i = 0; i < details->chip_count; i++) {
        uint32_t length = (uint32_t)strlen(details->chips[i]);
        int width = (int)font_width(&fonts->meta, details->chips[i], length) + 24;
        if (x + width > COLUMN_X + COLUMN_W)
            break;
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_14, rect_make(x, details->chips_y, width, CHIP_H),
            COLOUR_SURFACE_HI);
        canvas_text(canvas, &fonts->meta, x + 12, details->chips_y + (CHIP_H - fonts->meta.line) / 2, details->chips[i],
            length, COLOUR_TEXT_DIM);
        x += width + 8;
    }
    if (details->focus == FOCUS_TEXT) {
        /* A ring, 3 thick, as a toggle has it (ux.md 1.5): the page around is plain bg. */
        Rect ring = details_ring(details);
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, ring, COLOUR_TEXT);
        canvas_round(canvas, &fonts->shapes, SHAPE_ROUND_8, rect_make(ring.x + 3, ring.y + 3, ring.w - 6, ring.h - 6),
            COLOUR_BG);
    }
    text_draw(&details->description, ui, COLOUR_TEXT);
    if (details->text)
        canvas_text_fit(canvas, &fonts->meta, COLUMN_X, details->credit_y, game->credit, TEXT_W, COLOUR_TEXT_DIM);

    Buttons *buttons = &details->buttons;
    bool favourite = library_favourite(details->library, details->game);
    buttons->items[BUTTON_FAVOURITE].icon = favourite ? ICON_STAR_FILL : ICON_STAR;
    buttons_draw(buttons, ui);
    if (favourite && !(buttons->active && buttons->focus == BUTTON_FAVOURITE)) {
        /* The star of a favourite in accent (ux.md 1.1), over the one in the label's colour. */
        Rect r = buttons->bounds[BUTTON_FAVOURITE];
        int icon_y = r.y + (BUTTON_HEIGHT - fonts->icons19.line) / 2;
        canvas_fill(canvas, rect_make(r.x + 21, icon_y, fonts->icons19.glyphs[ICON_STAR_FILL].advance,
            fonts->icons19.line), COLOUR_SURFACE_HI);
        canvas_mask(canvas, &fonts->icons19, ICON_STAR_FILL, r.x + 21, icon_y, COLOUR_ACCENT, 0);
    }

    /* Directly below Play what the user must know before starting it (user, 2026-12-17): why the
       last start failed, then the way out of the game or the note that there is none. */
    int icon_x = COLUMN_X + fonts->icons19.glyphs[ICON_WARNING].advance + 8, y = details->below_y;
    if (details->failure[0]) {
        canvas_mask(canvas, &fonts->icons19, ICON_ERROR, COLUMN_X, y + (fonts->label.line - fonts->icons19.line) / 2,
            COLOUR_ERROR, 0);
        canvas_text_fit(canvas, &fonts->label, icon_x, y, details->failure, COLUMN_X + COLUMN_W - icon_x, COLOUR_ERROR);
        y += fonts->label.line + 4;
    }
    if (game->launches == 0)
        text_draw(&details->note, ui, COLOUR_TEXT_DIM);
    else if (details->stays) {
        canvas_mask(canvas, &fonts->icons19, ICON_WARNING, COLUMN_X, y + (fonts->meta.line - fonts->icons19.line) / 2,
            COLOUR_ACCENT, 0);
        canvas_text_fit(canvas, &fonts->meta, icon_x, y, LAUNCH_NOTE, COLUMN_X + COLUMN_W - icon_x, COLOUR_TEXT);
    } else
        canvas_text_fit(canvas, &fonts->meta, COLUMN_X, y, details->keys, COLUMN_W, COLOUR_TEXT_DIM);
    canvas_text_fit(canvas, &fonts->meta, COLUMN_X, y + fonts->meta.line, details->source, COLUMN_W, COLOUR_TEXT_DIM);
}

static uint32_t details_hints(Screen *screen, Hint *hints)
{
    DetailsScreen *details = (DetailsScreen *)screen;
    const Buttons *buttons = &details->buttons;
    uint32_t count = 0;
    if (details->focus == FOCUS_BACK)
        hints[count++] = (Hint){ROLE_A, 0, "Back"};
    else if (details->focus == FOCUS_TEXT)
        hints[count++] = (Hint){ROLE_A, 0, "Read"};
    else if (buttons->focus == BUTTON_FAVOURITE)
        hints[count++] = (Hint){ROLE_A, 0, library_favourite(details->library, details->game)
            ? "Remove from favourites" : "Add to favourites"};
    else if (!buttons->items[BUTTON_PLAY].disabled)
        hints[count++] = (Hint){ROLE_A, 0, "Play"};
    if (details->focus != FOCUS_BACK)
        hints[count++] = (Hint){ROLE_B, 0, "Back"};
    hints[count++] = (Hint){ROLE_MENU, 0, "Menu"};
    return count;
}

static const ScreenKind details_kind = {details_input, details_draw, details_hints, NULL, NULL, 0};

void details_show(DetailsScreen *details, App *app, uint32_t game)
{
    const Game *record = &app->catalog.games[game];
    details_close(details, app->mem);
    memset(details, 0, sizeof *details);
    details->screen.kind = &details_kind;
    details->screen.bounds = rect_make(0, 0, 1280, 720);
    details->game = game;
    details->library = &app->library;
    if (record->text_size) {
        details->text = mem_alloc(app->mem, record->text_size + 1u);
        if (details->text && !catalog_read_text(&app->catalog, record, details->text, record->text_size + 1u)) {
            mem_free(app->mem, details->text);
            details->text = NULL;
        }
    }
    details_read_cover(details, app);
    details_set_path(details, &app->library);
    details_set_facts(details, &app->catalog, record);
    details_set_record(details, app);
    back_place(&details->back, MARGIN_X, MARGIN_Y + (TOP_H - BACK_SIZE) / 2);
    Button items[2] = {{"Play", ICON_PLAY, false}, {"Favourite", ICON_STAR, false}};
    if (record->launches == 0)
        items[BUTTON_PLAY] = (Button){"Can't start on THEA1200", ICON_PLAY_OFF, true};
    Ui *ui = app_ui(app);
    buttons_set(&details->buttons, ui, items, 2);
    details_layout(details, ui->fonts, record);
    details->buttons.focus = record->launches ? BUTTON_PLAY : BUTTON_FAVOURITE;
    details->buttons.active = true;
    details->focus = FOCUS_BUTTONS;
    /* WHDLoad's code, not ARL's own results of state.dat (1 to 3), which WHDLoad never returns. */
    StateGame last = state_game(&app->state, record->id);
    details_set_result(details, app, launcher_last_result(&app->launcher, game),
        last.result > STATE_NO_SLAVE ? last.result : 0, last.error);
}

void details_give_back(DetailsScreen *details, Mem *mem)
{
    mem_free(mem, details->cover);
    details->cover = NULL;
}

void details_take_back(DetailsScreen *details, App *app)
{
    details_read_cover(details, app);
    details_set_record(details, app);
    details->buttons.focus = BUTTON_PLAY;
    details_set_focus(details, app_ui(app), FOCUS_BUTTONS);
    details_set_result(details, app, app->launcher.result, app->launcher.code, app->launcher.error);
}

void details_set_result(DetailsScreen *details, App *app, LaunchResult result, int32_t code, uint16_t error)
{
    static const DialogText no_whdload = {"WHDLoad is not on this stick",
        "Prepare the stick again with ARL on a PC that is online.", NULL, {"OK"}, 1, 0, 0};
    /* WHDLoad's codes above 100: 100 + the reason its install stopped with (TDREASON_ in whdload.i
       of WHDLoad's developer package; https://www.whdload.de/docs/en/opt.html). */
    static const char *const reasons[] = {[1] = "a file of the game could not be read",
        [2] = "a file of the game could not be written", [5] = "its install stopped it on an error",
        [6] = "a folder of the game could not be read", [7] = "a disk image of the game could not be read",
        [8] = "a disk of the game could not be read", [10] = "the Kickstart emulation of its install failed",
        [11] = "it needs a 68020", [12] = "it needs the AGA chip set", [13] = "it needs an NTSC screen",
        [14] = "it needs a PAL screen", [15] = "its install needs a registered WHDLoad",
        [27] = "a file of the game could not be deleted", [43] = "its install stopped it with a message of its own"};
    /* AmigaDOS errors a game's files may meet (dos/dos.h). */
    static const struct {
        uint16_t error;
        const char *text;
    } errors[] = {{103, "not enough memory"}, {202, "in use"}, {203, "already exists"}, {204, "folder not found"},
        {205, "not found"}, {210, "invalid name"}, {218, "not mounted"}, {219, "seek error"}, {221, "disk full"},
        {222, "protected from deletion"}, {223, "write-protected"}, {224, "read-protected"}, {225, "not a DOS disk"},
        {226, "no disk"}};
    static const char prefix[] = "Did not start: ";
    const Launch *missing = app->launcher.missing;
    char *failure = details->failure;
    uint32_t size = sizeof details->failure;
    failure[0] = 0;
    switch (result) {
    case LAUNCH_WRONG_VERSION:
        snprintf(failure, size, "%sthis is not a release its WHDLoad install supports", prefix);
        break;
    case LAUNCH_NO_MEMORY:
        snprintf(failure, size, "%snot enough memory", prefix);
        break;
    case LAUNCH_AT_ONCE:
        snprintf(failure, size, "%sWHDLoad came back at once, without an error", prefix);
        break;
    case LAUNCH_ERROR: {
        uint32_t reason = code > 100 ? (uint32_t)code - 100 : 0;
        if (reason < sizeof reasons / sizeof reasons[0] && reasons[reason])
            snprintf(failure, size, "%s%s", prefix, reasons[reason]);
        else if (code == 10)
            snprintf(failure, size, "%sWHDLoad stopped before the game ran", prefix);
        else
            snprintf(failure, size, "%sWHDLoad reported error %ld", prefix, (long)code);
        if (!error)
            break;
        const char *text = "";
        for (size_t i = 0; i < sizeof errors / sizeof errors[0]; i++)
            text = errors[i].error == error ? errors[i].text : text;
        add(failure, size, " (AmigaDOS error %u%s%s)", error, text[0] ? ": " : "", text);
        break;
    }
    case LAUNCH_CANT_START:
        snprintf(failure, size, "%sit needs a newer ARL on the stick", prefix);
        break;
    case LAUNCH_NO_KICKSTARTS:
        snprintf(failure, size, "%sit needs the THEA1200's Kickstart %s; this stick has no THEA1200/Kickstarts",
            prefix, missing->kickstart);
        break;
    case LAUNCH_NO_KICKSTART:
        snprintf(failure, size, "%sit needs the Kickstart %s, which is not in THEA1200/Kickstarts on this stick", prefix,
            missing->kickstart);
        break;
    case LAUNCH_OTHER_KICKSTART:
        snprintf(failure, size, "%sTHEA1200/Kickstarts/%s is not the Kickstart its install needs", prefix,
            missing->kickstart);
        break;
    case LAUNCH_NO_RTB:
        snprintf(failure, size, "%sTHEA1200/Kickstarts has no %s.RTB, which WHDLoad needs beside the Kickstart", prefix,
            missing->kickstart);
        break;
    case LAUNCH_NO_FILES:
        if (missing->method == METHOD_ARCHIVE)
            snprintf(failure, size, "%sits archive %s is not on this stick", prefix, missing->archive);
        else
            snprintf(failure, size, "%sits slave %s/%s is not on this stick", prefix, missing->drawer, missing->slave);
        break;
    case LAUNCH_NO_LHA:
        snprintf(failure, size, "%sthe Workbench has no C:LhA to unpack it", prefix);
        break;
    case LAUNCH_NO_ROOM: {
        /* Tenths of a MB. */
        uint32_t need = app->launcher.need / 104858, have = app->launcher.have / 104858;
        snprintf(failure, size, "%sunpacked with the game it needs %lu.%lu MB of memory, %lu.%lu MB are free", prefix,
            (unsigned long)(need / 10), (unsigned long)(need % 10), (unsigned long)(have / 10),
            (unsigned long)(have % 10));
        break;
    }
    case LAUNCH_NOT_UNPACKED:
        snprintf(failure, size, "%sits archive could not be unpacked", prefix);
        if (code)
            add(failure, size, " (LhA error %ld)", (long)code);
        break;
    case LAUNCH_NO_SLAVE: {
        const Game *game = &app->catalog.games[details->game];
        uint8_t record = state_game(&app->state, game->id).launch;
        snprintf(failure, size, "%sits archive has no slave %s", prefix,
            record < game->launches ? app->catalog.launches[game->launch + record].slave : "");
        break;
    }
    case LAUNCH_BAD_RECORD:
        snprintf(failure, size, "%sthe game list names its files with characters ARL can't pass on", prefix);
        break;
    case LAUNCH_NO_WHDLOAD:
        app_ask(app, &details->screen, 0, &no_whdload);
        break;
    case LAUNCH_NOT_RUN: {
        static const DialogText not_run = {"WHDLoad could not be started",
            "Prepare the stick again with ARL on a PC that is online.", NULL, {"OK"}, 1, 0, 0};
        DialogText text = not_run;
        snprintf(details->technical, sizeof details->technical, "AmigaDOS error %ld when starting %.100s",
            (long)app->runner.error, app->launcher.whdload);
        text.details = details->technical;
        app_ask(app, &details->screen, 0, &text);
        break;
    }
    case LAUNCH_STARTED:
    case LAUNCH_FINE:
        break;
    }
    /* The lines below the buttons move with the failure line. */
    Ui *ui = app_ui(app);
    canvas_change(ui->canvas, rect_make(COLUMN_X, details->below_y, COLUMN_W, ui->fonts->label.line + 4
        + 2 * ui->fonts->meta.line));
}

void details_close(DetailsScreen *details, Mem *mem)
{
    mem_free(mem, details->text);
    mem_free(mem, details->cover);
    details->text = NULL;
    details->cover = NULL;
}
