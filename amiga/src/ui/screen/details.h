/* The page of one game (thea1200-frontend.md 1.1, 1.2, 3.5; ux.md 2.5): the Back button and the
   path it leads to, cover, title, fact line, chips, description with its credit, Play and
   Favourite; directly below them why the last start failed, then the key line or the note of a
   game that does not return, and the source line. App pushes it over the Library
   (app_show_details); Back pops it. */
#ifndef ARL_UI_SCREEN_DETAILS_H
#define ARL_UI_SCREEN_DETAILS_H

#include "logic/launcher.h"
#include "ui/widget/buttons.h"
#include "ui/widget/text.h"

/* The detail cover (stick-catalog.md 7), also on the launch screen. */
enum { COVER_W = 224, COVER_H = 280, DETAILS_CHIPS = 6 };

typedef struct {
    Screen screen; /* first: the page on the App's stack */
    uint32_t game;
    const Library *library;
    char *text;      /* the description; NULL for none */
    uint16_t *cover; /* COVER_W × COVER_H in the processor's byte order; NULL: a plate with the title */
    BackButton back;
    Buttons buttons; /* Play, Favourite */
    uint8_t focus;   /* the Back button, the description (only when cut), the buttons */
    TextBlock title, description, note; /* note: why it can't start */
    TextLine title_lines[2], description_lines[6], note_lines[2];
    char path[160], facts[160], keys[160], source[160], failure[160], technical[160];
    char chips[DETAILS_CHIPS][24];
    uint8_t chip_count;
    bool stays;      /* its game does not return: the note of stick-catalog.md 5 takes the key line's place */
    int16_t facts_y, chips_y, credit_y, below_y; /* below_y: the first line under the buttons */
} DetailsScreen;

struct App;
/* A cover of COVER_W × COVER_H with its top left corner at x, y; NULL: a plate with the title. */
void cover_draw(Ui *ui, const uint16_t *cover, const char *title, int x, int y);
/* Reads description and cover, lays the page out; the focus on Play, or on Favourite when the
   game can't start. The failure line tells the game's last start here. */
void details_show(DetailsScreen *details, struct App *app, uint32_t game);
/* Before a game: the cover goes (3.3 step 5). */
void details_give_back(DetailsScreen *details, Mem *mem);
/* After a game: the cover again, the start's result, the focus on Play (3.3 step 7). */
void details_take_back(DetailsScreen *details, struct App *app);
/* What a start that did not happen or failed gives, for the failure line: WHDLoad's code and the
   AmigaDOS error its message named (0 for none). */
void details_set_result(DetailsScreen *details, struct App *app, LaunchResult result, int32_t code, uint16_t error);
void details_close(DetailsScreen *details, Mem *mem);

#endif
