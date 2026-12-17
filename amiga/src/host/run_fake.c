#include "host/run_fake.h"

#include <stdio.h>

/* Notes run number run; false when the script says it could not run. */
static bool runner_note(Runner *runner, uint32_t run, const char *drawer, const char *program, const char *arguments,
    const char *output)
{
    struct RunScript *script = runner->script;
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
    return true;
}

bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output,
    int32_t *code)
{
    uint32_t run = runner->runs++;
    struct RunScript *script = runner->script;
    *code = 0;
    runner->took = 60000;
    if (!script || run >= RUN_NOTED)
        return true;
    if (!runner_note(runner, run, drawer, program, arguments, output))
        return false;
    *code = script->codes[run];
    if (script->took[run])
        runner->took = script->took[run];
    return true;
}

bool runner_start(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output)
{
    uint32_t run = runner->runs++;
    struct RunScript *script = runner->script;
    /* Without a script nothing would ever be done: as if it could not be started. */
    if (!script || run >= RUN_NOTED)
        return false;
    if (!runner_note(runner, run, drawer, program, arguments, output))
        return false;
    FILE *done = script->done ? fopen(script->done, "wb") : NULL;
    if (done) {
        fprintf(done, "%ld\n", (long)script->codes[run]);
        fclose(done);
    }
    return true;
}

uint32_t runner_free_memory(Runner *runner)
{
    const struct RunScript *script = runner->script;
    return script && script->free ? script->free : 64u << 20;
}
