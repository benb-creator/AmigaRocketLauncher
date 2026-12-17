#define _POSIX_C_SOURCE 200809L

#include "check.h"

#include "base/be.h"
#include "host/run_fake.h"
#include "logic/launcher.h"

#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

/* The sample catalog of stick-catalog.md 9 on a stick in the tests' folder. Launch records:
   Agony (game 0): Games/A/Agony/Agony.slave. Börje's Quest (1): an install with kick34005.A500
   (262,144 bytes), then the generic slave with the same Kickstart. Cannon Fodder (2):
   Games/C/Cannon Fodder, then Games/C/Cannon Fodder (disks). Hard Drivin' (3): none. Zool (5):
   does not return. */
#define SAMPLE "tests/fixtures/catalog"

typedef struct {
    char stick[400], kick[512];
    Mem mem;
    Catalog catalog;
    State state;
    Library library;
    Runner runner;
    struct RunScript script;
    Log log;
    Launcher launcher;
    uint32_t heard[4]; /* LAUNCH_SHOW, _PROGRESS, _GIVE_BACK, _TAKE_BACK */
} Stick;

static void stick_heard(void *observer, int what, uint32_t index)
{
    Stick *stick = observer;
    (void)index;
    stick->heard[what]++;
}

/* Makes the folders of path, then the file with size bytes of data (zeros past its length). */
static void put(const char *dir, const char *name, const void *data, uint32_t length, uint32_t size)
{
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    for (char *slash = strchr(path + strlen(dir) + 1, '/'); slash; slash = strchr(slash + 1, '/')) {
        *slash = 0;
        mkdir(path, 0755);
        *slash = '/';
    }
    FILE *f = fopen(path, "wb");
    CHECK(f != NULL);
    if (!f)
        return;
    for (uint32_t i = 0; i < size; i++)
        fputc(i < length ? ((const uint8_t *)data)[i] : 0, f);
    fclose(f);
}

/* A slave of structure version, in a hunk file as the assembler writes it. */
static void put_slave(Stick *stick, const char *name, uint16_t version)
{
    uint8_t slave[64] = {0, 0, 3, 0xF3};
    memcpy(slave + 32, "\x70\xFF\x4E\x75WHDLOADS", 12);
    set_be16(slave + 44, version);
    put(stick->stick, name, slave, sizeof slave, sizeof slave);
}

static void put_kickstart(Stick *stick, const char *name, uint32_t size)
{
    put(stick->kick, name, "", 0, size);
}

static void remove_file(const char *dir, const char *name)
{
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    unlink(path);
}

/* A stick with WHDLoad and the installs of Agony, Cannon Fodder and Zool; no Kickstarts. */
static void stick_open(Stick *stick, const char *name)
{
    memset(stick, 0, sizeof *stick);
    snprintf(stick->stick, sizeof stick->stick, "%s", test_path(name));
    snprintf(stick->kick, sizeof stick->kick, "%s/THEA1200/Kickstarts", stick->stick);
    mkdir(stick->stick, 0755);
    put(stick->stick, "THEA1200/Kickstarts/.keep", "", 0, 0);
    put(stick->stick, "ARL/WHDLoad", "", 0, 16);
    put(stick->stick, "ARL/state/.keep", "", 0, 0);
    put_slave(stick, "Games/A/Agony/Agony.slave", 17);
    put_slave(stick, "Games/C/Cannon Fodder/CannonFodder.slave", 17);
    put_slave(stick, "Games/C/Cannon Fodder (disks)/CannonFodder.slave", 17);
    put_slave(stick, "Games/Zool/Zool.slave", 17);
    mem_init(&stick->mem, 1 << 22);
    CatalogFault fault;
    CHECK(catalog_open(&stick->catalog, &stick->mem, SAMPLE, &fault) == CATALOG_OK);
    char state[600];
    snprintf(state, sizeof state, "%s/ARL/state", stick->stick);
    state_open(&stick->state, &stick->mem, state, stick->catalog.created);
    CHECK(library_open(&stick->library, &stick->catalog, &stick->state, &stick->mem));
    stick->runner.script = &stick->script;
    log_init(&stick->log);
    char root[600];
    snprintf(root, sizeof root, "%s/", stick->stick);
    launcher_open(&stick->launcher, &stick->catalog, &stick->library, &stick->state, &stick->runner, &stick->log,
        root, stick->kick);
    listeners_add(&stick->launcher.listeners, (Listener){stick_heard, stick});
    snprintf(stick->launcher.output, sizeof stick->launcher.output, "%.100s/whdload.txt", stick->stick);
}

