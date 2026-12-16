/* arl, the front end on the THEA1200 (thea1200-frontend.md). */
#include "base/clock.h"
#include "cli.h"
#include "logic/launcher.h"
#include "sys/display.h"
#include "ui/bench.h"

#include <dos/dosextens.h>
#include <exec/memory.h>
#include <proto/dos.h>
#include <proto/exec.h>

#include <string.h>

/* For AmigaOS's Version command. */
__attribute__((used)) static const char version_tag[] = "$VER: arl " ARL_VERSION " (" ARL_DATE ")";

/* The optional libraries. Their bases are defined here, so that libnix does not open them itself
   and end the program when one is missing. */
struct Library *P96Base, *CyberGfxBase, *LowLevelBase, *KeymapBase;

/* Opens the optional libraries; system gets what was found and the free memory, for the log. */
static void open_libraries(char *system, size_t size)
{
    P96Base = OpenLibrary((CONST_STRPTR) "Picasso96API.library", 2);
    CyberGfxBase = OpenLibrary((CONST_STRPTR) "cybergraphics.library", 40);
    LowLevelBase = OpenLibrary((CONST_STRPTR) "lowlevel.library", 40);
    KeymapBase = OpenLibrary((CONST_STRPTR) "keymap.library", 37);
    struct Library *found[] = {P96Base, CyberGfxBase, LowLevelBase};
    const char *names[] = {"Picasso96API", "cybergraphics", "lowlevel"};
    size_t used = (size_t)snprintf(system, size, "Kickstart %u.%u, libraries:", SysBase->LibNode.lib_Version,
        SysBase->SoftVer);
    for (int i = 0; i < 3 && used < size; i++)
        used += (size_t)(found[i] ? snprintf(system + used, size - used, " %s %u.%u", names[i], found[i]->lib_Version,
            found[i]->lib_Revision) : snprintf(system + used, size - used, " no %s", names[i]));
    if (used < size)
        snprintf(system + used, size - used, "; free memory %lu, chip %lu, largest block %lu",
            (unsigned long)AvailMem(MEMF_ANY), (unsigned long)AvailMem(MEMF_CHIP),
            (unsigned long)AvailMem(MEMF_ANY | MEMF_LARGEST));
}

static void close_libraries(void)
{
    struct Library *all[] = {P96Base, CyberGfxBase, LowLevelBase, KeymapBase};
    for (int i = 0; i < 4; i++)
        if (all[i])
            CloseLibrary(all[i]);
}

static void pause_ms(uint32_t ms)
{
    Delay((LONG)(ms / 20));
}

/* arl bench [p96 | cgx | chunky8]: with one backend only when named. */
static int bench(int argc, char **argv)
{
    static const DisplayKind *const all[] = {&display_p96, &display_cgx, &display_chunky8, NULL};
    const DisplayKind *one[2] = {NULL, NULL};
    for (int i = 0; argc > 2 && all[i]; i++)
        if (strcmp(argv[2], all[i]->name) == 0)
            one[0] = all[i];
    if (argc > 2 && !one[0]) {
        printf("Unknown backend \"%s\". Backends: p96, cgx, chunky8\n", argv[2]);
        return 10;
    }
    char system[256];
    open_libraries(system, sizeof system);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    int code = clock_open() ? bench_run(argc > 2 ? one : all, &mem, "PROGDIR:", system, pause_ms, stdout) : 20;
    clock_close();
    close_libraries();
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
    static const DisplayKind *const kinds[] = {&display_p96, &display_cgx, &display_chunky8, NULL};
    PlayScreen *screen = observer;
    (void)game;
    if (what == LAUNCH_GIVE_BACK && screen->open) {
        display_close(&screen->display);
        screen->open = false;
    }
    if (what != LAUNCH_TAKE_BACK)
        return;
    uint32_t start = clock_ms();
    screen->open = display_open(&screen->display, screen->mem, kinds, &screen->log) == DISPLAY_OK;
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
    open_libraries(system, sizeof system);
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
    close_libraries();
    return code;
}

int main(int argc, char **argv)
{
    /* No "Please insert volume" requesters: a missing file is an answer, not a question (5.6). */
    struct Process *self = (struct Process *)FindTask(NULL);
    APTR window = self->pr_WindowPtr;
    self->pr_WindowPtr = (APTR)-1;
    int code = argc > 1 && strcmp(argv[1], "bench") == 0 ? bench(argc, argv)
        : argc > 2 && strcmp(argv[1], "play") == 0     ? play(argc, argv)
                                                       : cli_run(argc, argv, stdout);
    self->pr_WindowPtr = window;
    return code;
}
