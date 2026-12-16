#include "check.h"
#include "scripted.h"

#include "ui/widget/hints.h"
#include "ui/widget/panel.h"

#include <stdio.h>

static uint16_t pixels[1280 * 720];
static Canvas canvas;
static Fonts fonts;
static Mem mem;

static Ui make_ui(void)
{
    mem_init(&mem, UINT32_MAX);
    char ui[400];
    snprintf(ui, sizeof ui, "%s/ui", script_folder("widgets", true));
    CHECK(fonts_open(&fonts, &mem, ui) == FONT_OK);
    canvas_init(&canvas, pixels, 1280, 720);
    return (Ui){&canvas, &fonts, DEVICE_KEYBOARD};
}

static InputEvent key(uint8_t role)
{
    return (InputEvent){role, DEVICE_KEYBOARD, false, 0, 0, 0};
}

static InputEvent mouse(uint8_t role, int x, int y)
{
    return (InputEvent){role, DEVICE_MOUSE, false, 0, (int16_t)x, (int16_t)y};
}

void test_buttons_move_and_choose(void)
{
    Ui ui = make_ui();
    Buttons buttons;
    Button items[] = {{"Play", 0, false}, {"Off", 0, true}, {"Favourite", ICON_STAR, false}};
    int width = buttons_set(&buttons, &ui, items, 3);
    buttons_place(&buttons, 100, 500);
    buttons.active = true;
    CHECK(width == buttons.bounds[2].x + buttons.bounds[2].w - 100);
    CHECK(buttons.bounds[0].x == 100 && buttons.bounds[1].x > 100 + buttons.bounds[0].w);
    InputEvent event = key(ROLE_LEFT);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_IGNORED);
    event = key(ROLE_A);
    CHECK(buttons_input(&buttons, &ui, &event) == 0);
    event = key(ROLE_RIGHT);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_TAKEN && canvas.change_count > 0);
    event = key(ROLE_A);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_TAKEN);
    event = key(ROLE_RIGHT);
    buttons_input(&buttons, &ui, &event);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_IGNORED && buttons.focus == 2);
    /* The mouse: pointing focuses, a click chooses. */
    event = mouse(ROLE_POINT, buttons.bounds[0].x + 5, 510);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_TAKEN && buttons.focus == 0);
    event = mouse(ROLE_A, buttons.bounds[2].x + 5, 510);
    CHECK(buttons_input(&buttons, &ui, &event) == 2);
    event = mouse(ROLE_A, 5, 5);
    CHECK(buttons_input(&buttons, &ui, &event) == BUTTONS_IGNORED);
    buttons_draw(&buttons, &ui);
    CHECK(pixels[(500 + BUTTON_HEIGHT / 2) * 1280 + buttons.bounds[2].x + 2] == COLOUR_TEXT);
    fonts_close(&fonts);
}

void test_back_button_is_a_widget(void)
{
    Ui ui = make_ui();
    BackButton back = {0};
    back_place(&back, MARGIN_X, 84);
    InputEvent event = key(ROLE_A);
    CHECK(back_input(&back, &ui, &event) == BUTTONS_IGNORED);
    back_set_focused(&back, &ui, true);
    CHECK(back_input(&back, &ui, &event) == 0);
    back_set_focused(&back, &ui, false);
    event = mouse(ROLE_POINT, MARGIN_X + 14, 98);
    CHECK(back_input(&back, &ui, &event) == BUTTONS_TAKEN && back.focused);
    event = mouse(ROLE_A, MARGIN_X + 14, 98);
    CHECK(back_input(&back, &ui, &event) == 0);
    back_draw(&back, &ui);
    CHECK(pixels[98 * 1280 + MARGIN_X + 3] == COLOUR_TEXT);
    fonts_close(&fonts);
}

