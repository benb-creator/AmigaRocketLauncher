#include "logic/launcher.h"

#include "base/clock.h"
#include "base/file.h"

#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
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

/* Whether name goes through the Shell as it is: nothing in it may redirect, end the line, run a
   command or end its quotes. */
static bool launcher_shell_safe(const char *name, const char *refused)
{
    for (const char *c = name; *c; c++) {
        if (strchr(refused, *c))
            return false;
    }
    return true;
}

/* Whether path is a slave: its id "WHDLOADS" near the start of its first hunk. */
static bool launcher_slave(const char *path)
{
    File file;
    if (!file_open(&file, path))
        return false;
    uint8_t head[256];
    uint32_t size = file.size < sizeof head ? file.size : sizeof head, id = 0;
    bool read = file_read(&file, 0, head, size);
    file_close(&file);
    while (read && id + 8 <= size && memcmp(head + id, "WHDLOADS", 8) != 0)
        id++;
    return read && id + 8 <= size;
}

/* The record's Kickstart in DEVS:Kickstarts with its size and its .RTB, when it needs one. */
static LaunchResult launcher_check_kickstart(const Launcher *launcher, const Launch *launch)
{
    char path[256];
    File file;
    if (!launch->kickstart[0])
        return LAUNCH_STARTED;
    if (!file_join(path, sizeof path, launcher->kickstarts, launch->kickstart) || !file_open(&file, path))
        return launcher->device_kickstarts ? LAUNCH_NO_KICKSTART : LAUNCH_NO_KICKSTARTS;
    bool fits = launch->kickstart_size == 0 || file.size == launch->kickstart_size;
    file_close(&file);
    if (!fits)
        return LAUNCH_OTHER_KICKSTART;
    size_t length = strlen(path);
    if (length + 5 > sizeof path)
        return LAUNCH_NO_KICKSTART;
    memcpy(path + length, ".RTB", 5);
    return file_exists(path) ? LAUNCH_STARTED : LAUNCH_NO_RTB;
}

/* WHDLoad's arguments: the slave, the catalog's options, then the one quit key and what follows
   (SavePath for an archive, Data for disk images). A QuitKey of the options ("QuitKey=69" or "QuitKey 69") makes room for
   it: WHDLoad writes the option over the slave's ws_keyexit and checks the key itself on each
   interrupt (whdload.doc, ws_keyexit). */
static LaunchResult launcher_set_arguments(Launcher *launcher, const Launch *launch, const char *more)
{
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
        used += snprintf(arguments + used, room - (uint32_t)used, " QuitKey=%d%s", LAUNCH_QUIT_KEY, more);
    if (used < 0 || (uint32_t)used >= room)
        return LAUNCH_BAD_RECORD;
    launcher->program = launcher->whdload;
    return LAUNCH_STARTED;
}

/* A drawer on the stick; more: what follows the quit key. */
static LaunchResult whdload_start(Launcher *launcher, const Launch *launch, const char *more)
{
    if (!launcher->whdload[0])
        return LAUNCH_NO_WHDLOAD;
    if (!launcher_shell_safe(launch->slave, "\"*`;<>|") || !launcher_shell_safe(launch->options, "*`;<>|"))
        return LAUNCH_BAD_RECORD;
    char path[256];
    if (!launch->slave[0] || !file_join(launcher->drawer, sizeof launcher->drawer, launcher->stick, launch->drawer)
        || !file_join(path, sizeof path, launcher->drawer, launch->slave) || !launcher_slave(path))
        return LAUNCH_NO_FILES;
    LaunchResult kickstart = launcher_check_kickstart(launcher, launch);
    return kickstart == LAUNCH_STARTED ? launcher_set_arguments(launcher, launch, more) : kickstart;
}

static LaunchResult whdload_prepare(Launcher *launcher, const Launch *launch)
{
    return whdload_start(launcher, launch, "");
}

/* ARL's generic slave in its drawer on the stick, with the game's disk images where they are: the
   record's folder of them is WHDLoad's data folder (stick-catalog.md 5, method 3). */
static LaunchResult disks_prepare(Launcher *launcher, const Launch *launch)
{
    if (!launcher->whdload[0])
        return LAUNCH_NO_WHDLOAD;
    if (!launcher_shell_safe(launch->archive, "\"*`;<>|"))
        return LAUNCH_BAD_RECORD;
    char path[256], data[256], more[300];
    if (!launch->archive[0] || !file_join(path, sizeof path, launcher->stick, launch->archive) || !file_exists(path)
        || !file_join(data, sizeof data, launcher->root, launch->archive))
        return LAUNCH_NO_FILES;
    snprintf(more, sizeof more, " Data=\"%s\"", data);
    return whdload_start(launcher, launch, more);
}

