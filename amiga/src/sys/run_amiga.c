#include "base/runner.h"

#include "base/clock.h"

#include <dos/dos.h>
#include <dos/dostags.h>
#include <exec/memory.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <string.h>

/* The line that runs program with arguments, the program by its full name, as the Shell that
   runs it has no PROGDIR:; false when it doesn't fit or the program is not there. */
static bool runner_line(Runner *runner, char *line, size_t size, const char *program, const char *arguments)
{
    BPTR lock = Lock((CONST_STRPTR)program, ACCESS_READ);
    bool named = lock && NameFromLock(lock, (STRPTR)line + 1, (LONG)size - 2);
    size_t length = named ? strlen(line + 1) + 1 : 0, rest = strlen(arguments);
    if (!named || length + 2 + rest >= size) {
        runner->error = lock ? ERROR_LINE_TOO_LONG : IoErr();
        if (lock)
            UnLock(lock);
        return false;
    }
    UnLock(lock);
    line[0] = '"';
    line[length] = '"';
    line[length + 1] = ' ';
    memcpy(line + length + 2, arguments, rest + 1);
    return true;
}

bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output,
    int32_t *code)
{
    runner->runs++;
    runner->error = 0;
    char line[1024];
    BPTR folder = runner_line(runner, line, sizeof line, program, arguments) ? Lock((CONST_STRPTR)drawer, ACCESS_READ) : 0;
    if (!folder) {
        runner->error = runner->error ? runner->error : IoErr();
        return false;
    }
    BPTR input = Open((CONST_STRPTR)"NIL:", MODE_OLDFILE), said = Open((CONST_STRPTR)output, MODE_NEWFILE);
    if (!said)
        said = Open((CONST_STRPTR)"NIL:", MODE_NEWFILE);
    BPTR before = CurrentDir(folder);
    uint32_t start = clock_ms();
    LONG result = input && said ? SystemTags((CONST_STRPTR)line, SYS_Input, input, SYS_Output, said, TAG_DONE) : -1;
    runner->took = clock_ms() - start;
    if (result == -1)
        runner->error = IoErr();
    CurrentDir(before);
    UnLock(folder);
    /* A synchronous run leaves both handles to the caller. */
    if (input)
        Close(input);
    if (said)
        Close(said);
    *code = result;
    return result != -1;
}

bool runner_start(Runner *runner, const char *drawer, const char *program, const char *arguments, const char *output)
{
    runner->runs++;
    runner->error = 0;
    char line[1024];
    BPTR folder = runner_line(runner, line, sizeof line, program, arguments) ? Lock((CONST_STRPTR)drawer, ACCESS_READ) : 0;
    if (!folder) {
        runner->error = runner->error ? runner->error : IoErr();
        return false;
    }
    BPTR input = Open((CONST_STRPTR)"NIL:", MODE_OLDFILE), said = Open((CONST_STRPTR)output, MODE_NEWFILE);
    if (!said)
        said = Open((CONST_STRPTR)"NIL:", MODE_NEWFILE);
    BPTR before = CurrentDir(folder);
    /* The new process closes both handles itself (dos.library SystemTagList). */
    LONG result = input && said
        ? SystemTags((CONST_STRPTR)line, SYS_Input, input, SYS_Output, said, SYS_Asynch, TRUE, TAG_DONE)
        : -1;
    if (result == -1) {
        runner->error = IoErr();
        if (input)
            Close(input);
        if (said)
            Close(said);
    }
    CurrentDir(before);
    UnLock(folder);
    return result != -1;
}

uint32_t runner_free_memory(Runner *runner)
{
    (void)runner;
    return (uint32_t)AvailMem(MEMF_ANY);
}
