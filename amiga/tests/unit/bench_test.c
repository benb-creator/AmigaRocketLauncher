#include "check.h"
#include "scripted.h"

#include "base/file.h"
#include "host/display_memory.h"
#include "ui/bench.h"

#include <string.h>

static void no_pause(uint32_t ms)
{
    (void)ms;
}

void test_bench_logs_its_times(void)
{
    const char *folder = script_folder("bench", true);
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    const DisplayKind *kinds[] = {&display_memory, NULL};
    FILE *out = tmpfile();
    CHECK(bench_run(kinds, &mem, folder, "host", no_pause, out) == 0);
    CHECK(mem.used == 0);
    fclose(out);
    char path[600];
    snprintf(path, sizeof path, "%s/state/bench.txt", folder);
    File log;
    CHECK(file_open(&log, path));
    static char text[4096];
    CHECK(log.size < sizeof text && file_read(&log, 0, text, log.size));
    file_close(&log);
    CHECK(strstr(text, "screen: memory") != NULL);
    CHECK(strstr(text, "bench: fill 1280x720:") != NULL && strstr(text, "copy 1280x720 to the screen") != NULL);
    CHECK(strstr(text, "target 20 ms") != NULL && strstr(text, "made up") != NULL);
}

void test_bench_without_fonts(void)
{
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    const DisplayKind *kinds[] = {&display_memory, NULL};
    FILE *out = tmpfile();
    CHECK(bench_run(kinds, &mem, "tests/fixtures", "host", no_pause, out) == 10);
    fclose(out);
    CHECK(mem.used == 0);
}
