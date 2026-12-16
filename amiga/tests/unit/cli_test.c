#include "check.h"

#include "cli.h"

#include <string.h>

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
