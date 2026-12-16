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
