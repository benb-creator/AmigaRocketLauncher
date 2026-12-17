/* The App (thea1200-frontend.md 5.1, 5.3): owns the logic and UI objects and the stack of screens,
   and runs the main loop, which sleeps in the system's Wait between passes. */
#ifndef ARL_UI_APP_H
#define ARL_UI_APP_H

#include "logic/launcher.h"
#include "ui/cache.h"
#include "ui/display.h"
#include "ui/screen/about.h"
#include "ui/screen/details.h"
#include "ui/screen/launch.h"
#include "ui/screen/library.h"
#include "ui/screen/menu.h"
#include "ui/screen/message.h"
#include "ui/screen/reader.h"
#include "ui/widget/dialog.h"
#include "ui/widget/hints.h"

#include <stdio.h>

/* What main hands over. */
typedef struct {
    const DisplayKind *const *displays; /* in the order to try, ending with NULL */
    InputSource *input;
    const char *folder;   /* the ARL folder: catalog/, ui/, state/ */
    uint32_t free_memory; /* bytes free when arl started */
    const char *system;   /* what main found, for the log */
    /* A message in the system's font, when ARL's fonts are missing; waits for the button. */
    void (*alert)(const char *headline, const char *text, const char *button);
    FILE *console;        /* for the one line when there is no screen */
} AppSetup;

enum { APP_STACK = 6 };

/* Times of thea1200-frontend.md 1.5 for log.txt: from the input to the changed pixels on the screen
   (a focus move, a row scroll as a cut, a frame of a slide, a page opened), and from a page opened
   to its tiles shown. */
enum { TIME_FOCUS, TIME_SCROLL, TIME_FRAME, TIME_OPEN, TIME_TILES, TIMES };

typedef struct {
    uint32_t count, total, most;
} Timing;

typedef struct App {
    AppSetup setup;
    Mem *mem;
    Log log;
    char state_folder[256];
    Display display;
    Canvas canvas;
    Fonts fonts;
    Ui ui;
    Input input;
    HintBar hints;
    Catalog catalog;
    State state;
    Library library;
    Runner runner;
    Launcher launcher;
    bool catalog_open, library_open, cache_open;
    uint32_t held;  /* bytes of fonts, screen and tiles: what app_give_back frees before a game, which the
                       memory check of a game from an archive counts on (launcher->spare) */
    PictureCache cache;
    LibraryScreen library_screen;
    Screen *stack[APP_STACK];
    uint8_t depth;
    MessageScreen message;
    DetailsScreen details;
    ReaderScreen reader;
    MenuScreen menu;
    AboutScreen about;
    LaunchScreen launch;
    Dialog dialog;
    bool running;
    int code;
    /* For the log: passes of the loop since started, and those with nothing to do (idle, the task
       sleeps between them: 2 a second, 50 with a pad). */
    uint32_t passes, idle, started;
    bool animating; /* set by the top screen's tick while it moves: the loop wakes every 20 ms */
    Timing times[TIMES];
    uint8_t timing; /* TIME_ this pass is measured for, TIMES for none */
    uint32_t pass;  /* clock_ms when the pass took its input */
} App;

/* Opens fonts, screen and catalog and shows the first page; false when it can't, with the
   AmigaDOS return code in app->code (10: no screen of 1280×720, 20 otherwise). */
bool app_open(App *app, Mem *mem, const AppSetup *setup);
/* One pass of the loop: sleeps at most ms, takes the input, draws what changed. */
void app_step(App *app, uint32_t ms);
/* Whether the loop should wake soon: a pad to read, a key held, a screen that is busy. */
bool app_busy(const App *app);
void app_close(App *app);
/* app_open, the loop until Quit, app_close; returns the AmigaDOS return code. */
int app_run(App *app, Mem *mem, const AppSetup *setup);

Ui *app_ui(App *app);
Screen *app_top(const App *app);
/* Replaces the stack with page. */
void app_set_page(App *app, Screen *page);
void app_push(App *app, Screen *overlay);
void app_pop(App *app);
/* Details of game over the page: A on a game in the Library. Back pops it. */
void app_show_details(App *app, uint32_t game);
/* The Menu panel over the top screen (MENU); game: the one its first row is about, NONE32 for none. */
void app_open_menu(App *app, uint32_t game);
/* Adds the game to the favourites or takes it out, and saves the state (Ctrl+D, Details, Menu). */
void app_toggle_favourite(App *app, uint32_t game);
/* This pass is measured as what, from its input to its pixels on the screen. */
void app_time(App *app, uint8_t what);
void app_add_time(App *app, uint8_t what, uint32_t ms);
/* Opens a dialog for asker (NULL: the App itself); the answer goes to its ScreenKind.answer. */
void app_ask(App *app, Screen *asker, uint8_t question, const DialogText *text);
void app_answer(App *app, Screen *asker, uint8_t question, int button);
/* "Quit to Workbench?" (Ctrl+Q, the Menu). */
void app_ask_quit(App *app);
void app_quit(App *app, int code);
/* A message page, e.g. when the stick can't be read while browsing. */
void app_show_message(App *app, MessageKind kind, const char *details, uint32_t number);
/* Try again: closes the catalog and opens it anew. */
void app_retry(App *app);
/* Draws the changed rectangles and copies them to the screen. */
void app_redraw(App *app);

#endif
