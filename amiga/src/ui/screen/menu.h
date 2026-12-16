/* The Menu panel (thea1200-frontend.md 1.1; ux.md 2.8): Add to / Remove from favourites for the
   game it was opened on, About, Quit to Workbench (asks), and the note when the state can't be
   saved. */
#ifndef ARL_UI_SCREEN_MENU_H
#define ARL_UI_SCREEN_MENU_H

#include "ui/widget/panel.h"

typedef struct {
    Screen screen; /* first */
    Panel panel;
    uint32_t game; /* NONE32 for none */
    uint8_t actions[3];
} MenuScreen;

struct App;
/* Pushes the panel; game is the one its first row is about, NONE32 for none. */
void menu_open(MenuScreen *menu, struct App *app, uint32_t game);

#endif
