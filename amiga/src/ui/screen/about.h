/* About (thea1200-frontend.md 1.1): version of the front end, date and size of the game list,
   and the notes the licences ask for. */
#ifndef ARL_UI_SCREEN_ABOUT_H
#define ARL_UI_SCREEN_ABOUT_H

#include "ui/widget/buttons.h"
#include "ui/widget/text.h"

enum { ABOUT_NOTES = 4 };

typedef struct {
    Screen screen; /* first */
    BackButton back;
    char version[80], list[80];
    TextBlock notes[ABOUT_NOTES];
    TextLine lines[ABOUT_NOTES][4];
} AboutScreen;

struct App;
void about_open(AboutScreen *about, struct App *app);

#endif
