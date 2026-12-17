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

bool log_keep_previous(const char *folder)
{
    char last[256], tmp[256], previous[256];
    if (!file_join(last, sizeof last, folder, "log.txt") || !file_join(tmp, sizeof tmp, folder, "log.new")
        || !file_join(previous, sizeof previous, folder, "log-previous.txt"))
        return false;
    return file_rename(file_exists(last) ? last : tmp, previous);
}

bool log_save(const Log *log, const char *folder)
{
    return log_save_as(log, folder, "log");
}

bool log_save_as(const Log *log, const char *folder, const char *name)
{
    char file[64], path[256], tmp[256];
    return snprintf(file, sizeof file, "%s.txt", name) < (int)sizeof file && file_join(path, sizeof path, folder, file)
        && snprintf(file, sizeof file, "%s.new", name) < (int)sizeof file && file_join(tmp, sizeof tmp, folder, file)
        && file_replace(path, tmp, log->text, log->used);
}
