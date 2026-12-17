/* Starting a game and coming back (thea1200-frontend.md 3.3, 3.4): the game's launch records in
   the order to try, their checks, the command, what a return code means, the next record.
   LaunchMethod is the table of methods by code; it has one, WHDLoad.

   The UI takes part through the listeners (what: LAUNCH_SHOW, LAUNCH_GIVE_BACK, LAUNCH_TAKE_BACK;
   index: the game) and one call per pass of its main loop:

       launcher_play(launcher, game, clock_ms())   Play: checks, state written, then LAUNCH_SHOW
       launcher_tick(launcher, clock_ms())         every pass; once the launch screen has stood
                                                   its time: LAUNCH_GIVE_BACK, WHDLoad runs (the
                                                   call waits for it), LAUNCH_TAKE_BACK
       launcher->due                               while true the loop wakes every 20 ms

   On LAUNCH_GIVE_BACK the UI gives back screen, pictures, buffers and pad (3.3 step 5); on
   LAUNCH_TAKE_BACK it takes them again and shows Details of the game, focus on Play, with
   launcher->result (step 7). Keys still held then count only once released. */
#ifndef ARL_LOGIC_LAUNCHER_H
#define ARL_LOGIC_LAUNCHER_H

#include "base/log.h"
#include "base/runner.h"
#include "logic/library.h"

typedef enum {
    LAUNCH_STARTED,       /* launcher_play: the launch screen shows, the game follows */
    LAUNCH_FINE,          /* the game ended with its quit key (or Esc during Preload) */
    LAUNCH_WRONG_VERSION, /* not a release its WHDLoad install supports, and no further record */
    LAUNCH_NO_MEMORY,     /* WHDLoad found too little memory; no further record is tried */
    LAUNCH_ERROR,         /* WHDLoad reported error launcher->code, and no further record */
    LAUNCH_AT_ONCE,       /* WHDLoad ended with code 0 within LAUNCH_AT_ONCE_MS, too early for the game to
                             have run, and no further record */
    LAUNCH_NOT_RUN,       /* WHDLoad could not be started */
    LAUNCH_NO_WHDLOAD,    /* WHDLoad is not on the stick */
    LAUNCH_CANT_START,    /* no launch record of a method this front end knows: the catalog's reason */
    LAUNCH_NO_KICKSTARTS, /* every record failed its checks; the first needs a Kickstart
                             (launcher->missing->kickstart) and the stick has no THEA1200/Kickstarts */
    LAUNCH_NO_KICKSTART,  /* ... the first's Kickstart file is not in the THEA1200's Kickstarts */
    LAUNCH_OTHER_KICKSTART, /* ... the file there has another size than the install needs */
    LAUNCH_NO_RTB,        /* ... the .RTB file WHDLoad needs beside it is not there */
    LAUNCH_NO_FILES,      /* every record failed its checks; the first had no drawer or slave */
    LAUNCH_BAD_RECORD,    /* every record failed its checks; the first has characters the Shell
                             would read as commands */
} LaunchResult;

/* The one key that ends every game (user, 2026-12-17): WHDLoad's QuitKey, a raw key code, given
   to every start in place of the slave's own key, and its name on Details and the launch screen. */
enum { LAUNCH_QUIT_KEY = 0x59 };
#define LAUNCH_QUIT_NAME "F10"

/* A return with code 0 sooner than this after WHDLoad started is a start that failed (user,
   2026-12-17: Cannon Soccer and Chrome came back after 795 and 697 ms on the device). */
enum { LAUNCH_AT_ONCE_MS = 1500 };

/* The listeners' what. */
enum { LAUNCH_SHOW, LAUNCH_GIVE_BACK, LAUNCH_TAKE_BACK };

typedef struct {
    Catalog *catalog;
    Library *library;
    State *state;
    Runner *runner;
    Log *log;
    Listeners listeners;
    char stick[256];      /* the stick's root, which the catalog's paths are relative to */
    char kickstarts[128]; /* where WHDLoad looks for Kickstart files: DEVS:Kickstarts */
    bool device_kickstarts; /* the stick has THEA1200/Kickstarts, which ARL/start adds to DEVS: */
    char whdload[256];    /* the WHDLoad found when the launcher opened; "" for none */
    /* The start under way */
    bool due;             /* the launch screen shows until until; launcher_tick starts the game then */
    uint32_t until;
    uint32_t game;
    uint8_t order[255], records, next; /* launch records to try, from the game's first; the next to check */
    uint8_t record;       /* the one that runs */
    const char *program;  /* its command, run in drawer */
    char drawer[256], arguments[512];
    LaunchResult result;  /* of the last start, when LAUNCH_TAKE_BACK is heard */
    int32_t code;         /* WHDLoad's return code */
    char output[128];     /* the file WHDLoad's output goes to: T:arl-whdload.txt */
    char said[120];       /* the last line WHDLoad wrote there, "" for none */
    uint16_t error;       /* the AmigaDOS error that line names ("DOS-Error #219"), 0 for none */
    const Launch *missing; /* LAUNCH_NO_KICKSTART: the record without its Kickstart file */
    uint32_t played, started, returned; /* clock_ms at Play, at WHDLoad's start, at its return */
} Launcher;

/* stick is the stick's root ("PROGDIR:/" on the THEA1200), kickstarts the folder of the
   Kickstart files. Looks for WHDLoad once: ARL/WHDLoad, THEA1200/whdboot/WHDLoad, C:WHDLoad.
   Kickstarts are only the THEA1200's own, in the stick's THEA1200/Kickstarts (the device fills
   it; Amiga Forever's licence does not allow its ROMs there, thea1200-empty-stick.md). */
void launcher_open(Launcher *launcher, Catalog *catalog, Library *library, State *state, Runner *runner, Log *log,
    const char *stick, const char *kickstarts);
/* Play: the game's records in the order to try, the one that worked last time first; the first
   that passes its checks starts. The start is counted and the state saved, the session is
   Details of this game; then the launch screen (LAUNCH_SHOW) for 500 ms, or 2 s with the note
   of a game that does not return. Else the reason, and nothing changes. */
LaunchResult launcher_play(Launcher *launcher, uint32_t game, uint32_t now);
/* Starts the game when the launch screen has stood its time, and waits for it (see above). */
void launcher_tick(Launcher *launcher, uint32_t now);
/* What the game's last start here gave, from the state: LAUNCH_FINE when it never failed. */
LaunchResult launcher_last_result(const Launcher *launcher, uint32_t game);
/* The record that starts, or ran last. */
const Launch *launcher_launch(const Launcher *launcher);

#endif
