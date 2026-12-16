#include "ui/screen/view.h"

#include "ui/app.h"

static void view_input(Screen *screen, App *app, const InputEvent *event)
{
    ViewPanel *view = (ViewPanel *)screen;
    if (event->role == ROLE_X) {
        app_pop(app);
        return;
    }
    switch (panel_input(&view->panel, app_ui(app), event)) {
    case PANEL_CHOSEN:
        app_pop(app);
        library_screen_open_tree(view->owner, view->trees[view->panel.focus]);
        break;
    case PANEL_BACK:
    case PANEL_CLOSE:
        app_pop(app);
        break;
    default:
        break;
    }
}

static void view_draw(Screen *screen, Ui *ui)
{
    panel_draw(&((ViewPanel *)screen)->panel, ui);
}

static uint32_t view_hints(Screen *screen, Hint *hints)
{
    ViewPanel *view = (ViewPanel *)screen;
    hints[0] = (Hint){ROLE_A, 0, view->panel.back.focused ? "Close" : "Open"};
    hints[1] = (Hint){ROLE_B, 0, "Close"};
    return 2;
}

static const ScreenKind view_kind = {view_input, view_draw, view_hints, NULL, NULL, DARKEN_PANEL};

void view_open(ViewPanel *view, App *app, LibraryScreen *owner)
{
    const Library *library = &app->library;
    PanelRow rows[PANEL_ROWS];
    uint8_t count = 0, focus = 0;
    panel_init(&view->panel, "Browse by");
    for (uint32_t i = 0; i < library->list_count && count < PANEL_ROWS; i++) {
        uint16_t tree = library->listed[i];
        focus = tree == library->tree ? count : focus;
        view->trees[count] = tree;
        rows[count++] = (PanelRow){library->catalog->trees[tree].name, 0, tree == library->tree ? ROW_TICKED : 0};
    }
    panel_set_rows(&view->panel, app_ui(app), rows, count, focus);
    view->screen.kind = &view_kind;
    view->screen.bounds = view->panel.bounds;
    view->owner = owner;
    app_push(app, &view->screen);
}