static void stick_close(Stick *stick)
{
    library_close(&stick->library);
    state_close(&stick->state);
    catalog_close(&stick->catalog);
    CHECK(stick->mem.used == 0);
}

/* Play, then the launch screen's time: the game runs and returns. */
static LaunchResult stick_play(Stick *stick, uint32_t game)
{
    LaunchResult result = launcher_play(&stick->launcher, game, 1000);
    if (result == LAUNCH_STARTED)
        launcher_tick(&stick->launcher, stick->launcher.until);
    return result;
}

static bool ends_with(const char *text, const char *end)
{
    size_t length = strlen(text), size = strlen(end);
    return length >= size && strcmp(text + length - size, end) == 0;
}

void test_launcher_runs_whdload_with_the_record(void)
{
    Stick s;
    stick_open(&s, "launch-run");
    Launcher *l = &s.launcher;
    CHECK(ends_with(l->whdload, "/ARL/WHDLoad"));
    CHECK(launcher_play(l, 0, 1000) == LAUNCH_STARTED);
    CHECK(s.heard[LAUNCH_SHOW] == 1 && s.heard[LAUNCH_GIVE_BACK] == 0 && l->due && l->until == 1500);
    /* The start is counted and saved before the game runs; the session is its Details. */
    char folder[600];
    snprintf(folder, sizeof folder, "%s/ARL/state", s.stick);
    State saved;
    state_open(&saved, &s.mem, folder, s.catalog.created);
    CHECK(saved.last_start == 1 && state_game(&saved, 101).starts == 1 && state_game(&saved, 101).launch == 0);
    CHECK(saved.session.screen == SCREEN_DETAILS && saved.session.focused_game == 101);
    state_close(&saved);
    /* Not before the launch screen has stood its time. */
    launcher_tick(l, 1499);
    CHECK(s.runner.runs == 0 && l->due);
    launcher_tick(l, 1500);
    CHECK(!l->due && s.runner.runs == 1);
    CHECK(s.heard[LAUNCH_GIVE_BACK] == 1 && s.heard[LAUNCH_TAKE_BACK] == 1);
    CHECK(ends_with(s.script.drawers[0], "/Games/A/Agony"));
    CHECK(strcmp(s.script.programs[0], l->whdload) == 0);
    CHECK(strcmp(s.script.arguments[0], "\"Agony.slave\" Preload NoWriteInfo SplashDelay=0 QuitKey=89") == 0);
    CHECK(l->result == LAUNCH_FINE && l->code == 0);
    CHECK(l->started - l->played < 1000 && l->returned >= l->started);
    StateGame agony = state_game(&s.state, 101);
    CHECK(agony.result == 0 && agony.launch == 0 && agony.last_start == 1);
    CHECK(launcher_last_result(l, 0) == LAUNCH_FINE);
    /* "Recently played" has it first. */
    CHECK(library_open_tree(&s.library, 0));
    CHECK(library_entry(&s.library, 0).kind == ENTRY_GAME && library_entry(&s.library, 0).index == 0);
    /* A tick with nothing to start does nothing. */
    launcher_tick(l, 99999);
    CHECK(s.runner.runs == 1 && s.heard[LAUNCH_TAKE_BACK] == 1);
    stick_close(&s);
}

