/* The runner of the tests: notes each run and answers with the codes it is given. */
#ifndef ARL_HOST_RUN_FAKE_H
#define ARL_HOST_RUN_FAKE_H

#include "base/runner.h"

enum { RUN_NOTED = 4, RUN_FAILS = -1 };

struct RunScript {
    int32_t codes[RUN_NOTED]; /* of runs 1 to 4, in turn; RUN_FAILS: it could not run; 0 after */
    char drawers[RUN_NOTED][256], programs[RUN_NOTED][256], arguments[RUN_NOTED][512];
};

#endif
