#include "logic/state.h"

#include "base/be.h"
#include "base/file.h"

#include <stdlib.h>
#include <string.h>

enum { HEADER_SIZE = 32, SESSION_SIZE = 16, GAME_SIZE = 16 };

static int state_game_order(const void *a, const void *b)
{
    uint32_t x = ((const StateGame *)a)->id, y = ((const StateGame *)b)->id;
    return (x > y) - (x < y);
}

/* The position of id in games, or where it belongs. */
static uint32_t state_find(const State *state, uint32_t id)
{
    uint32_t low = 0, high = state->count;
    while (low < high) {
        uint32_t middle = low + (high - low) / 2;
        if (state->games[middle].id < id)
            low = middle + 1;
        else
            high = middle;
    }
    return low;
}

/* The record of id, made when missing; NULL when there is no memory for it. */
static StateGame *state_record(State *state, uint32_t id)
{
    uint32_t at = state_find(state, id);
    if (at < state->count && state->games[at].id == id)
        return &state->games[at];
    if (state->count == state->capacity) {
        uint32_t capacity = state->capacity * 2 + 16;
        StateGame *games = capacity < UINT32_MAX / sizeof *games ? mem_alloc(state->mem, capacity * sizeof *games) : NULL;
        if (!games)
            return NULL;
        if (state->count)
            memcpy(games, state->games, state->count * sizeof *games);
        mem_free(state->mem, state->games);
        state->games = games;
        state->capacity = capacity;
    }
    memmove(&state->games[at + 1], &state->games[at], (state->count - at) * sizeof *state->games);
    state->count++;
    state->games[at] = (StateGame){.id = id, .launch = STATE_NO_LAUNCH};
    return &state->games[at];
}

/* Takes a sound file: magic, major version, size and checksum fit, and its parts lie inside.
   Fields and records of a later minor version are passed over. */
static bool state_parse(State *state, const uint8_t *data, uint32_t size)
{
    if (size < HEADER_SIZE || memcmp(data, "ARLS", 4) != 0 || be16(data + 4) != 1 || be32(data + 8) != size)
        return false;
    uint32_t sum = 0;
    for (uint32_t i = 16; i < size; i++)
        sum += data[i];
    uint32_t session_size = be16(data + 24), game_size = be16(data + 26), count = be32(data + 28);
    uint32_t games_at = HEADER_SIZE + session_size;
    if (sum != be32(data + 12) || session_size < SESSION_SIZE || game_size < GAME_SIZE || games_at > size
        || count > (size - games_at) / game_size)
        return false;
    StateGame *games = mem_alloc(state->mem, (count + 16) * sizeof *games);
    if (!games)
        return false;
    uint32_t kept = 0;
    for (uint32_t i = 0; i < count; i++) {
        const uint8_t *r = data + games_at + i * game_size;
        /* Id 0 is "no game" in the session; such a record could never be found. */
        if (be32(r) != 0)
            games[kept++] = (StateGame){be32(r), be32(r + 4), be16(r + 8), r[10] & 3, r[11], r[12], be16(r + 13)};
    }
    qsort(games, kept, sizeof *games, state_game_order);
    state->count = 0;
    for (uint32_t i = 0; i < kept; i++) {
        if (state->count == 0 || games[state->count - 1].id != games[i].id)
            games[state->count++] = games[i];
    }
    state->games = games;
    state->capacity = count + 16;
    const uint8_t *s = data + HEADER_SIZE;
    state->fits = be32(data + 16) == state->created;
    state->last_start = be32(data + 20);
    state->session = (Session){be16(s), be16(s + 2), be16(s + 6), be32(s + 8), s[4] == 1,
        s[5] == 1 ? SCREEN_DETAILS : SCREEN_LIBRARY};
    return true;
}

static bool state_read(State *state, const char *path)
{
    File file;
    if (!file_open(&file, path))
        return false;
    uint8_t *data = file.size >= HEADER_SIZE ? mem_alloc(state->mem, file.size) : NULL;
    bool sound = data && file_read(&file, 0, data, file.size) && state_parse(state, data, file.size);
    file_close(&file);
    mem_free(state->mem, data);
    return sound;
}

