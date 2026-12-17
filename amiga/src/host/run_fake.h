/* The runner of the tests: notes each run and answers with the codes it is given. */
#ifndef ARL_HOST_RUN_FAKE_H
#define ARL_HOST_RUN_FAKE_H

#include "base/runner.h"

enum { RUN_NOTED = 6, RUN_FAILS = -1 };

struct RunScript {
    int32_t codes[RUN_NOTED]; /* of runs 1 to 6, in turn; RUN_FAILS: it could not run; 0 after */
    uint32_t took[RUN_NOTED]; /* how long each ran in ms; 0: a minute, as a game that was played */
    const char *said[RUN_NOTED]; /* what each wrote to its output file; NULL: nothing, and no file */
    /* A run started without waiting (runner_start) is done once it wrote its code into done. */
    const char *done;
    uint32_t free;            /* runner_free_memory; 0: 64 MB */
    char drawers[RUN_NOTED][256], programs[RUN_NOTED][256], arguments[RUN_NOTED][512], outputs[RUN_NOTED][256];
};

#endif
