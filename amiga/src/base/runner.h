/* A program run in a folder and waited for (thea1200-frontend.md 3.3 step 6), or started to run
   beside ARL (unpacking a game), and the free memory they need: sys/run_amiga.c on AmigaOS,
   host/run_fake.c in the tests. */
#ifndef ARL_BASE_RUNNER_H
#define ARL_BASE_RUNNER_H

#include "base/types.h"

struct RunScript;

typedef struct {
    uint32_t runs;
    int32_t error;             /* why the last run could not run: AmigaDOS's IoErr */
    uint32_t took;             /* milliseconds the last run took */
    struct RunScript *script;  /* host/run_fake.c only: what it answers and notes; NULL: every run returns 0 */
} Runner;

/* Runs program with arguments, with drawer as current directory, input from NIL: and output into
   a new file output (NIL: when that can't be made), and waits; false when it could not be run,
   else its return code is in code. */
bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output,
    int32_t *code);

/* Starts program like runner_run but does not wait; the caller looks for what it leaves behind
   (a file it writes last). False when it could not be started. */
bool runner_start(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output);
/* Bytes of memory free now. */
uint32_t runner_free_memory(Runner *runner);

#endif
