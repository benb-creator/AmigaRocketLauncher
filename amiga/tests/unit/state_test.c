#define _POSIX_C_SOURCE 200809L

#include "check.h"

#include "base/be.h"
#include "logic/state.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

/* The state file of stick-catalog.md 9, written by arl-store's tests; its catalog's created. */
#define FIXTURE "tests/fixtures/state/state.dat"
#define CREATED 0x5C159580u

static uint32_t read_file(const char *path, uint8_t *data, uint32_t size)
{
    FILE *f = fopen(path, "rb");
    CHECK(f != NULL);
    if (!f)
        return 0;
    uint32_t got = (uint32_t)fread(data, 1, size, f);
    fclose(f);
    return got;
}

static void write_file(const char *path, const uint8_t *data, uint32_t size)
{
    FILE *f = fopen(path, "wb");
    CHECK(f != NULL);
    if (f) {
        CHECK(fwrite(data, 1, size, f) == size);
        fclose(f);
    }
}

/* An empty folder in the tests' folder; returns its path. */
static const char *folder(const char *name)
{
    static char path[512];
    snprintf(path, sizeof path, "%s", test_path(name));
    mkdir(path, 0755);
    return path;
}

static const char *in(const char *dir, const char *name)
{
    static char path[600];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    return path;
}

void test_state_reads_the_fixture(void)
{
    const char *dir = folder("state-fixture");
    uint8_t data[256];
    uint32_t size = read_file(FIXTURE, data, sizeof data);
    write_file(in(dir, "state.dat"), data, size);
    Mem mem;
    mem_init(&mem, 1 << 20);
    State state;
    state_open(&state, &mem, dir, CREATED);
    CHECK(state.fits);
    CHECK(state.last_start == 3);
    CHECK(state.session.tree == 2 && state.session.category == 4 && !state.session.all);
    CHECK(state.session.screen == SCREEN_DETAILS && state.session.focused_category == NONE16);
    CHECK(state.session.focused_game == 103);
    CHECK(state.count == 3);
    StateGame fodder = state_game(&state, 103), zool = state_game(&state, 106), agony = state_game(&state, 101);
    CHECK(fodder.last_start == 3 && fodder.starts == 2 && fodder.flags == STATE_FAVOURITE_CHANGED);
    CHECK(fodder.result == 0 && fodder.launch == 1);
    CHECK(zool.last_start == 1 && zool.starts == 1 && zool.flags == 0 && zool.result == 109 && zool.launch == 0);
    CHECK(agony.last_start == 0 && agony.flags == (STATE_FAVOURITE_CHANGED | STATE_FAVOURITE));
    CHECK(agony.launch == STATE_NO_LAUNCH);
    StateGame none = state_game(&state, 999);
    CHECK(none.id == 999 && none.last_start == 0 && none.flags == 0 && none.launch == STATE_NO_LAUNCH);
    state_close(&state);

    /* Another catalog: the records stay, the session does not fit. */
    state_open(&state, &mem, dir, CREATED + 1);
    CHECK(!state.fits && state.count == 3);
    state_close(&state);
    CHECK(mem.used == 0);
}

void test_state_round_trip(void)
{
    const char *dir = folder("state-round");
    Mem mem;
    mem_init(&mem, 1 << 20);
    State state;
    state_open(&state, &mem, dir, 77);
    CHECK(state.count == 0 && state.last_start == 0 && !state.fits);
    /* More records than the first block holds, in no order. */
    for (uint32_t i = 0; i < 40; i++)
        CHECK(state_add_start(&state, (i * 7919) % 1000 + 1, (uint8_t)(i % 3)));
    CHECK(state_set_favourite(&state, 5000, true));
    CHECK(state_set_favourite(&state, 8, false));
    CHECK(state_set_result(&state, 8, 1, 101, 205));
    CHECK(state_set_result(&state, 9, 0, 300, 0));
    Session session = {6, 12, NONE16, 103, 1, SCREEN_DETAILS};
    state_set_session(&state, &session);
    CHECK(state_save(&state));
    CHECK(!state.unwritable);
    CHECK(access(in(dir, "state.new"), F_OK) != 0);
    uint32_t count = state.count, last = state.last_start;
    state_close(&state);

    state_open(&state, &mem, dir, 77);
    CHECK(state.fits && state.count == count && state.last_start == last && last == 40);
    for (uint32_t i = 1; i < state.count; i++)
        CHECK(state.games[i - 1].id < state.games[i].id);
    CHECK(state.session.tree == 6 && state.session.category == 12 && state.session.all == 1);
    CHECK(state.session.screen == SCREEN_DETAILS && state.session.focused_game == 103);
    CHECK(state_game(&state, 5000).flags == (STATE_FAVOURITE_CHANGED | STATE_FAVOURITE));
    StateGame eight = state_game(&state, 8);
    CHECK(eight.flags == STATE_FAVOURITE_CHANGED && eight.result == 101 && eight.launch == 1 && eight.error == 205);
    CHECK(state_game(&state, 9).result == 255);
    StateGame first = state_game(&state, 1);
    CHECK(first.last_start == 1 && first.starts == 1 && first.launch == 0);
    state_close(&state);
    CHECK(mem.used == 0);
}

