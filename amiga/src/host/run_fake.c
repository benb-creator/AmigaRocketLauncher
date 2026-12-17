#include "host/run_fake.h"

#include <stdio.h>

bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output,
    int32_t *code)
{
    uint32_t run = runner->runs++;
    struct RunScript *script = runner->script;
    *code = 0;
    runner->took = 60000;
    if (!script || run >= RUN_NOTED)
        return true;
    snprintf(script->drawers[run], sizeof script->drawers[run], "%s", drawer);
    snprintf(script->programs[run], sizeof script->programs[run], "%s", program);
    snprintf(script->arguments[run], sizeof script->arguments[run], "%s", arguments);
    snprintf(script->outputs[run], sizeof script->outputs[run], "%s", output);
    /* A run that writes nothing leaves no file, as good as AmigaOS's empty new one. */
    FILE *said = script->said[run] ? fopen(output, "wb") : NULL;
    if (said) {
        fputs(script->said[run], said);
        fclose(said);
    } else
        remove(output);
    if (script->codes[run] == RUN_FAILS) {
        runner->error = 205;
        return false;
    }
    *code = script->codes[run];
    if (script->took[run])
        runner->took = script->took[run];
    return true;
}
