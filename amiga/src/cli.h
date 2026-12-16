/* The commands without graphics: "arl version", "arl list" and "arl play". */
#ifndef ARL_CLI_H
#define ARL_CLI_H

#include "base/listener.h"

#include <stdio.h>

/* Runs the command of argv on out and returns the AmigaDOS return code. */
int cli_run(int argc, char **argv, FILE *out);
/* arl play <game id> [stick]: starts the game as Play does, without the launch screen, and prints
   the log with the times of 1.5. screen, when its call is set, hears the launcher before the log
   does, as the UI would: it gives back a screen and takes it again. Needs clock_open. */
int cli_play(const char *id, const char *stick, Listener screen, FILE *out);

#endif