void test_state_torn_file_falls_back_to_the_new_one(void)
{
    const char *dir = folder("state-torn");
    uint8_t data[256];
    uint32_t size = read_file(FIXTURE, data, sizeof data);
    /* Power went off after state.new was written and before it replaced state.dat, which is
       half written from an earlier save. */
    write_file(in(dir, "state.new"), data, size);
    write_file(in(dir, "state.dat"), data, size / 2);
    Mem mem;
    mem_init(&mem, 1 << 20);
    State state;
    state_open(&state, &mem, dir, CREATED);
    CHECK(state.count == 3 && state.last_start == 3 && state.fits);
    /* The next save puts a sound state.dat in place and takes state.new away. */
    CHECK(state_add_start(&state, 106, 0));
    CHECK(state_save(&state));
    CHECK(access(in(dir, "state.new"), F_OK) != 0);
    state_close(&state);
    state_open(&state, &mem, dir, CREATED);
    CHECK(state.last_start == 4 && state_game(&state, 106).starts == 2);
    state_close(&state);
}

void test_state_unsound_files_give_an_empty_state(void)
{
    const char *dir = folder("state-bad");
    uint8_t data[256], bad[256];
    uint32_t size = read_file(FIXTURE, data, sizeof data);
    Mem mem;
    mem_init(&mem, 1 << 20);
    State state;
    /* Each fault on its own, in state.dat; state.new is missing. */
    for (int fault = 0; fault < 7; fault++) {
        memcpy(bad, data, size);
        uint32_t length = size;
        switch (fault) {
        case 0: bad[40]++; break;                          /* checksum */
        case 1: bad[0] = 'X'; break;                       /* magic */
        case 2: set_be16(bad + 4, 2); break;               /* major version */
        case 3: length = size + 16; memset(bad + size, 0, 16); break; /* size */
        case 4: set_be32(bad + 28, 1000); break;           /* more records than the file holds */
        case 5: set_be16(bad + 26, 8); break;              /* records shorter than those of 1.0 */
        case 6: length = 20; break;                        /* shorter than the header */
        }
        if (fault >= 4) {
            uint32_t sum = 0;
            for (uint32_t i = 16; i < length; i++)
                sum += bad[i];
            set_be32(bad + 12, sum);
        }
        write_file(in(dir, "state.dat"), bad, length);
        state_open(&state, &mem, dir, CREATED);
        CHECK(state.count == 0 && state.last_start == 0 && !state.fits);
        CHECK(state.session.category == NONE16 && state.session.focused_game == 0);
        state_close(&state);
    }
    /* A later minor version with longer records and a longer session still reads. */
    uint8_t later[512] = {0};
    memcpy(later, data, 32);
    set_be16(later + 6, 3);
    set_be16(later + 24, 20);
    set_be16(later + 26, 24);
    memcpy(later + 32, data + 32, 16);
    for (int i = 0; i < 3; i++)
        memcpy(later + 52 + 24 * i, data + 48 + 16 * i, 16);
    uint32_t length = 52 + 3 * 24, sum = 0;
    set_be32(later + 8, length);
    for (uint32_t i = 16; i < length; i++)
        sum += later[i];
    set_be32(later + 12, sum);
    write_file(in(dir, "state.dat"), later, length);
    state_open(&state, &mem, dir, CREATED);
    CHECK(state.count == 3 && state_game(&state, 106).result == 109 && state.session.focused_game == 103);
    state_close(&state);
    CHECK(mem.used == 0);
}

void test_state_save_fails_without_its_folder(void)
{
    Mem mem;
    mem_init(&mem, 1 << 20);
    State state;
    state_open(&state, &mem, test_path("no-such-folder"), 1);
    CHECK(state_set_favourite(&state, 1, true));
    CHECK(!state_save(&state));
    CHECK(state.unwritable);
    /* The change stays in memory. */
    CHECK(state_game(&state, 1).flags & STATE_FAVOURITE);
    state_close(&state);

    /* Without memory for a record the change is refused, and nothing breaks. */
    mem_init(&mem, 0);
    state_open(&state, &mem, test_path("no-such-folder"), 1);
    CHECK(!state_add_start(&state, 1, 0));
    CHECK(state.last_start == 0);
    state_close(&state);
}