void test_launcher_gives_every_game_the_one_quit_key(void)
{
    Stick s;
    stick_open(&s, "launch-quitkey");
    /* Old slaves without ws_keyexit and new ones alike. */
    put_slave(&s, "Games/A/Agony/Agony.slave", 3);
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(ends_with(s.script.arguments[0], "SplashDelay=0 QuitKey=89"));
    /* The catalog's own QuitKey makes room for it, in either form; other words stay. */
    Launch *agony = &s.catalog.launches[s.catalog.games[0].launch];
    agony->options = "Preload quitKEY=69 Data=\"a QuitKey=1\"  QuitKey 70 QuitKeys Custom1=2 QUITKEY";
    put_slave(&s, "Games/A/Agony/Agony.slave", 17);
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(strcmp(s.script.arguments[1],
              "\"Agony.slave\" Preload Data=\"a QuitKey=1\" QuitKeys Custom1=2 QuitKey=89") == 0);
    agony->options = "";
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(strcmp(s.script.arguments[2], "\"Agony.slave\" QuitKey=89") == 0);
    stick_close(&s);
}

void test_launcher_order_of_records(void)
{
    Stick s;
    stick_open(&s, "launch-order");
    Launcher *l = &s.launcher;
    /* Wrong version: the next record at once, in the same start. */
    s.script.codes[0] = 109;
    CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 2 && s.heard[LAUNCH_GIVE_BACK] == 1 && s.heard[LAUNCH_TAKE_BACK] == 1);
    CHECK(ends_with(s.script.drawers[0], "/Cannon Fodder") && ends_with(s.script.drawers[1], "/Cannon Fodder (disks)"));
    CHECK(l->result == LAUNCH_FINE && l->record == 1);
    StateGame fodder = state_game(&s.state, 103);
    CHECK(fodder.starts == 1 && fodder.launch == 1 && fodder.result == 0);
    /* The record that worked comes first next time. */
    CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 3 && ends_with(s.script.drawers[2], "(disks)"));
    stick_close(&s);

    /* One that failed is not first again. */
    stick_open(&s, "launch-order-failed");
    l = &s.launcher;
    state_set_result(&s.state, 103, 1, 10, 0);
    CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
    CHECK(ends_with(s.script.drawers[0], "/Cannon Fodder") && s.runner.runs == 1);
    stick_close(&s);
}

void test_launcher_what_follows_each_return_code(void)
{
    static const struct {
        int32_t first, second;
        uint32_t runs;
        LaunchResult result;
        int32_t code;
    } cases[] = {
        {0, 0, 1, LAUNCH_FINE, 0},
        {5, 0, 1, LAUNCH_FINE, 5},
        {20, 0, 1, LAUNCH_NO_MEMORY, 20},
        {10, 0, 2, LAUNCH_FINE, 0},
        {10, 10, 2, LAUNCH_ERROR, 10},
        {109, 109, 2, LAUNCH_WRONG_VERSION, 109},
        {103, 109, 2, LAUNCH_WRONG_VERSION, 109},
        {109, 101, 2, LAUNCH_ERROR, 101},
        {RUN_FAILS, 0, 1, LAUNCH_NOT_RUN, 0},
    };
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        Stick s;
        char name[32];
        snprintf(name, sizeof name, "launch-codes-%d", (int)i);
        stick_open(&s, name);
        s.script.codes[0] = cases[i].first;
        s.script.codes[1] = cases[i].second;
        CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
        CHECK(s.runner.runs == cases[i].runs);
        CHECK(s.launcher.result == cases[i].result);
        CHECK(s.heard[LAUNCH_GIVE_BACK] == 1 && s.heard[LAUNCH_TAKE_BACK] == 1);
        StateGame fodder = state_game(&s.state, 103);
        CHECK(fodder.starts == 1);
        if (cases[i].result != LAUNCH_NOT_RUN) {
            CHECK(s.launcher.code == cases[i].code && fodder.result == cases[i].code);
            CHECK(launcher_last_result(&s.launcher, 2) == cases[i].result);
        }
        if (i == 0)
            CHECK(fodder.launch == 0);
        stick_close(&s);
    }
}