/* An archive: the same checks where they can be made before unpacking (the slave is checked
   after it), C:LhA, and the memory its files and the game take together. The drawer is the one in
   the folder it is unpacked into; WHDLoad's SavePath keeps the saves on the stick. */
static LaunchResult archive_prepare(Launcher *launcher, const Launch *launch)
{
    if (!launcher->whdload[0])
        return LAUNCH_NO_WHDLOAD;
    if (!launcher->lha)
        return LAUNCH_NO_LHA;
    if (!launcher_shell_safe(launch->slave, "\"*`;<>|") || !launcher_shell_safe(launch->options, "*`;<>|")
        || !launcher_shell_safe(launch->archive, "\"*`;<>|") || !launcher_shell_safe(launch->drawer, "\"*`;<>|")
        || !launcher_shell_safe(launch->saves, "\"*`;<>|"))
        return LAUNCH_BAD_RECORD;
    char path[256];
    if (!launch->slave[0] || !launch->archive[0] || !file_join(path, sizeof path, launcher->stick, launch->archive)
        || !file_exists(path) || !file_join(launcher->drawer, sizeof launcher->drawer, launcher->unpacked, launch->drawer))
        return LAUNCH_NO_FILES;
    LaunchResult kickstart = launcher_check_kickstart(launcher, launch);
    if (kickstart != LAUNCH_STARTED)
        return kickstart;
    /* RAM: takes a little more than the files (not measured: 1/16 assumed); WHDLoad itself 256 KB. */
    uint64_t need = (uint64_t)launch->unpacked + launch->unpacked / 16 + launch->memory + 256 * 1024;
    uint64_t have = (uint64_t)runner_free_memory(launcher->runner) + launcher->spare;
    if (need > have) {
        launcher->need = need > UINT32_MAX ? UINT32_MAX : (uint32_t)need;
        launcher->have = have > UINT32_MAX ? UINT32_MAX : (uint32_t)have;
        return LAUNCH_NO_ROOM;
    }
    char saves[256], more[300];
    if (!file_join(saves, sizeof saves, launcher->root, launch->saves[0] ? launch->saves : "ARL/saves"))
        return LAUNCH_BAD_RECORD;
    snprintf(more, sizeof more, " SavePath=\"%s/\"", saves);
    return launcher_set_arguments(launcher, launch, more);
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

static const LaunchMethod methods[] = {
    {METHOD_WHDLOAD, whdload_prepare, whdload_meaning},
    {METHOD_ARCHIVE, archive_prepare, whdload_meaning},
    {METHOD_DISKS, disks_prepare, whdload_meaning},
};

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
        [LAUNCH_NO_KICKSTARTS] = "no THEA1200/Kickstarts on the stick", [LAUNCH_NO_KICKSTART] = "no Kickstart file",
        [LAUNCH_OTHER_KICKSTART] = "a Kickstart file of another size", [LAUNCH_NO_RTB] = "no .RTB beside the Kickstart",
        [LAUNCH_NO_FILES] = "no drawer, archive or slave", [LAUNCH_NO_LHA] = "no C:LhA",
        [LAUNCH_NO_ROOM] = "not enough memory to unpack", [LAUNCH_BAD_RECORD] = "characters for the Shell"};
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

/* Empties the folder of unpacked files, then has LhA unpack the record's archive into it; the
   script's last line writes LhA's return code into launcher->done. wait: run it and wait (no
   screen to show progress on), else start it beside ARL. False when it could not be started. */
static bool launcher_unpack(Launcher *launcher, bool wait)
{
    const Launch *launch = launcher_launch(launcher);
    char archive[256], script[800], tmp[140];
    if (!file_join(archive, sizeof archive, launcher->root, launch->archive))
        return false;
    int length = snprintf(script, sizeof script,
        "FailAt 21\n"
        "Delete >NIL: \"%s\" ALL QUIET FORCE\n"
        "C:LhA -m -n x \"%s\" \"%s/\"\n"
        "Echo >\"%s\" $RC\n",
        launcher->unpacked, archive, launcher->unpacked, launcher->done);
    snprintf(tmp, sizeof tmp, "%.120s.new", launcher->script);
    file_delete(launcher->done);
    if (length < 0 || (size_t)length >= sizeof script || !file_replace(launcher->script, tmp, script, (uint32_t)length))
        return false;
    char arguments[140];
    snprintf(arguments, sizeof arguments, "\"%.120s\"", launcher->script);
    log_add(launcher->log, "unpacking %s into %s", archive, launcher->unpacked);
    launcher->unpack_free = runner_free_memory(launcher->runner);
    launcher->progress = 0;
    if (wait) {
        int32_t code;
        return runner_run(launcher->runner, "RAM:", "C:Execute", arguments, launcher->output, &code);
    }
    /* A real 68020 unpacks lh5 at about 100 KB/s; slower than that is taken for hung. */
    launcher->unpack_until = clock_ms() + 20000 + launch->unpacked / 100;
    launcher->unpacking = runner_start(launcher->runner, "RAM:", "C:Execute", arguments, launcher->output);
    return launcher->unpacking;
}

