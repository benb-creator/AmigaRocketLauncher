/* A row of buttons (ux.md 1.5: surface-hi, focused text with the label in bg) and the Back button,
   the visible "<" of every page with a way back (ux.md 2.13). */
#ifndef ARL_UI_WIDGET_BUTTONS_H
#define ARL_UI_WIDGET_BUTTONS_H

#include "ui/ui.h"

enum { BUTTONS = 4, BUTTON_HEIGHT = 43, BACK_SIZE = 28 };

typedef struct {
    const char *label;
    uint8_t icon; /* in icons-19.fnt before the label, 0 for none */
    bool disabled;
} Button;

typedef struct {
    Button items[BUTTONS];
    Rect bounds[BUTTONS];
    uint8_t count, focus;
    bool active; /* the row has the page's focus */
} Buttons;

/* What an event did to a row or the Back button. */
enum { BUTTONS_IGNORED = -2, BUTTONS_TAKEN = -1 }; /* else: the button chosen */

/* Sets the buttons, the first of them focused; returns the row's width. Place it with buttons_place. */
int buttons_set(Buttons *buttons, const Ui *ui, const Button *items, uint8_t count);
void buttons_place(Buttons *buttons, int x, int y);
/* Left / Right within the row, A, the mouse. Left of the first and Right of the last are ignored,
   so the page can move the focus on. Marks what changed. */
int buttons_input(Buttons *buttons, Ui *ui, const InputEvent *event);
void buttons_set_active(Buttons *buttons, Ui *ui, bool active);
void buttons_draw(const Buttons *buttons, Ui *ui);

typedef struct {
    Rect bounds;
    bool focused;
} BackButton;

void back_place(BackButton *back, int x, int y);
/* A on it or a click: 0 (go back); pointing at it focuses it: BUTTONS_TAKEN. */
int back_input(BackButton *back, Ui *ui, const InputEvent *event);
void back_set_focused(BackButton *back, Ui *ui, bool focused);
void back_draw(const BackButton *back, Ui *ui);

#endif
