/* The launch screen (thea1200-frontend.md 3.3 step 4; ux.md 2.7): the cover in the centre, the
   title, the keys that end the game and change its disk, or the note that leaving it restarts the
   THEA1200, and for a game from an archive how far it is unpacked. It stands while Launcher counts
   down and unpacks; then the game runs. */
#ifndef ARL_UI_SCREEN_LAUNCH_H
#define ARL_UI_SCREEN_LAUNCH_H

#include "logic/launcher.h"
#include "ui/ui.h"

typedef struct {
    Screen screen; /* first */
    const uint16_t *cover; /* Details' cover; NULL: a plate */
    const char *title;
    char keys[160];
    bool stays;            /* the game does not return */
    const Launcher *launcher;
    bool archive;          /* the game is unpacked first */
    uint32_t size;         /* bytes of its files; 0 when not known: no bar */
    char progress[64];     /* "Unpacking 0.6 of 1.2 MB" */
    int16_t progress_y;
} LaunchScreen;

/* The note of a game that does not return (stick-catalog.md 5): the case's HOME button ends the
   Workbench session without pad or power switch (thea1200-route-b.md 11.3). */
#define LAUNCH_NOTE "To leave this game, hold HOME on the side of the THEA1200 for 2 s, then restart Workbench."

/* "Back to ARL: F10 · Next disk: F9" for launch: the one quit key of every game (LAUNCH_QUIT_KEY). */
void launch_keys(char *keys, uint32_t size, const Launch *launch);

struct App;
/* For the record launcher_launch names; cover: COVER_W × COVER_H or NULL. */
void launch_init(LaunchScreen *launch, struct App *app, const uint16_t *cover);
/* Follows launcher->progress (LAUNCH_PROGRESS). */
void launch_set_progress(LaunchScreen *launch, Ui *ui);

#endif
