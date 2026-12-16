/* The commands without graphics: "arl version", and none while the UI is not built. */
#ifndef ARL_CLI_H
#define ARL_CLI_H

#include <stdio.h>

/* Runs the command of argv on out and returns the AmigaDOS return code. */
int cli_run(int argc, char **argv, FILE *out);

#endif