void state_open(State *state, Mem *mem, const char *folder, uint32_t created)
{
    memset(state, 0, sizeof *state);
    state->mem = mem;
    state->created = created;
    state->session = (Session){.category = NONE16, .focused_category = NONE16};
    bool named = file_join(state->path, sizeof state->path, folder, "state.dat")
        && file_join(state->tmp, sizeof state->tmp, folder, "state.new");
    if (named && (state_read(state, state->path) || state_read(state, state->tmp)))
        return;
    state->games = mem_alloc(mem, 16 * sizeof *state->games);
    state->capacity = state->games ? 16 : 0;
}

void state_close(State *state)
{
    mem_free(state->mem, state->games);
    state->games = NULL;
    state->count = state->capacity = 0;
}

bool state_save(State *state)
{
    uint32_t size = HEADER_SIZE + SESSION_SIZE + state->count * GAME_SIZE;
    uint8_t *data = mem_alloc(state->mem, size);
    bool saved = data != NULL;
    if (saved) {
        memset(data, 0, size);
        memcpy(data, "ARLS", 4);
        set_be16(data + 4, 1);
        set_be16(data + 6, 1);
        set_be32(data + 8, size);
        set_be32(data + 16, state->created);
        set_be32(data + 20, state->last_start);
        set_be16(data + 24, SESSION_SIZE);
        set_be16(data + 26, GAME_SIZE);
        set_be32(data + 28, state->count);
        uint8_t *s = data + HEADER_SIZE;
        const Session *session = &state->session;
        set_be16(s, session->tree);
        set_be16(s + 2, session->category);
        s[4] = session->all;
        s[5] = session->screen;
        set_be16(s + 6, session->focused_category);
        set_be32(s + 8, session->focused_game);
        for (uint32_t i = 0; i < state->count; i++) {
            uint8_t *r = s + SESSION_SIZE + i * GAME_SIZE;
            const StateGame *game = &state->games[i];
            set_be32(r, game->id);
            set_be32(r + 4, game->last_start);
            set_be16(r + 8, game->starts);
            r[10] = game->flags;
            r[11] = game->result;
            r[12] = game->launch;
            set_be16(r + 13, game->error);
        }
        uint32_t sum = 0;
        for (uint32_t i = 16; i < size; i++)
            sum += data[i];
        set_be32(data + 12, sum);
        saved = state->path[0] && file_replace(state->path, state->tmp, data, size);
        mem_free(state->mem, data);
    }
    state->unwritable = !saved;
    return saved;
}

StateGame state_game(const State *state, uint32_t id)
{
    uint32_t at = state_find(state, id);
    if (at < state->count && state->games[at].id == id)
        return state->games[at];
    return (StateGame){.id = id, .launch = STATE_NO_LAUNCH};
}

bool state_set_favourite(State *state, uint32_t id, bool favourite)
{
    StateGame *game = state_record(state, id);
    if (game)
        game->flags = STATE_FAVOURITE_CHANGED | (favourite ? STATE_FAVOURITE : 0);
    return game != NULL;
}

bool state_add_start(State *state, uint32_t id, uint8_t launch)
{
    StateGame *game = state_record(state, id);
    if (!game)
        return false;
    game->last_start = ++state->last_start;
    if (game->starts < UINT16_MAX)
        game->starts++;
    game->result = 0;
    game->error = 0;
    game->launch = launch;
    return true;
}

bool state_set_result(State *state, uint32_t id, uint8_t launch, int32_t code, uint16_t error)
{
    StateGame *game = state_record(state, id);
    if (game) {
        game->result = code >= 0 && code < 255 ? (uint8_t)code : 255;
        game->error = error;
        game->launch = launch;
    }
    return game != NULL;
}

void state_set_session(State *state, const Session *session)
{
    state->session = *session;
}
