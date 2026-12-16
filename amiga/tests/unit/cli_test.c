#define _POSIX_C_SOURCE 200809L

#include "check.h"

#include "cli.h"

#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

/* What the command printed, and its return code in *code. */
static const char *run(int argc, char **argv, int *code)
{
    static char text[4096];
    FILE *out = tmpfile();
    *code = cli_run(argc, argv, out);
    rewind(out);
    size_t length = fread(text, 1, sizeof text - 1, out);
    text[length] = 0;
    fclose(out);
    return text;
}

void test_cli_version(void)
{
    char *argv[] = {"arl", "version"};
    int code;
    CHECK(strstr(run(2, argv, &code), ARL_VERSION) != NULL);
    CHECK(code == 0);
    CHECK(strstr(run(1, argv, &code), ARL_VERSION) != NULL);
}

void test_cli_refuses_unknown_commands(void)
{
    char *argv[] = {"arl", "dance"};
    int code;
    CHECK(strstr(run(2, argv, &code), "dance") != NULL);
    CHECK(code != 0);
}

void test_cli_lists_the_sample(void)
{
    char *argv[] = {"arl", "list", "tests/fixtures/catalog"};
    int code;
    const char *list = run(3, argv, &code);
    CHECK(code == 0);
    CHECK(strstr(list, "Agony") != NULL && strstr(list, "B\xF6rje's Quest") != NULL);
    CHECK(strstr(list, "Shooter > Run and gun") != NULL);
    CHECK(strstr(list, "Games/A/Agony/Agony.slave Preload") != NULL);
    CHECK(strstr(list, "next disk F9") != NULL && strstr(list, "kick34005.A500") != NULL);
    CHECK(strstr(list, "can't start on THEA1200: Hard files are not supported yet.") != NULL);
    CHECK(strstr(list, "does not return to ARL") != NULL && strstr(list, "not tested whether it returns") != NULL);
    CHECK(strstr(list, "Can't start on THEA1200: game list (1)") != NULL);
    CHECK(strstr(list, "    1993 (1)") != NULL);
    CHECK(strstr(list, "2026-12-16") != NULL);
}

void test_cli_list_without_a_catalog(void)
{
    char *argv[] = {"arl", "list", "tests/fixtures"};
    int code;
    CHECK(strstr(run(3, argv, &code), "No game list") != NULL);
    CHECK(code == 10);
}

void test_cli_plays_a_game(void)
{
    /* A stick with the sample catalog, WHDLoad and Agony's install; the fake runner answers 0. */
    char stick[512], path[1024], cwd[512];
    snprintf(stick, sizeof stick, "%s", test_path("cli-stick"));
    const char *folders[] = {"", "/ARL", "/ARL/state", "/Games", "/Games/A", "/Games/A/Agony"};
    for (size_t i = 0; i < sizeof folders / sizeof folders[0]; i++) {
        snprintf(path, sizeof path, "%s%s", stick, folders[i]);
        mkdir(path, 0755);
    }
    snprintf(path, sizeof path, "%s/ARL/catalog", stick);
    CHECK(getcwd(cwd, sizeof cwd) != NULL);
    char target[600];
    snprintf(target, sizeof target, "%s/tests/fixtures/catalog", cwd);
    CHECK(symlink(target, path) == 0);
    snprintf(path, sizeof path, "%s/ARL/WHDLoad", stick);
    fclose(fopen(path, "wb"));
    snprintf(path, sizeof path, "%s/Games/A/Agony/Agony.slave", stick);
    FILE *slave = fopen(path, "wb");
    fwrite("\0\0\3\xF3\x70\xFF\x4E\x75WHDLOADS\0\x11", 1, 18, slave);
    fclose(slave);
    snprintf(path, sizeof path, "%s/", stick);
    char *argv[] = {"arl", "play", "101", path};
    int code;
    const char *text = run(4, argv, &code);
    CHECK(code == 0);
    CHECK(strstr(text, "Agony, start 1: \"Agony.slave\" Preload") != NULL);
    CHECK(strstr(text, "start 1 returned 0") != NULL && strstr(text, "after WHDLoad returned") != NULL);
    snprintf(path, sizeof path, "%s/ARL/state/state.dat", stick);
    CHECK(access(path, F_OK) == 0);
    char *unknown[] = {"arl", "play", "999", stick};
    CHECK(strstr(run(4, unknown, &code), "No game with id 999") != NULL && code == 10);
}