void test_panel_rows_and_back(void)
{
    Ui ui = make_ui();
    Panel panel;
    panel_init(&panel, "Browse by");
    PanelRow rows[PANEL_ROWS];
    for (int i = 0; i < PANEL_ROWS; i++)
        rows[i] = (PanelRow){"Row", 0, i == 1 ? ROW_DISABLED : 0};
    panel_set_rows(&panel, &ui, rows, PANEL_ROWS, 0);
    InputEvent event = key(ROLE_DOWN);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_TAKEN && panel.focus == 2);
    event = key(ROLE_UP);
    panel_input(&panel, &ui, &event);
    CHECK(panel.focus == 0 && !panel.back.focused);
    /* Up from the first row: the Back button; A there goes back. */
    panel_input(&panel, &ui, &event);
    CHECK(panel.back.focused);
    event = key(ROLE_A);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_BACK);
    event = key(ROLE_DOWN);
    panel_input(&panel, &ui, &event);
    CHECK(panel.focus == 0 && !panel.back.focused);
    event = key(ROLE_A);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_CHOSEN);
    /* R: the last row, scrolled into view. */
    event = key(ROLE_R);
    panel_input(&panel, &ui, &event);
    CHECK(panel.focus == PANEL_ROWS - 1 && panel.top > 0);
    event = key(ROLE_L);
    panel_input(&panel, &ui, &event);
    CHECK(panel.focus == 0 && panel.top == 0);
    event = key(ROLE_B);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_BACK);
    event = key(ROLE_LEFT);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_BACK);
    event = key(ROLE_X);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_IGNORED);
    /* The mouse: a row, the disabled row, beside the panel. */
    event = mouse(ROLE_A, 1000, 95 + 2 * ROW_HEIGHT + 10);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_CHOSEN && panel.focus == 2);
    event = mouse(ROLE_A, 1000, 95 + ROW_HEIGHT + 10);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_TAKEN);
    event = mouse(ROLE_A, 100, 100);
    CHECK(panel_input(&panel, &ui, &event) == PANEL_CLOSE);
    canvas_set_clip(&canvas, panel.bounds);
    panel_draw(&panel, &ui);
    CHECK(pixels[700 * 1280 + 1279] == COLOUR_SURFACE);
    fonts_close(&fonts);
}

void test_hints_follow_the_device_and_take_clicks(void)
{
    Ui ui = make_ui();
    HintBar bar = {.pointed = -1};
    Hint hints[] = {{ROLE_A, 0, "Details"}, {ROLE_B, 0, "Back"}, {ROLE_L, ROLE_R, "Jump"}};
    hints_set(&bar, &ui, hints, 3);
    CHECK(bar.count == 3 && canvas.change_count > 0);
    int keyboard = bar.bounds[2].x + bar.bounds[2].w;
    canvas.change_count = 0;
    hints_set(&bar, &ui, hints, 3);
    CHECK(canvas.change_count == 0);
    ui.device = DEVICE_PAD;
    hints_set(&bar, &ui, hints, 3);
    CHECK(canvas.change_count > 0 && bar.bounds[2].x + bar.bounds[2].w != keyboard);
    bool taken;
    InputEvent event = mouse(ROLE_POINT, bar.bounds[1].x + 2, bar.bounds[1].y + 2);
    CHECK(hints_input(&bar, &ui, &event, &taken) == ROLE_NONE && taken && bar.pointed == 1);
    event = mouse(ROLE_A, bar.bounds[1].x + 2, bar.bounds[1].y + 2);
    CHECK(hints_input(&bar, &ui, &event, &taken) == ROLE_B && taken);
    event = mouse(ROLE_A, bar.bounds[2].x + 2, bar.bounds[2].y + 2);
    CHECK(hints_input(&bar, &ui, &event, &taken) == ROLE_R);
    event = mouse(ROLE_A, 600, 300);
    CHECK(hints_input(&bar, &ui, &event, &taken) == ROLE_NONE && !taken && bar.pointed == -1);
    event = key(ROLE_A);
    CHECK(hints_input(&bar, &ui, &event, &taken) == ROLE_NONE && !taken);
    fonts_close(&fonts);
}