void test_launcher_checks_each_record(void)
{
    Stick s;
    stick_open(&s, "launch-checks");
    Launcher *l = &s.launcher;
    /* Hard Drivin' has no record. */
    CHECK(launcher_play(l, 3, 0) == LAUNCH_CANT_START);
    /* Börje's Quest: both records need kick34005.A500 of 262,144 bytes with its .RTB. */
    put_slave(&s, "Games/B/B\xF6rje's Quest/BorjesQuest.slave", 17);
    CHECK(launcher_play(l, 1, 0) == LAUNCH_NO_KICKSTART);
    CHECK(l->missing == &s.catalog.launches[s.catalog.games[1].launch]);
    CHECK(strcmp(l->missing->kickstart, "kick34005.A500") == 0);
    put_kickstart(&s, "kick34005.A500", 1000);
    put_kickstart(&s, "kick34005.A500.RTB", 10);
    CHECK(launcher_play(l, 1, 0) == LAUNCH_OTHER_KICKSTART);
    put_kickstart(&s, "kick34005.A500", 262144);
    remove_file(s.kick, "kick34005.A500.RTB");
    CHECK(launcher_play(l, 1, 0) == LAUNCH_NO_RTB);
    CHECK(s.state.last_start == 0 && s.heard[LAUNCH_SHOW] == 0);
    put_kickstart(&s, "kick34005.A500.RTB", 10);
    CHECK(launcher_play(l, 1, 0) == LAUNCH_STARTED && l->record == 0);
    launcher_tick(l, l->until);
    CHECK(ends_with(s.script.drawers[0], "/Games/B/B\xF6rje's Quest"));

    /* A missing drawer: passed over, the next record starts. */
    remove_file(s.stick, "Games/C/Cannon Fodder/CannonFodder.slave");
    CHECK(launcher_play(l, 2, 0) == LAUNCH_STARTED && l->record == 1);
    launcher_tick(l, l->until);
    CHECK(s.runner.runs == 2 && ends_with(s.script.drawers[1], "(disks)"));
    /* A file that is no slave. */
    put(s.stick, "Games/A/Agony/Agony.slave", "not a slave", 11, 300);
    CHECK(launcher_play(l, 0, 0) == LAUNCH_NO_FILES);
    put_slave(&s, "Games/A/Agony/Agony.slave", 17);
    /* Characters the Shell would act on. */
    Launch *agony = &s.catalog.launches[s.catalog.games[0].launch];
    const char *bad[] = {"Preload `Delete SYS:`", "Preload ; Format", "Preload >SYS:x", "Custom1=*N"};
    for (size_t i = 0; i < sizeof bad / sizeof bad[0]; i++) {
        agony->options = bad[i];
        CHECK(launcher_play(l, 0, 0) == LAUNCH_BAD_RECORD);
    }
    agony->options = "Data=\"x y\"";
    CHECK(launcher_play(l, 0, 0) == LAUNCH_STARTED);
    launcher_tick(l, l->until);
    agony->slave = "A\"gony.slave";
    CHECK(launcher_play(l, 0, 0) == LAUNCH_BAD_RECORD);
    /* A method this front end does not know: as no record. */
    agony->method = 7;
    CHECK(launcher_play(l, 0, 0) == LAUNCH_CANT_START);
    stick_close(&s);

    /* No THEA1200/Kickstarts at all: the device has not filled it, ARL brings none. */
    stick_open(&s, "launch-no-kickstarts");
    put_slave(&s, "Games/B/B\xF6rje's Quest/BorjesQuest.slave", 17);
    remove_file(s.kick, ".keep");
    rmdir(s.kick);
    launcher_open(&s.launcher, &s.catalog, &s.library, &s.state, &s.runner, &s.log, s.stick, s.kick);
    CHECK(!s.launcher.device_kickstarts && launcher_play(&s.launcher, 1, 0) == LAUNCH_NO_KICKSTARTS);
    CHECK(s.state.last_start == 0 && s.runner.runs == 0);
    stick_close(&s);

    /* No WHDLoad on the stick: nothing is counted. */
    stick_open(&s, "launch-no-whdload");
    remove_file(s.stick, "ARL/WHDLoad");
    launcher_open(&s.launcher, &s.catalog, &s.library, &s.state, &s.runner, &s.log, s.stick, s.kick);
    CHECK(s.launcher.whdload[0] == 0);
    CHECK(launcher_play(&s.launcher, 0, 0) == LAUNCH_NO_WHDLOAD);
    CHECK(s.state.last_start == 0 && s.runner.runs == 0);
    stick_close(&s);
}

