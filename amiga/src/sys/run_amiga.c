#include "base/runner.h"

#include <dos/dos.h>
#include <dos/dostags.h>
#include <proto/dos.h>
#include <string.h>

bool runner_run(Runner *runner, const char *drawer, const char *program, const char *arguments, int32_t *code)
{
    runner->runs++;
    /* The Shell that runs the line has no PROGDIR:, so the program goes by its full name. */
    char line[1024];
    BPTR lock = Lock((CONST_STRPTR)program, ACCESS_READ);
    bool named = lock && NameFromLock(lock, (STRPTR)line + 1, sizeof line - 2);
    size_t length = named ? strlen(line + 1) + 1 : 0, rest = strlen(arguments);
    if (lock)
        UnLock(lock);
    BPTR folder = named && length + 2 + rest < sizeof line ? Lock((CONST_STRPTR)drawer, ACCESS_READ) : 0;
    if (!folder) {
        runner->error = IoErr();
        return false;
    }
    line[0] = '"';
    line[length] = '"';
    line[length + 1] = ' ';
    memcpy(line + length + 2, arguments, rest + 1);
    BPTR input = Open((CONST_STRPTR)"NIL:", MODE_OLDFILE), output = Open((CONST_STRPTR)"NIL:", MODE_NEWFILE);
    BPTR before = CurrentDir(folder);
    LONG result = input && output
        ? SystemTags((CONST_STRPTR)line, SYS_Input, input, SYS_Output, output, TAG_DONE)
        : -1;
    if (result == -1)
        runner->error = IoErr();
    CurrentDir(before);
    UnLock(folder);
    /* A synchronous run leaves both handles to the caller. */
    if (input)
        Close(input);
    if (output)
        Close(output);
    *code = result;
    return result != -1;
}