/* Whether LhA has finished: its code in *code (20 when the done file names none). An empty done
   file is one Echo has not written yet. */
static bool launcher_unpacked(const Launcher *launcher, int32_t *code)
{
    File file;
    if (!file_open(&file, launcher->done))
        return false;
    char text[16] = "";
    uint32_t size = file.size < sizeof text - 1 ? file.size : sizeof text - 1;
    bool read = file_read(&file, 0, text, size);
    file_close(&file);
    if (size == 0)
        return false;
    char *end;
    long value = read ? strtol(text, &end, 10) : 0;
    *code = read && end != text ? (int32_t)value : 20;
    return true;
}

/* The last line the last run wrote into launcher->output, printable, in launcher->said; "" for none. */
static void launcher_hear(Launcher *launcher)
{
    char *said = launcher->said;
    said[0] = 0;
    File file;
    if (!file_open(&file, launcher->output))
        return;
    char text[256];
    uint32_t size = file.size < sizeof text ? file.size : sizeof text;
    if (!file_read(&file, file.size - size, text, size))
        size = 0;
    file_close(&file);
    while (size > 0 && (uint8_t)text[size - 1] <= ' ')
        size--;
    uint32_t start = size;
    while (start > 0 && text[start - 1] != '\n')
        start--;
    uint32_t length = 0;
    for (uint32_t i = start; i < size && length + 1 < sizeof launcher->said; i++) {
        uint8_t c = (uint8_t)text[i];
        said[length++] = (c >= 32 && c < 127) || c >= 160 ? (char)c : ' ';
    }
    said[length] = 0;
}

/* Sets the JIT with RGL's C:prefs: "off", "cpuonly" or "cpufpu" (the choices its usage text names). */
static void launcher_set_jit(Launcher *launcher, const char *jit)
{
    Runner *runner = launcher->runner;
    char arguments[32];
    int32_t code;
    snprintf(arguments, sizeof arguments, "set cpu_jit %s", jit);
    if (runner_run(runner, "RAM:", "C:prefs", arguments, launcher->output, &code))
        log_add(launcher->log, "JIT %s: code %ld, %lu ms", jit, (long)code, (unsigned long)runner->took);
    else
        log_add(launcher->log, "JIT %s: C:prefs could not be started: error %ld", jit, (long)runner->error);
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
    strcpy(launcher->output, "T:arl-whdload.txt");
    strcpy(launcher->unpacked, "RAM:ARL-Game");
    strcpy(launcher->script, "T:arl-unpack");
    strcpy(launcher->done, "T:arl-unpack.done");
    /* Command lines run in another process, where PROGDIR: is that program's folder. */
    if (!file_full_name(stick, launcher->root, sizeof launcher->root))
        snprintf(launcher->root, sizeof launcher->root, "%s", stick);
    /* ARL's own copy, else that of RGL's package, else the system's (3.3). */
    static const char *const places[] = {"ARL/WHDLoad", "THEA1200/whdboot/WHDLoad"};
    for (size_t i = 0; i < sizeof places / sizeof places[0]; i++) {
        if (file_join(launcher->whdload, sizeof launcher->whdload, stick, places[i]) && file_exists(launcher->whdload))
            break;
        launcher->whdload[0] = 0;
    }
    if (!launcher->whdload[0] && file_exists("C:WHDLoad"))
        strcpy(launcher->whdload, "C:WHDLoad");
    char folder[256];
    launcher->device_kickstarts = file_join(folder, sizeof folder, stick, "THEA1200/Kickstarts") && file_exists(folder);
    launcher->lha = file_exists("C:LhA");
    launcher->prefs = file_exists("C:prefs");
    log_add(log, "WHDLoad: %s; THEA1200/Kickstarts %s; C:LhA %s; C:prefs %s; stick %s",
        launcher->whdload[0] ? launcher->whdload : "none", launcher->device_kickstarts ? "found" : "missing",
        launcher->lha ? "found" : "missing", launcher->prefs ? "found, JIT off for games" : "missing, JIT left as it is",
        launcher->root);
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
    /* After the UI gave back its tiles: the archive is unpacked while the launch screen shows. */
    if (launch->method == METHOD_ARCHIVE && !launcher_unpack(launcher, false))
        log_add(launcher->log, "LhA could not be started: error %ld", (long)launcher->runner->error);
    return LAUNCH_STARTED;
}

