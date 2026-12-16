#include "host/run_fake.h"

#include <stdio.h>

bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, int32_t *code)
{
    uint32_t run = runner->runs++;
    struct RunScript *script = runner->script;
    *code = 0;
    if (!script || run >= RUN_NOTED)
        return true;
    snprintf(script->drawers[run], sizeof script->drawers[run], "%s", drawer);
    snprintf(script->programs[run], sizeof script->programs[run], "%s", program);
    snprintf(script->arguments[run], sizeof script->arguments[run], "%s", arguments);
    if (script->codes[run] == RUN_FAILS) {
        runner->error = 205;
        return false;
    }
    *code = script->codes[run];
    return true;
}
