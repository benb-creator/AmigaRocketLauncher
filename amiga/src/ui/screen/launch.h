/* The launch screen (thea1200-frontend.md 3.3 step 4; ux.md 2.7): the cover in the centre, the
   title, the keys that end the game and change its disk, or the note that leaving it restarts the
   THEA1200. It stands while Launcher counts down; then the game runs. */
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
} LaunchScreen;

/* The note of a game that does not return (stick-catalog.md 5). */
#define LAUNCH_NOTE "Leaving this game restarts the THEA1200: HOME \x9B Start Workbench, then ARL starts again."

/* "Back to ARL: F10 · Next disk: F9" for launch. A slave without a quit key of its own gets F10
   (thea1200-frontend.md A, B06). */
void launch_keys(char *keys, uint32_t size, const Launch *launch);

struct App;
/* For the record launcher_launch names; cover: COVER_W × COVER_H or NULL. */
void launch_init(LaunchScreen *launch, struct App *app, const uint16_t *cover);

#endif