void test_launcher_note_of_a_game_that_does_not_return(void)
{
    Stick s;
    stick_open(&s, "launch-note");
    CHECK(launcher_play(&s.launcher, 5, 100) == LAUNCH_STARTED);
    CHECK(launcher_launch(&s.launcher)->returns == DOES_NOT_RETURN && s.launcher.until == 2100);
    /* A second Play while the launch screen shows changes nothing. */
    CHECK(launcher_play(&s.launcher, 0, 200) == LAUNCH_STARTED);
    CHECK(s.launcher.game == 5 && s.heard[LAUNCH_SHOW] == 1);
    launcher_tick(&s.launcher, 2099);
    CHECK(s.runner.runs == 0);
    launcher_tick(&s.launcher, 2100);
    CHECK(s.runner.runs == 1 && ends_with(s.script.drawers[0], "/Games/Zool"));
    stick_close(&s);
}

void test_launcher_a_return_at_once_is_a_start_that_failed(void)
{
    Stick s;
    stick_open(&s, "launch-at-once");
    Launcher *l = &s.launcher;
    /* Code 0 after 0.8 s: the next record runs, as after an error. */
    s.script.took[0] = 795;
    s.script.took[1] = 697;
    CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 2 && l->result == LAUNCH_AT_ONCE && l->code == 0);
    StateGame fodder = state_game(&s.state, 103);
    CHECK(fodder.result == STATE_AT_ONCE && fodder.launch == 1);
    CHECK(launcher_last_result(l, 2) == LAUNCH_AT_ONCE);
    CHECK(strstr(s.log.text, "too early") != NULL);
    /* The record that came back at once is not first next time; played for a while, it is fine. */
    CHECK(stick_play(&s, 2) == LAUNCH_STARTED);
    CHECK(ends_with(s.script.drawers[2], "/Cannon Fodder") && l->result == LAUNCH_FINE);
    stick_close(&s);

    /* Esc in WHDLoad's splash window (5) is the user's choice, however soon. */
    stick_open(&s, "launch-at-once-esc");
    s.script.codes[0] = 5;
    s.script.took[0] = 300;
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(s.launcher.result == LAUNCH_FINE && s.runner.runs == 1);
    stick_close(&s);
}

void test_launcher_keeps_what_whdload_said(void)
{
    Stick s;
    stick_open(&s, "launch-said");
    Launcher *l = &s.launcher;
    s.script.codes[0] = 101;
    s.script.said[0] = "WHDLoad 20.1\n\x9B" "1mDOS-Error #205 (object not found)\x9B" "0m on reading \"data\"\n\n";
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(strcmp(s.script.outputs[0], l->output) == 0);
    CHECK(l->result == LAUNCH_ERROR && l->code == 101 && l->error == 205);
    CHECK(strstr(l->said, "DOS-Error #205") != NULL && strchr(l->said, '\x9B') == NULL);
    CHECK(strstr(l->said, "WHDLoad 20.1") == NULL);
    StateGame agony = state_game(&s.state, 101);
    CHECK(agony.result == 101 && agony.error == 205);
    CHECK(strstr(s.log.text, "#205") != NULL);
    /* Nothing written: nothing kept from before. */
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(l->said[0] == 0 && l->error == 0 && state_game(&s.state, 101).error == 0);
    stick_close(&s);
}

