/* A side panel (ux.md 2.3, 2.8; thea1200-frontend.md 1.3): opaque surface at the right, the Back
   button and title, then rows; the View and Menu panels fill it. */
#ifndef ARL_UI_WIDGET_PANEL_H
#define ARL_UI_WIDGET_PANEL_H

#include "ui/widget/buttons.h"

enum { PANEL_WIDTH = 400, PANEL_ROWS = 16, ROW_HEIGHT = 43 };
enum { ROW_DISABLED = 1, ROW_TICKED = 2, ROW_MORE = 4 /* opens a list of its own */ };

typedef struct {
    const char *label;
    uint8_t icon; /* in icons-19.fnt, 0 for none */
    uint8_t flags;
} PanelRow;

typedef enum {
    PANEL_IGNORED,
    PANEL_TAKEN,  /* the focus moved */
    PANEL_CHOSEN, /* A on the row Panel.focus */
    PANEL_BACK,   /* B, Left, or the Back button: back one level, or close at the top */
    PANEL_CLOSE,  /* a click outside the panel */
} PanelAction;

typedef struct {
    Rect bounds;
    const char *title;
    const char *note; /* a line under the rows, e.g. "Can't save to the stick"; NULL for none */
    PanelRow rows[PANEL_ROWS];
    uint8_t count, focus, top; /* top: the first row shown */
    BackButton back;           /* has the focus instead of a row when focused */
} Panel;

void panel_init(Panel *panel, const char *title);
/* The rows of a list, focus on row focus. */
void panel_set_rows(Panel *panel, Ui *ui, const PanelRow *rows, uint8_t count, uint8_t focus);
/* ux.md 5, "View panel, Menu": Up / Down, Up from the first row to the Back button, L / R first and
   last row, A, B, Left; pointing focuses. Other roles are the owner's. */
PanelAction panel_input(Panel *panel, Ui *ui, const InputEvent *event);
void panel_draw(const Panel *panel, Ui *ui);

#endif
