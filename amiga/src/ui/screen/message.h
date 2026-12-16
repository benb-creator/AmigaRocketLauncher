/* A full page with headline, one sentence and buttons, when the front end can't show games
   (thea1200-frontend.md 3.6, ux.md 2.10): no game list, a damaged one, the stick can't be read,
   not enough memory. B never leaves it; its buttons quit or try again. */
#ifndef ARL_UI_SCREEN_MESSAGE_H
#define ARL_UI_SCREEN_MESSAGE_H

#include "ui/widget/buttons.h"

typedef enum {
    MESSAGE_NO_CATALOG,  /* absent, incomplete, or of another major version */
    MESSAGE_DAMAGED,     /* details: the file and the fault */
    MESSAGE_UNREADABLE,  /* the stick can't be read while browsing */
    MESSAGE_NO_MEMORY,   /* number: bytes free at start */
    MESSAGE_GAMES,       /* number: games on the stick; the page until the Library is there */
} MessageKind;

typedef struct {
    Screen screen; /* first: the page on the App's stack */
    uint8_t kind, icon;
    const char *headline;
    char text[200], details[160];
    uint8_t actions[3];
    Buttons buttons;
    bool details_open;
    TextLine lines[4], detail_lines[4];
    uint8_t line_count, detail_count;
} MessageScreen;

void message_init(MessageScreen *message, Ui *ui, MessageKind kind, const char *details, uint32_t number);

#endif