void test_launcher_switches_the_jit_off_for_games(void)
{
    Stick s;
    stick_open(&s, "launch-jit-none");
    /* Without RGL's C:prefs only WHDLoad runs. */
    CHECK(!s.launcher.prefs && strstr(s.log.text, "C:prefs missing") != NULL);
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED && s.runner.runs == 1);
    stick_close(&s);

    /* With it: the setting is read before the first game, off for each game and back after it. */
    stick_open(&s, "launch-jit");
    Launcher *l = &s.launcher;
    l->prefs = true;
    s.script.said[0] = "cpu_jit: cpuonly\n";
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 4 && strcmp(l->jit, "cpuonly") == 0 && l->result == LAUNCH_FINE);
    CHECK(strcmp(s.script.programs[0], "C:prefs") == 0 && strcmp(s.script.arguments[0], "get cpu_jit") == 0);
    CHECK(strcmp(s.script.arguments[1], "set cpu_jit off") == 0);
    CHECK(strcmp(s.script.programs[2], l->whdload) == 0);
    CHECK(strcmp(s.script.arguments[3], "set cpu_jit cpuonly") == 0);
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 7 && strcmp(s.script.arguments[4], "set cpu_jit off") == 0);
    CHECK(strcmp(s.script.programs[5], l->whdload) == 0);
    stick_close(&s);

    /* Off already: nothing to switch. */
    stick_open(&s, "launch-jit-off");
    s.launcher.prefs = true;
    s.script.said[0] = "off";
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 2 && strcmp(s.script.programs[1], s.launcher.whdload) == 0);
    stick_close(&s);

    /* An answer not understood: off for the game, and it stays off. */
    stick_open(&s, "launch-jit-unknown");
    s.launcher.prefs = true;
    s.script.said[0] = "Unable to get pref value\n";
    CHECK(stick_play(&s, 0) == LAUNCH_STARTED);
    CHECK(s.runner.runs == 3 && s.launcher.jit[0] == 0 && strcmp(s.script.arguments[1], "set cpu_jit off") == 0);
    CHECK(strstr(s.log.text, "Unable to get pref value") != NULL);
    stick_close(&s);
}

/* Lodz Demo (game 4) starts from Demos/Lodz Demo.lha: C:LhA is there, the Kickstart too, and the
   fake's unpacking leaves its drawer LodzDemo with the slave in the folder for unpacked files. */
static void stick_archive(Stick *stick, const char *name)
{
    stick_open(stick, name);
    Launcher *l = &stick->launcher;
    put(stick->stick, "Demos/Lodz Demo.lha", "-lh5-", 5, 100);
    put_kickstart(stick, "kick40068.A1200", 524288);
    put_kickstart(stick, "kick40068.A1200.RTB", 10);
    put_slave(stick, "RAM-Game/LodzDemo/LodzDemo.slave", 17);
    l->lha = true;
    snprintf(l->unpacked, sizeof l->unpacked, "%.100s/RAM-Game", stick->stick);
    snprintf(l->script, sizeof l->script, "%.100s/unpack", stick->stick);
    snprintf(l->done, sizeof l->done, "%.100s/unpack.done", stick->stick);
    stick->script.done = l->done;
}