/* An archive's record once LhA is done (or could not be started): LAUNCH_STARTED when the slave is
   in place, else why not, with LhA's code in launcher->code. */
static LaunchResult launcher_check_unpacked(Launcher *launcher, bool started)
{
    const Launch *launch = launcher_launch(launcher);
    int32_t code = 20;
    if (started && !launcher_unpacked(launcher, &code))
        log_add(launcher->log, "LhA did not finish in time");
    launcher->code = code;
    char path[256];
    if (code != 0) {
        log_add(launcher->log, "LhA returned %ld", (long)code);
        return LAUNCH_NOT_UNPACKED;
    }
    if (!file_join(path, sizeof path, launcher->drawer, launch->slave) || !launcher_slave(path)) {
        log_add(launcher->log, "no slave %s in %s", launch->slave, launcher->drawer);
        return LAUNCH_NO_SLAVE;
    }
    log_add(launcher->log, "unpacked %lu bytes", (unsigned long)launch->unpacked);
    return LAUNCH_STARTED;
}

void launcher_tick(Launcher *launcher, uint32_t now)
{
    if (!launcher->due)
        return;
    if (launcher->unpacking) {
        int32_t code;
        if (!launcher_unpacked(launcher, &code) && (int32_t)(clock_ms() - launcher->unpack_until) < 0) {
            /* What RAM: took so far is what is unpacked, near enough for a bar. */
            uint32_t size = launcher_launch(launcher)->unpacked, free = runner_free_memory(launcher->runner);
            uint32_t taken = launcher->unpack_free > free ? launcher->unpack_free - free : 0;
            taken = taken < size ? taken : size;
            if (taken != launcher->progress) {
                launcher->progress = taken;
                listeners_call(&launcher->listeners, LAUNCH_PROGRESS, launcher->game);
            }
            return;
        }
        launcher->unpacking = false;
        launcher->progress = launcher_launch(launcher)->unpacked;
        listeners_call(&launcher->listeners, LAUNCH_PROGRESS, launcher->game);
    }
    if ((int32_t)(now - launcher->until) < 0)
        return;
    launcher->due = false;
    const Game *game = &launcher->catalog->games[launcher->game];
    listeners_call(&launcher->listeners, LAUNCH_GIVE_BACK, launcher->game);
    /* The JIT off while games run, as Amiberry's own WHDLoad starts have it (thea1200-route-b.md
       11.4); the setting is read before the first game and set again after each. */
    if (launcher->prefs && !launcher->jit) {
        static const char *const jits[] = {"off", "cpuonly", "cpufpu"};
        int32_t code;
        launcher->jit = "";
        if (runner_run(launcher->runner, "RAM:", "C:prefs", "get cpu_jit", launcher->output, &code)) {
            launcher_hear(launcher);
            const char *word = strrchr(launcher->said, ' ');
            word = word ? word + 1 : launcher->said;
            for (size_t i = 0; i < sizeof jits / sizeof jits[0]; i++) {
                if (strcmp(word, jits[i]) == 0)
                    launcher->jit = jits[i];
            }
        }
        log_add(launcher->log, "JIT before: %s (C:prefs said \"%s\")", launcher->jit[0] ? launcher->jit : "not known",
            launcher->said);
    }
    if (launcher->prefs && strcmp(launcher->jit, "off") != 0)
        launcher_set_jit(launcher, "off");
    launcher->started = clock_ms();
    log_add(launcher->log, "WHDLoad starts %lu ms after Play", (unsigned long)(launcher->started - launcher->played));
    /* The first record's archive was unpacked beside the launch screen; a later one's is unpacked here. */
    bool unpacked = true;
    for (;;) {
        const Launch *launch = launcher_launch(launcher);
        Runner *runner = launcher->runner;
        char *said = launcher->said;
        said[0] = 0;
        launcher->error = 0;
        bool archive = launch->method == METHOD_ARCHIVE;
        LaunchResult ready = archive ? launcher_check_unpacked(launcher, unpacked) : LAUNCH_STARTED;
        if (ready != LAUNCH_STARTED) {
            launcher->result = ready;
            state_set_result(launcher->state, game->id, launcher->record,
                ready == LAUNCH_NO_SLAVE ? STATE_NO_SLAVE : STATE_NOT_UNPACKED, 0);
        } else if (!runner_run(runner, launcher->drawer, launcher->program, launcher->arguments, launcher->output,
                       &launcher->code)) {
            launcher->result = LAUNCH_NOT_RUN;
            log_add(launcher->log, "WHDLoad could not be started: error %ld", (long)runner->error);
        } else {
            launcher->result = launcher_method(launch->method)->meaning(launcher->code);
            bool early = launcher->code == 0 && runner->took < LAUNCH_AT_ONCE_MS;
            if (early)
                launcher->result = LAUNCH_AT_ONCE;
            /* WHDLoad's message, when it wrote one, and the AmigaDOS error it names, as in
               "DOS-Error #219 (seek failure)" (thea1200-route-b.md 2). Its requesters write nothing. */
            launcher_hear(launcher);
            const char *hash = strchr(said, '#');
            for (const char *digit = hash ? hash + 1 : ""; isdigit((unsigned char)*digit) && launcher->error < 6553;
                 digit++)
                launcher->error = (uint16_t)(launcher->error * 10 + (*digit - '0'));
            state_set_result(launcher->state, game->id, launcher->record, early ? STATE_AT_ONCE : launcher->code,
                launcher->error);
            log_add(launcher->log, "start %d returned %ld after %lu ms%s%s%s", launcher->record + 1,
                (long)launcher->code, (unsigned long)runner->took, early ? ", too early: it did not start" : "",
                said[0] ? "; WHDLoad: " : "", said);
        }
        /* The unpacked files go; saves are on the stick through SavePath. */
        if (archive) {
            int32_t code;
            char arguments[160];
            snprintf(arguments, sizeof arguments, "\"%.120s\" ALL QUIET FORCE", launcher->unpacked);
            runner_run(runner, "RAM:", "C:Delete", arguments, launcher->output, &code);
        }
        LaunchResult result = launcher->result;
        if (result != LAUNCH_WRONG_VERSION && result != LAUNCH_ERROR && result != LAUNCH_AT_ONCE
            && result != LAUNCH_NOT_UNPACKED && result != LAUNCH_NO_SLAVE)
            break;
        /* On to the next record at once (3.4); the state names the one that runs. */
        if (launcher_next(launcher) != LAUNCH_STARTED)
            break;
        state_set_result(launcher->state, game->id, launcher->record, 0, 0);
        state_save(launcher->state);
        log_add(launcher->log, "start %d: %s in %s", launcher->record + 1, launcher->arguments, launcher->drawer);
        if (launcher_launch(launcher)->method == METHOD_ARCHIVE)
            unpacked = launcher_unpack(launcher, true);
    }
    launcher->returned = clock_ms();
    /* A setting not known stays off: the device's default as far as known (its thea1200_system.uae
       has no cachesize line, thea1200-route-b.md 11.4). */
    if (launcher->prefs && launcher->jit[0] && strcmp(launcher->jit, "off") != 0)
        launcher_set_jit(launcher, launcher->jit);
    state_save(launcher->state);
    listeners_call(&launcher->listeners, LAUNCH_TAKE_BACK, launcher->game);
}

LaunchResult launcher_last_result(const Launcher *launcher, uint32_t game)
{
    const Game *record = &launcher->catalog->games[game];
    StateGame last = state_game(launcher->state, record->id);
    static const LaunchResult ours[] = {[STATE_AT_ONCE] = LAUNCH_AT_ONCE, [STATE_NOT_UNPACKED] = LAUNCH_NOT_UNPACKED,
        [STATE_NO_SLAVE] = LAUNCH_NO_SLAVE};
    if (last.result == 0)
        return LAUNCH_FINE;
    if (last.result < sizeof ours / sizeof ours[0])
        return ours[last.result];
    const LaunchMethod *method =
        last.launch < record->launches ? launcher_method(launcher->catalog->launches[record->launch + last.launch].method)
                                       : NULL;
    return method ? method->meaning(last.result) : LAUNCH_ERROR;
}

const Launch *launcher_launch(const Launcher *launcher)
{
    return &launcher->catalog->launches[launcher->catalog->games[launcher->game].launch + launcher->record];
}
