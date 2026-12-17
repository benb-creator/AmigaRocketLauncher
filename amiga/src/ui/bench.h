/* arl bench (thea1200-frontend.md 1.5, 5.4): how long drawing into the back buffer, copying to the
   screen and reading tiles take, against the targets of 1.5; written to ARL/state/bench.txt, so
   the last run's log.txt stays. Then a test page of colours, pictures, fonts, icons and shapes
   stays on the screen for 5 seconds. */
#ifndef ARL_UI_BENCH_H
#define ARL_UI_BENCH_H

#include "ui/display.h"

#include <stdio.h>

/* folder is the ARL folder (ui/, catalog/, state/); system what main found, for the log; pause
   waits the given milliseconds. Returns the AmigaDOS return code. */
int bench_run(const DisplayKind *const *kinds, Mem *mem, const char *folder, const char *system,
    void (*pause)(uint32_t ms), FILE *out);

#endif
