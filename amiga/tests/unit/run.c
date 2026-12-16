/* Runs every test the Makefile listed in tests.inc. Usage: tests <empty folder for files> */
#include "check.h"

#include <stdio.h>
#include <string.h>

#define TEST(name) void name(void);
#include "tests.inc"
#undef TEST

static const struct {
    const char *name;
    void (*run)(void);
} tests[] = {
#define TEST(name) {#name, name},
#include "tests.inc"
#undef TEST
};

static const char *folder;
static int failures;

void test_fail(const char *file, int line, const char *what)
{
    fprintf(stderr, "%s:%d: failed: %s\n", file, line, what);
    failures++;
}

const char *test_path(const char *name)
{
    static char path[512];
    snprintf(path, sizeof path, "%s/%s", folder, name);
    return path;
}

int main(int argc, char **argv)
{
    if (argc != 2) {
        fprintf(stderr, "usage: %s <empty folder>\n", argv[0]);
        return 2;
    }
    folder = argv[1];
    int count = (int)(sizeof tests / sizeof tests[0]);
    for (int i = 0; i < count; i++) {
        int before = failures;
        tests[i].run();
        if (failures > before)
            fprintf(stderr, "FAIL %s\n", tests[i].name);
    }
    printf("%d tests, %d failed checks\n", count, failures);
    return failures ? 1 : 0;
}
