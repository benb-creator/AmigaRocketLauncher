#include "logic/launcher.h"

#include "base/be.h"
#include "base/clock.h"
#include "base/file.h"

#include <ctype.h>
#include <stdio.h>
#include <string.h>

/* A way to start a game, by the method code of its launch records. */
typedef struct {
    uint8_t code;
    /* Checks the record, cheap first, and makes its command (launcher->drawer, ->program,
       ->arguments); LAUNCH_STARTED when it can start. */
    LaunchResult (*prepare)(Launcher *launcher, const Launch *launch);
    /* What a return code of its program means. */
    LaunchResult (*meaning)(int32_t code);
} LaunchMethod;

static LaunchResult whdload_prepare(Launcher *launcher, const Launch *launch)
{
    if (!launcher->whdload[0])
        return LAUNCH_NO_WHDLOAD;
    /* The line goes through the Shell: nothing in it may redirect, end it or run a command. */
    for (const char *c = launch->slave; *c; c++) {
        if (strchr("\"*`;<>|", *c))
            return LAUNCH_BAD_RECORD;
    }
    for (const char *c = launch->options; *c; c++) {
        if (strchr("*`;<>|", *c))
            return LAUNCH_BAD_RECORD;
    }
    char path[256];
    File file;
    if (!launch->slave[0] || !file_join(launcher->drawer, sizeof launcher->drawer, launcher->stick, launch->drawer)
        || !file_join(path, sizeof path, launcher->drawer, launch->slave) || !file_open(&file, path))
        return LAUNCH_NO_FILES;
    uint8_t head[256];
    uint32_t size = file.size < sizeof head ? file.size : sizeof head, id = 0;
    bool read = file_read(&file, 0, head, size);
    file_close(&file);
    /* A slave has its id "WHDLOADS" near the start of its first hunk; a file without it is none. */
    while (read && id + 8 <= size && memcmp(head + id, "WHDLOADS", 8) != 0)
        id++;
    if (!read || id + 8 > size)
        return LAUNCH_NO_FILES;

    if (launch->kickstart[0]) {
        bool found = file_join(path, sizeof path, launcher->kickstarts, launch->kickstart) && file_open(&file, path);
        if (found) {
            found = launch->kickstart_size == 0 || file.size == launch->kickstart_size;
            file_close(&file);
        }
        size_t length = strlen(path);
        if (!found || length + 5 > sizeof path)
            return LAUNCH_NO_KICKSTART;
        memcpy(path + length, ".RTB", 5);
        if (!file_exists(path))
            return LAUNCH_NO_KICKSTART;
    }

    /* Every game ends with the same key: a QuitKey of the catalog's options ("QuitKey=69" or
       "QuitKey 69") makes room for it. WHDLoad writes the option over the slave's ws_keyexit and
       checks the key itself on each interrupt (whdload.doc, ws_keyexit). */
    static const char key[] = "quitkey";
    char *arguments = launcher->arguments;
    uint32_t room = sizeof launcher->arguments;
    int used = snprintf(arguments, room, "\"%s\"", launch->slave);
    for (const char *c = launch->options; used >= 0 && (uint32_t)used < room && *c;) {
        if (*c == ' ') {
            c++;
            continue;
        }
        const char *word = c;
        bool quoted = false;
        for (; *c && (quoted || *c != ' '); c++)
            quoted ^= *c == '"';
        size_t i = 0;
        while (key[i] && tolower((unsigned char)word[i]) == key[i])
            i++;
        if (key[i] || (word + i != c && word[i] != '='))
            used += snprintf(arguments + used, room - (uint32_t)used, " %.*s", (int)(c - word), word);
        else if (word + i == c) {
            while (*c == ' ')
                c++;
            while (*c && *c != ' ')
                c++;
        }
    }
    if (used >= 0 && (uint32_t)used < room)
        used += snprintf(arguments + used, room - (uint32_t)used, " QuitKey=%d", LAUNCH_QUIT_KEY);
    if (used < 0 || (uint32_t)used >= room)
        return LAUNCH_BAD_RECORD;
    launcher->program = launcher->whdload;
    return LAUNCH_STARTED;
}

