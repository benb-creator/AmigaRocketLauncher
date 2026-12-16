#include "base/log.h"

#include "base/clock.h"
#include "base/file.h"

#include <stdarg.h>
#include <stdio.h>

void log_init(Log *log)
{
    log->used = 0;
    log->start = clock_ms();
}

void log_add(Log *log, const char *format, ...)
{
    char *line = log->text + log->used;
    uint32_t room = sizeof log->text - log->used;
    int stamp = snprintf(line, room, "%6lu ", (unsigned long)(clock_ms() - log->start));
    if (stamp < 0 || (uint32_t)stamp >= room)
        return;
    va_list args;
    va_start(args, format);
    int written = vsnprintf(line + stamp, room - (uint32_t)stamp, format, args);
    va_end(args);
    uint32_t length = (uint32_t)stamp + (uint32_t)written + 1;
    if (written < 0 || length > room)
        return;
    line[length - 1] = '\n';
    log->used += length;
}

bool log_save(const Log *log, const char *folder)
{
    char path[256], tmp[256];
    return file_join(path, sizeof path, folder, "log.txt")
        && file_join(tmp, sizeof tmp, folder, "log.new") && file_replace(path, tmp, log->text, log->used);
}
