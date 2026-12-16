/* arl, the front end on the THEA1200 (thea1200-frontend.md). */
#include "base/clock.h"
#include "cli.h"
#include "logic/launcher.h"
#include "sys/display.h"
#include "sys/input.h"
#include "sys/system.h"
#include "ui/app.h"
#include "ui/bench.h"

#include <dos/dosextens.h>
#include <proto/exec.h>

#include <string.h>

/* For AmigaOS's Version command. */
__attribute__((used)) static const char version_tag[] = "$VER: arl " ARL_VERSION " (" ARL_DATE ")";

/* The backends in the order to try (thea1200-frontend.md 5.4). */
static const DisplayKind *const displays[] = {&display_p96, &display_cgx, &display_chunky8, NULL};

/* arl: the UI until Quit to Workbench. */
static int run(void)
{
    uint32_t free_memory = system_free_memory();
    char system[256];
    system_open(system, sizeof system);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    /* Off the stack: the App holds fonts, log and screens, some 40 KB. */
    App *app = mem_alloc(&mem, sizeof *app);
    AmigaInput input;
    int code = 20;
    if (app && clock_open() && amiga_input_open(&input)) {
        AppSetup setup = {displays, &input.source, "PROGDIR:", free_memory, system, system_alert, stdout};
        code = app_run(app, &mem, &setup);
        amiga_input_close(&input);
    }
    clock_close();
    mem_free(&mem, app);
    system_close();
    return code;
}

/* arl bench [p96 | cgx | chunky8]: with one backend only when named. */
static int bench(int argc, char **argv)
{
    const DisplayKind *one[2] = {NULL, NULL};
    for (int i = 0; argc > 2 && displays[i]; i++)
        if (strcmp(argv[2], displays[i]->name) == 0)
            one[0] = displays[i];
    if (argc > 2 && !one[0]) {
        printf("Unknown backend \"%s\". Backends: p96, cgx, chunky8\n", argv[2]);
        return 10;
    }
    char system[256];
    system_open(system, sizeof system);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    int code = clock_open() ? bench_run(argc > 2 ? one : displays, &mem, "PROGDIR:", system, system_pause, stdout) : 20;
    clock_close();
    system_close();
    return code;
}

/* What arl play does in place of the UI around a game (thea1200-frontend.md 3.3 steps 5 and 7):
   the screen is given back, and opened again with a page in bg copied to it, which is timed. */
typedef struct {
    Display display;
    Mem *mem;
    Log log;
    bool open;
    uint32_t took; /* ms to take the screen again */
} PlayScreen;

static void play_screen(void *observer, int what, uint32_t game)
{
    PlayScreen *screen = observer;
    (void)game;
    if (what == LAUNCH_GIVE_BACK && screen->open) {
        display_close(&screen->display);
        screen->open = false;
    }
    if (what != LAUNCH_TAKE_BACK)
        return;
    uint32_t start = clock_ms();
    screen->open = display_open(&screen->display, screen->mem, displays, &screen->log) == DISPLAY_OK;
    if (screen->open) {
        Rect all = rect_make(0, 0, screen->display.width, screen->display.height);
        display_flush(&screen->display, &all, 1);
    }
    screen->took = clock_ms() - start;
}

/* arl play <game id> [stick]: cli_play with a screen to take back. */
static int play(int argc, char **argv)
{
    char system[256];
    system_open(system, sizeof system);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    PlayScreen *screen = clock_open() ? mem_alloc(&mem, sizeof *screen) : NULL;
    int code = 20;
    if (screen) {
        memset(screen, 0, sizeof *screen);
        screen->mem = &mem;
        log_init(&screen->log);
        code = cli_play(argv[2], argc > 3 ? argv[3] : "PROGDIR:/", (Listener){play_screen, screen}, stdout);
        fwrite(screen->log.text, 1, screen->log.used, stdout);
        printf("Screen taken again in %lu ms: %s\n", (unsigned long)screen->took,
            screen->open ? screen->display.kind->name : "none");
        if (screen->open)
            display_close(&screen->display);
        mem_free(&mem, screen);
    }
    clock_close();
    system_close();
    return code;
}

int main(int argc, char **argv)
{
    /* No "Please insert volume" requesters: a missing file is an answer, not a question (5.6). */
    struct Process *self = (struct Process *)FindTask(NULL);
    APTR window = self->pr_WindowPtr;
    self->pr_WindowPtr = (APTR)-1;
    int code = argc < 2 ? run()
        : strcmp(argv[1], "bench") == 0          ? bench(argc, argv)
        : argc > 2 && strcmp(argv[1], "play") == 0 ? play(argc, argv)
                                                 : cli_run(argc, argv, stdout);
    self->pr_WindowPtr = window;
    return code;
}