static LaunchResult whdload_meaning(int32_t code)
{
    /* https://www.whdload.de/docs/en/opt.html: 0 fine, 5 Preload cancelled with Esc, 10 error,
       20 not enough memory, 100 + the slave's reason; 109 is TDREASON_WRONGVER. */
    if (code == 0 || code == 5)
        return LAUNCH_FINE;
    if (code == 109)
        return LAUNCH_WRONG_VERSION;
    if (code == 20)
        return LAUNCH_NO_MEMORY;
    return LAUNCH_ERROR;
}

static const LaunchMethod methods[] = {{METHOD_WHDLOAD, whdload_prepare, whdload_meaning}};

/* The method of code; NULL for one this front end does not know, whose records are skipped. */
static const LaunchMethod *launcher_method(uint8_t code)
{
    for (size_t i = 0; i < sizeof methods / sizeof methods[0]; i++) {
        if (methods[i].code == code)
            return &methods[i];
    }
    return NULL;
}

/* Takes the next record of the order that passes its checks; else gives the failure of the
   first one checked. */
static LaunchResult launcher_next(Launcher *launcher)
{
    static const char *const results[] = {[LAUNCH_NO_WHDLOAD] = "no WHDLoad",
        [LAUNCH_NO_KICKSTART] = "no Kickstart file", [LAUNCH_NO_FILES] = "no drawer or slave",
        [LAUNCH_BAD_RECORD] = "characters for the Shell"};
    const Game *game = &launcher->catalog->games[launcher->game];
    LaunchResult first = LAUNCH_CANT_START;
    while (launcher->next < launcher->records) {
        uint8_t record = launcher->order[launcher->next++];
        const Launch *launch = &launcher->catalog->launches[game->launch + record];
        LaunchResult result = launcher_method(launch->method)->prepare(launcher, launch);
        if (result == LAUNCH_STARTED) {
            launcher->record = record;
            return result;
        }
        log_add(launcher->log, "%s, start %d passed over: %s", game->title, record + 1, results[result]);
        if (first == LAUNCH_CANT_START) {
            first = result;
            launcher->missing = launch;
        }
    }
    return first;
}

void launcher_open(Launcher *launcher, Catalog *catalog, Library *library, State *state, Runner *runner, Log *log,
    const char *stick, const char *kickstarts)
{
    memset(launcher, 0, sizeof *launcher);
    launcher->catalog = catalog;
    launcher->library = library;
    launcher->state = state;
    launcher->runner = runner;
    launcher->log = log;
    snprintf(launcher->stick, sizeof launcher->stick, "%s", stick);
    snprintf(launcher->kickstarts, sizeof launcher->kickstarts, "%s", kickstarts);
    /* ARL's own copy, else that of RGL's package, else the system's (3.3). */
    static const char *const places[] = {"ARL/WHDLoad", "THEA1200/whdboot/WHDLoad"};
    for (size_t i = 0; i < sizeof places / sizeof places[0]; i++) {
        if (file_join(launcher->whdload, sizeof launcher->whdload, stick, places[i]) && file_exists(launcher->whdload))
            break;
        launcher->whdload[0] = 0;
    }
    if (!launcher->whdload[0] && file_exists("C:WHDLoad"))
        strcpy(launcher->whdload, "C:WHDLoad");
    log_add(log, "WHDLoad: %s", launcher->whdload[0] ? launcher->whdload : "none");
}

