/* A dialog (ux.md 2.12): centred box over the darkened page, title, one or two sentences, technical
   details behind a "Details" button, 1-3 buttons with the safe one focused. It is an overlay on
   the App's stack; the screen that asked gets the answer (ScreenKind.answer). */
#ifndef ARL_UI_WIDGET_DIALOG_H
#define ARL_UI_WIDGET_DIALOG_H

#include "ui/widget/buttons.h"

typedef struct {
    const char *title, *text;
    const char *details; /* NULL for none */
    const char *buttons[3];
    uint8_t count;
    uint8_t safe;  /* the button focused first */
    int8_t cancel; /* the button that B and a click beside the dialog choose; -1 when they do nothing */
} DialogText;

typedef struct {
    Screen screen; /* first: the overlay on the App's stack */
    DialogText text;
    Buttons buttons;
    bool details_open;
    Screen *asker; /* NULL: the App asked */
    uint8_t question;
    TextLine lines[4], detail_lines[6];
    uint8_t line_count, detail_count;
} Dialog;

void dialog_init(Dialog *dialog, Ui *ui, const DialogText *text, Screen *asker, uint8_t question);

#endif
