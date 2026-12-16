#include "check.h"

#include "base/file.h"
#include "host/display_memory.h"
#include "ui/bench.h"

#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

/* An ARL folder in the tests' folder whose ui/ has the sample font and icons under every name. */
static const char *make_folder(void)
{
    static char folder[256], ui[300], state[300];
    snprintf(folder, sizeof folder, "%.200s", test_path("bench"));
    snprintf(ui, sizeof ui, "%s/ui", folder);
    snprintf(state, sizeof state, "%s/state", folder);
    mkdir(folder, 0755), mkdir(ui, 0755), mkdir(state, 0755);
    static const char *const names[] = {"title-xl.fnt", "title.fnt", "body.fnt", "label.fnt", "meta.fnt",
        "icons-24.fnt", "icons-19.fnt", "shapes.fnt"};
    for (int i = 0; i < 8; i++) {
        File file;
        CHECK(file_open(&file, i == 5 || i == 6 ? "tests/fixtures/ui/icons-19.fnt" : "tests/fixtures/ui/meta.fnt"));
        uint8_t *data = malloc(file.size);
        CHECK(file_read(&file, 0, data, file.size));
        char path[600], tmp[700];
        snprintf(path, sizeof path, "%s/%s", ui, names[i]);
        snprintf(tmp, sizeof tmp, "%s.tmp", path);
        CHECK(file_replace(path, tmp, data, file.size));
        free(data);
        file_close(&file);
    }
    return folder;
}

static void no_pause(uint32_t ms)
{
    (void)ms;
}

void test_bench_logs_its_times(void)
{
    const char *folder = make_folder();
    Mem mem;
    mem_init(&mem, UINT32_MAX);
    const DisplayKind *kinds[] = {&display_memory, NULL};
    FILE *out = tmpfile();
    CHECK(bench_run(kinds, &mem, folder, "host", no_pause, out) == 0);
    CHECK(mem.used == 0);
    fclose(out);
    char path[600];
    snprintf(path, sizeof path, "%s/state/log.txt", folder);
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