LaunchResult launcher_play(Launcher *launcher, uint32_t game, uint32_t now)
{
    if (launcher->due)
        return LAUNCH_STARTED;
    const Game *record = &launcher->catalog->games[game];
    if (record->launches == 0)
        return LAUNCH_CANT_START;
    launcher->played = clock_ms();
    const Launch *launches = &launcher->catalog->launches[record->launch];
    launcher->game = game;
    launcher->records = launcher->next = 0;
    launcher->missing = NULL;
    /* The record that ran last without error first (3.4), then the catalog's order. */
    StateGame last = state_game(launcher->state, record->id);
    bool again = last.result == 0 && last.launch < record->launches && launcher_method(launches[last.launch].method);
    if (again)
        launcher->order[launcher->records++] = last.launch;
    for (uint8_t r = 0; r < record->launches; r++) {
        if (launcher_method(launches[r].method) && !(again && r == last.launch))
            launcher->order[launcher->records++] = r;
    }
    LaunchResult result = launcher_next(launcher);
    if (result != LAUNCH_STARTED)
        return result;

    /* A game that crashes the Amiga is still the last one played (3.3 step 3). */
    library_add_start(launcher->library, game, launcher->record);
    Session session = library_session(launcher->library);
    session.screen = SCREEN_DETAILS;
    session.focused_category = NONE16;
    session.focused_game = record->id;
    state_set_session(launcher->state, &session);
    state_save(launcher->state);
    const Launch *launch = launcher_launch(launcher);
    launcher->due = true;
    launcher->until = now + (launch->returns == DOES_NOT_RETURN ? 2000 : 500);
    log_add(launcher->log, "%s, start %d: %s in %s", record->title, launcher->record + 1, launcher->arguments,
        launcher->drawer);
    listeners_call(&launcher->listeners, LAUNCH_SHOW, game);
    return LAUNCH_STARTED;
}

void launcher_tick(Launcher *launcher, uint32_t now)
{
    if (!launcher->due || (int32_t)(now - launcher->until) < 0)
        return;
    launcher->due = false;
    const Game *game = &launcher->catalog->games[launcher->game];
    listeners_call(&launcher->listeners, LAUNCH_GIVE_BACK, launcher->game);
    launcher->started = clock_ms();
    log_add(launcher->log, "WHDLoad starts %lu ms after Play", (unsigned long)(launcher->started - launcher->played));
    for (;;) {
        const Launch *launch = launcher_launch(launcher);
        uint32_t start = clock_ms();
        if (!runner_run(launcher->runner, launcher->drawer, launcher->program, launcher->arguments, &launcher->code)) {
            launcher->result = LAUNCH_NOT_RUN;
            log_add(launcher->log, "WHDLoad could not be started: error %ld", (long)launcher->runner->error);
            break;
        }
        launcher->result = launcher_method(launch->method)->meaning(launcher->code);
        state_set_result(launcher->state, game->id, launcher->record, launcher->code);
        log_add(launcher->log, "start %d returned %ld after %lu ms", launcher->record + 1, (long)launcher->code,
            (unsigned long)(clock_ms() - start));
        if (launcher->result != LAUNCH_WRONG_VERSION && launcher->result != LAUNCH_ERROR)
            break;
        /* On to the next record at once (3.4); the state names the one that runs. */
        if (launcher_next(launcher) != LAUNCH_STARTED)
            break;
        state_set_result(launcher->state, game->id, launcher->record, 0);
        state_save(launcher->state);
        log_add(launcher->log, "start %d: %s in %s", launcher->record + 1, launcher->arguments, launcher->drawer);
    }
    launcher->returned = clock_ms();
    state_save(launcher->state);
    listeners_call(&launcher->listeners, LAUNCH_TAKE_BACK, launcher->game);
}

LaunchResult launcher_last_result(const Launcher *launcher, uint32_t game)
{
    const Game *record = &launcher->catalog->games[game];
    StateGame last = state_game(launcher->state, record->id);
    if (last.result == 0)
        return LAUNCH_FINE;
    const LaunchMethod *method =
        last.launch < record->launches ? launcher_method(launcher->catalog->launches[record->launch + last.launch].method)
                                       : NULL;
    return method ? method->meaning(last.result) : LAUNCH_ERROR;
}

const Launch *launcher_launch(const Launcher *launcher)
{
    return &launcher->catalog->launches[launcher->catalog->games[launcher->game].launch + launcher->record];
}
