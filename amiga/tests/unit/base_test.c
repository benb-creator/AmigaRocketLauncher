#include "check.h"

#include "base/be.h"
#include "base/clock.h"
#include "base/file.h"
#include "base/log.h"
#include "base/mem.h"

#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

static void write_file(const char *path, const char *text)
{
    FILE *f = fopen(path, "wb");
    CHECK(f != NULL);
    if (!f)
        return;
    fputs(text, f);
    fclose(f);
}

/* The content of path, or "" when it can't be read. */
static const char *read_file(const char *path)
{
    static char text[256];
    File file;
    if (!file_open(&file, path) || file.size >= sizeof text)
        return "";
    bool read = file_read(&file, 0, text, file.size);
    text[read ? file.size : 0] = 0;
    file_close(&file);
    return text;
}

void test_be_round_trip(void)
{
    uint8_t bytes[6];
    set_be32(bytes, 0x12345678u);
    set_be16(bytes + 4, 0xABCDu);
    CHECK(bytes[0] == 0x12 && bytes[3] == 0x78 && bytes[4] == 0xAB);
    CHECK(be32(bytes) == 0x12345678u);
    CHECK(be16(bytes + 4) == 0xABCDu);
}

void test_mem_counts_and_limits(void)
{
    Mem mem;
    mem_init(&mem, 1000);
    uint8_t *a = mem_alloc(&mem, 600);
    CHECK(a && mem.used == 600);
    CHECK(mem_alloc(&mem, 401) == NULL);
    CHECK(mem_alloc(&mem, UINT32_MAX) == NULL);
    uint8_t *b = mem_alloc(&mem, 400);
    CHECK(b && mem.used == 1000);
    memset(a, 1, 600);
    memset(b, 2, 400);
    mem_free(&mem, a);
    mem_free(&mem, NULL);
    CHECK(mem.used == 400);
    mem_free(&mem, b);
    CHECK(mem.used == 0);
}

void test_file_reads_at_an_offset(void)
{
    write_file(test_path("read.txt"), "0123456789");
    File file;
    CHECK(file_open(&file, test_path("read.txt")));
    CHECK(file.size == 10);
    char part[4] = {0};
    CHECK(file_read(&file, 6, part, 3));
    CHECK(strcmp(part, "678") == 0);
    CHECK(file_read(&file, 0, part, 3));
    CHECK(!file_read(&file, 8, part, 3));
    CHECK(!file_read(&file, 100, part, 1));
    file_close(&file);
}

void test_file_open_refuses_missing_files_and_folders(void)
{
    File file;
    CHECK(!file_open(&file, test_path("missing")));
    CHECK(!file_open(&file, test_path("")));
}

void test_file_exists(void)
{
    write_file(test_path("exists.txt"), "x");
    CHECK(file_exists(test_path("exists.txt")));
    CHECK(file_exists(test_path("")));
    CHECK(!file_exists(test_path("missing")));
}

void test_file_replace_swaps_in(void)
{
    char path[512], tmp[512];
    strcpy(path, test_path("state.dat"));
    strcpy(tmp, test_path("state.new"));
    CHECK(file_replace(path, tmp, "first", 5));
    CHECK(strcmp(read_file(path), "first") == 0);
    CHECK(file_replace(path, tmp, "second", 6));
    CHECK(strcmp(read_file(path), "second") == 0);
    CHECK(!file_exists(tmp));
}

void test_file_replace_keeps_the_old_file_when_writing_fails(void)
{
    char path[512];
    strcpy(path, test_path("kept.dat"));
    write_file(path, "old");
    CHECK(!file_replace(path, test_path("no/such/folder/kept.new"), "new", 3));
    CHECK(strcmp(read_file(path), "old") == 0);
}

void test_file_join(void)
{
    char out[20];
    CHECK(file_join(out, sizeof out, "DH2:", "ARL") && strcmp(out, "DH2:ARL") == 0);
    CHECK(file_join(out, sizeof out, "DH2:ARL", "start") && strcmp(out, "DH2:ARL/start") == 0);
    CHECK(file_join(out, sizeof out, "a/", "b") && strcmp(out, "a/b") == 0);
    CHECK(file_join(out, sizeof out, "", "b") && strcmp(out, "b") == 0);
    CHECK(file_join(out, sizeof out, "PROGDIR:", "catalog/x") && strcmp(out, "PROGDIR:catalog/x") == 0);
    CHECK(!file_join(out, sizeof out, "PROGDIR:catalog", "games.dat"));
}

void test_log_adds_lines_and_drops_what_does_not_fit(void)
{
    static Log log;
    log_init(&log);
    log_add(&log, "arl %s", "0.1.0");
    log_add(&log, "free %lu", 123ul);
    CHECK(log.used > 0 && log.text[log.used - 1] == '\n');
    static char text[sizeof log.text + 1];
    memcpy(text, log.text, log.used);
    text[log.used] = 0;
    CHECK(strstr(text, "arl 0.1.0\n") != NULL);
    CHECK(strstr(text, "free 123\n") != NULL);
    char line[1000];
    memset(line, 'x', sizeof line - 1);
    line[sizeof line - 1] = 0;
    for (int i = 0; i < 10; i++)
        log_add(&log, "%s", line);
    CHECK(log.used <= sizeof log.text && log.text[log.used - 1] == '\n');
    uint32_t full = log.used;
    log_add(&log, "%s", line);
    CHECK(log.used == full);
}

void test_log_keeps_the_previous_run(void)
{
    static Log log;
    char folder[512], path[512];
    strcpy(folder, test_path("logs"));
    mkdir(folder, 0755);
    CHECK(!log_keep_previous(folder));
    strcpy(path, test_path("logs/log.txt"));
    write_file(path, "first run");
    CHECK(log_keep_previous(folder));
    CHECK(!file_exists(path));
    strcpy(path, test_path("logs/log-previous.txt"));
    CHECK(strcmp(read_file(path), "first run") == 0);
    log_init(&log);
    log_add(&log, "second run");
    CHECK(log_save(&log, folder) && log_keep_previous(folder));
    CHECK(strstr(read_file(path), "second run") != NULL);
    /* A save cut off after deleting log.txt left log.new. */
    strcpy(path, test_path("logs/log.new"));
    write_file(path, "third run");
    CHECK(log_keep_previous(folder));
    strcpy(path, test_path("logs/log-previous.txt"));
    CHECK(strcmp(read_file(path), "third run") == 0);
    CHECK(!log_keep_previous(folder));
    CHECK(strcmp(read_file(path), "third run") == 0);
}

void test_clock_is_steady(void)
{
    CHECK(clock_open());
    uint32_t first = clock_ms();
    CHECK(clock_ms() - first < 1000);
    clock_close();
}
