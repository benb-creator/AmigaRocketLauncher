#include "cli.h"

#include <string.h>

int cli_run(int argc, char **argv, FILE *out)
{
    const char *command = argc > 1 ? argv[1] : "version";
    if (strcmp(command, "version") == 0) {
        fprintf(out, "Amiga Rocket Launcher %s (%s)\n", ARL_VERSION, ARL_DATE);
        return 0;
    }
    fprintf(out, "Unknown command \"%s\". Commands: version\n", command);
    return 10;
}
