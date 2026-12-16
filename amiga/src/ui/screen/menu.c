#include "ui/screen/menu.h"

#include "ui/app.h"

#include <string.h>

enum { ACTION_FAVOURITE, ACTION_ABOUT, ACTION_QUIT };

/* The rows for the game's favourite state; the focus stays on row focus. */
static void menu_set_rows(MenuScreen *menu, App *app, uint8_t focus)
{
    PanelRow rows[3];
    uint8_t count = 0;
    if (menu->game != NONE32) {
        bool favourite = library_favourite(&app->library, menu->game);
        menu->actions[count] = ACTION_FAVOURITE;
        rows[count++] = (PanelRow){favourite ? "Remove from favourites" : "Add to favourites",
            favourite ? ICON_STAR_FILL : ICON_STAR, 0};
    }
    menu->actions[count] = ACTION_ABOUT;
    rows[count++] = (PanelRow){"About", ICON_INFO, 0};
    menu->actions[count] = ACTION_QUIT;
    rows[count++] = (PanelRow){"Quit to Workbench", ICON_EXIT, 0};
    menu->panel.note = app->state.unwritable ? "Can't save to the stick" : NULL;
    panel_set_rows(&menu->panel, app_ui(app), rows, count, focus);
}

static void menu_input(Screen *screen, App *app, const InputEvent *event)
{
    MenuScreen *menu = (MenuScreen *)screen;
    if (event->role == ROLE_MENU) {
        app_pop(app);
        return;
    }
    if (event->role == ROLE_FAVOURITE && menu->game != NONE32) {
        app_toggle_favourite(app, menu->game);
        menu_set_rows(menu, app, menu->panel.focus);
        return;
    }
    switch (panel_input(&menu->panel, app_ui(app), event)) {
    case PANEL_BACK:
    case PANEL_CLOSE:
        app_pop(app);
        break;
    case PANEL_CHOSEN:
        switch (menu->actions[menu->panel.focus]) {
        case ACTION_FAVOURITE:
            app_toggle_favourite(app, menu->game);
            menu_set_rows(menu, app, menu->panel.focus);
            break;
        case ACTION_ABOUT:
            about_open(&app->about, app);
            break;
        case ACTION_QUIT:
            app_ask_quit(app);
            break;
        }
        break;
    default:
        break;
    }
}

static void menu_draw(Screen *screen, Ui *ui)
{
    panel_draw(&((MenuScreen *)screen)->panel, ui);
}

static uint32_t menu_hints(Screen *screen, Hint *hints)
{
    (void)screen;
    hints[0] = (Hint){ROLE_A, 0, "Choose"};
    hints[1] = (Hint){ROLE_B, 0, "Close"};
    return 2;
}

static const ScreenKind menu_kind = {menu_input, menu_draw, menu_hints, NULL, NULL, DARKEN_PANEL};

void menu_open(MenuScreen *menu, App *app, uint32_t game)
{
    memset(menu, 0, sizeof *menu);
    menu->screen.kind = &menu_kind;
    menu->game = game;
    /* Its first rows are about the game (ux.md 2.8), so the panel bears its title. */
    panel_init(&menu->panel, game != NONE32 ? app->catalog.games[game].title : "Menu");
    menu->screen.bounds = menu->panel.bounds;
    menu_set_rows(menu, app, 0);
    app_push(app, &menu->screen);
}
