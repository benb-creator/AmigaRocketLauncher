/* What the user did on the THEA1200: favourites, starts, results and the session, in
   ARL/state/state.dat (stick-catalog.md 8, thea1200-frontend.md 3.7). Never an error for the user:
   a file that is not sound is passed over. */
#ifndef ARL_LOGIC_STATE_H
#define ARL_LOGIC_STATE_H

#include "base/mem.h"

enum { SCREEN_LIBRARY, SCREEN_DETAILS };
enum { STATE_FAVOURITE_CHANGED = 1, STATE_FAVOURITE = 2 };
enum { STATE_NO_LAUNCH = 255 };
/* Results of starts that failed before or without WHDLoad's own code (stick-catalog.md 8), which
   WHDLoad itself never returns: WHDLoad ended with code 0 too early to have run the game; the
   game's archive could not be unpacked; the unpacked archive has no such slave. */
enum { STATE_AT_ONCE = 1, STATE_NOT_UNPACKED = 2, STATE_NO_SLAVE = 3 };

/* Where the user was. */
typedef struct {
    uint16_t tree;
    uint16_t category;         /* NONE16 at the top of the tree */
    uint16_t focused_category; /* NONE16 when a game, or nothing, has the focus */
    uint32_t focused_game;     /* game id, 0 for none */
    uint8_t all;               /* 1 inside the "All" tile of category */
    uint8_t screen;            /* SCREEN_LIBRARY or SCREEN_DETAILS */
} Session;

/* One game the user started or changed here. */
typedef struct {
    uint32_t id;
    uint32_t last_start; /* number of its last start, 0 when never started here */
    uint16_t starts;
    uint8_t flags;       /* STATE_FAVOURITE_CHANGED, STATE_FAVOURITE */
    uint8_t result;      /* of the last start: 0 fine, STATE_ codes, else WHDLoad's return code, 255 for more */
    uint8_t launch;      /* its launch record that started last, from 0; STATE_NO_LAUNCH for none */
    uint16_t error;      /* the AmigaDOS error WHDLoad named for the last start, 0 for none (state 1.1) */
} StateGame;

typedef struct {
    Mem *mem;
    char path[256], tmp[256]; /* state.dat and state.new */
    uint32_t created;         /* of the catalog in use; written with the state */
    bool fits;                /* the file was written with this catalog, so its session applies */
    bool unwritable;          /* the last save failed: "Can't save to the stick" */
    uint32_t last_start;      /* every start gets the next number */
    Session session;
    StateGame *games;         /* by id, ascending */
    uint32_t count, capacity;
} State;

/* Reads folder/state.dat if it is sound, else folder/state.new, else starts empty. created is
   that of the catalog in use. */
void state_open(State *state, Mem *mem, const char *folder, uint32_t created);
void state_close(State *state);
/* Writes the whole state as state.new and puts it in place of state.dat. */
bool state_save(State *state);
/* The game's record; one with no start and no change when it has none. */
StateGame state_game(const State *state, uint32_t id);
/* The changes return false when there is no memory for a new record. */
bool state_set_favourite(State *state, uint32_t id, bool favourite);
/* Counts a start of launch record launch: the next start number, result fine until set. */
bool state_add_start(State *state, uint32_t id, uint8_t launch);
/* The result of the last start, which ran launch record launch: WHDLoad's return code or
   STATE_AT_ONCE, and the AmigaDOS error its message named (0 for none). */
bool state_set_result(State *state, uint32_t id, uint8_t launch, int32_t code, uint16_t error);
void state_set_session(State *state, const Session *session);

#endif