void test_launcher_starts_a_game_from_its_archive(void)
{
    Stick s;
    stick_archive(&s, "launch-archive");
    Launcher *l = &s.launcher;
    CHECK(launcher_play(l, 4, 1000) == LAUNCH_STARTED);
    /* LhA runs beside the launch screen, through a script that ends by writing its code. */
    CHECK(s.runner.runs == 1 && s.heard[LAUNCH_SHOW] == 1 && l->unpacking && l->due);
    CHECK(strcmp(s.script.programs[0], "C:Execute") == 0 && strstr(s.script.arguments[0], "unpack") != NULL);
    char script[800] = "";
    FILE *f = fopen(l->script, "rb");
    CHECK(f != NULL);
    if (f) {
        CHECK(fread(script, 1, sizeof script - 1, f) > 0);
        fclose(f);
    }
    CHECK(strstr(script, "C:LhA -m -n x \"") != NULL && strstr(script, "/Demos/Lodz Demo.lha\" \"") != NULL);
    CHECK(strstr(script, "RAM-Game/\"") != NULL && strstr(script, "Delete") < strstr(script, "C:LhA"));
    CHECK(strstr(script, "unpack.done\" $RC") != NULL);
    /* Done before the launch screen has stood its time: the game waits for it. */
    launcher_tick(l, 1499);
    CHECK(!l->unpacking && l->due && s.runner.runs == 1 && l->progress == 1u << 20);
    launcher_tick(l, 1500);
    CHECK(!l->due && s.runner.runs == 3 && s.heard[LAUNCH_TAKE_BACK] == 1);
    CHECK(ends_with(s.script.drawers[1], "RAM-Game/LodzDemo") && strcmp(s.script.programs[1], l->whdload) == 0);
    CHECK(strstr(s.script.arguments[1], "\"LodzDemo.slave\"") == s.script.arguments[1]);
    CHECK(strstr(s.script.arguments[1], " QuitKey=89 SavePath=\"") != NULL);
    CHECK(ends_with(s.script.arguments[1], "/ARL/saves/\""));
    /* The unpacked files go after the game. */
    CHECK(strcmp(s.script.programs[2], "C:Delete") == 0 && strstr(s.script.arguments[2], "RAM-Game\" ALL") != NULL);
    CHECK(l->result == LAUNCH_FINE && state_game(&s.state, 105).result == 0);
    stick_close(&s);
}

void test_launcher_archive_needs_room_lha_and_its_slave(void)
{
    Stick s;
    stick_archive(&s, "launch-archive-room");
    Launcher *l = &s.launcher;
    /* 1 MB of files: too much for 512 KB free, also with what the UI gives back. */
    s.script.free = 512 * 1024;
    l->spare = 256 * 1024;
    CHECK(launcher_play(l, 4, 0) == LAUNCH_NO_ROOM);
    CHECK(l->need > (1u << 20) && l->have == 768 * 1024 && s.state.last_start == 0 && s.runner.runs == 0);
    l->spare = 2u << 20;
    CHECK(launcher_play(l, 4, 0) == LAUNCH_STARTED);
    launcher_tick(l, l->until);
    CHECK(l->result == LAUNCH_FINE);
    stick_close(&s);

    /* Without C:LhA, or without the archive: nothing starts. */
    stick_archive(&s, "launch-archive-missing");
    s.launcher.lha = false;
    CHECK(launcher_play(&s.launcher, 4, 0) == LAUNCH_NO_LHA);
    s.launcher.lha = true;
    remove_file(s.stick, "Demos/Lodz Demo.lha");
    CHECK(launcher_play(&s.launcher, 4, 0) == LAUNCH_NO_FILES && s.runner.runs == 0);
    stick_close(&s);

    /* LhA fails: a failed start, and the folder is emptied all the same. */
    stick_archive(&s, "launch-archive-lha-fails");
    s.script.codes[0] = 10;
    CHECK(launcher_play(&s.launcher, 4, 0) == LAUNCH_STARTED);
    launcher_tick(&s.launcher, s.launcher.until);
    CHECK(s.launcher.result == LAUNCH_NOT_UNPACKED && s.launcher.code == 10 && s.runner.runs == 2);
    CHECK(strcmp(s.script.programs[1], "C:Delete") == 0);
    CHECK(state_game(&s.state, 105).result == STATE_NOT_UNPACKED);
    CHECK(launcher_last_result(&s.launcher, 4) == LAUNCH_NOT_UNPACKED);
    stick_close(&s);

    /* An archive without the slave the catalog names. */
    stick_archive(&s, "launch-archive-no-slave");
    remove_file(s.stick, "RAM-Game/LodzDemo/LodzDemo.slave");
    CHECK(launcher_play(&s.launcher, 4, 0) == LAUNCH_STARTED);
    launcher_tick(&s.launcher, s.launcher.until);
    CHECK(s.launcher.result == LAUNCH_NO_SLAVE && state_game(&s.state, 105).result == STATE_NO_SLAVE);
    stick_close(&s);
}

void test_launcher_shows_how_far_the_archive_is_unpacked(void)
{
    Stick s;
    stick_archive(&s, "launch-archive-progress");
    Launcher *l = &s.launcher;
    s.script.done = NULL; /* LhA still runs */
    s.script.free = 8u << 20;
    CHECK(launcher_play(l, 4, 0) == LAUNCH_STARTED && l->unpacking);
    /* RAM: took 300 KB: that much is unpacked, and the launch screen hears of it. */
    s.script.free = (8u << 20) - 300 * 1024;
    uint32_t heard = s.heard[LAUNCH_PROGRESS];
    launcher_tick(l, l->until);
    CHECK(l->progress == 300 * 1024 && s.heard[LAUNCH_PROGRESS] == heard + 1 && l->due && s.runner.runs == 1);
    /* Never past the archive's size. */
    s.script.free = 1u << 20;
    launcher_tick(l, l->until);
    CHECK(l->progress == 1u << 20 && l->due);
    /* Echo has made the file but not written it yet. */
    put(s.stick, "unpack.done", "", 0, 0);
    launcher_tick(l, l->until);
    CHECK(l->due && l->unpacking);
    put(s.stick, "unpack.done", "0\n", 2, 2);
    launcher_tick(l, l->until);
    CHECK(!l->due && l->result == LAUNCH_FINE && s.runner.runs == 3);
    stick_close(&s);
}

/* ARL's generic slave from ARL/ with the game's disk images where they are (method 3): their
   folder is WHDLoad's data folder; nothing is unpacked. */
void test_launcher_starts_disk_images_with_the_generic_slave(void)
{
    Stick s;
    stick_open(&s, "launch-disks");
    Launcher *l = &s.launcher;
    Launch *quest = &s.catalog.launches[s.catalog.games[1].launch];
    quest->method = METHOD_DISKS;
    quest->drawer = "ARL";
    quest->slave = "ARLDisk13.slave";
    quest->options = "NoWriteInfo SplashDelay=0 Custom=\"Quest.m3u\"";
    quest->archive = "Games/B";
    put_slave(&s, "ARL/ARLDisk13.slave", 16);
    put_kickstart(&s, "kick34005.A500", 262144);
    put_kickstart(&s, "kick34005.A500.RTB", 10);
    /* Without the folder of the disk images the record is passed over. */
    CHECK(launcher_play(l, 1, 0) == LAUNCH_NO_FILES);
    put(s.stick, "Games/B/Quest.m3u", "Quest/Quest (Disk 1 of 2).adf\n", 30, 30);
    CHECK(stick_play(&s, 1) == LAUNCH_STARTED && l->record == 0);
    CHECK(s.runner.runs == 1 && !l->unpacking && ends_with(s.script.drawers[0], "/ARL"));
    const char *arguments = s.script.arguments[0];
    CHECK(strstr(arguments, "\"ARLDisk13.slave\" NoWriteInfo SplashDelay=0 Custom=\"Quest.m3u\" QuitKey=89 Data=\"")
        == arguments);
    CHECK(ends_with(arguments, "/Games/B\""));
    CHECK(l->result == LAUNCH_FINE);
    quest->archive = "Games/B;Format";
    CHECK(launcher_play(l, 1, 0) == LAUNCH_BAD_RECORD);
    stick_close(&s);
}
