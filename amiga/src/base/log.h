/* Lines for ARL/state/log.txt (thea1200-frontend.md 3.7): kept in memory, written as a whole
   with file_replace. Each line starts with the milliseconds since log_init. */
#ifndef ARL_BASE_LOG_H
#define ARL_BASE_LOG_H

#include "base/types.h"

typedef struct {
    char text[4096];
    uint32_t used;
    uint32_t start;
} Log;

void log_init(Log *log);
/* Adds one line; a line that doesn't fit any more is dropped. */
void log_add(Log *log, const char *format, ...) __attribute__((format(printf, 2, 3)));
/* At start, before the first log_save: the last run's log.txt becomes log-previous.txt in place of
   an older one, so a restart keeps it, and there are never more than two. A log.new without
   log.txt (a log_save cut off between delete and rename) is that last log. False when there is none. */
bool log_keep_previous(const char *folder);
/* Writes the lines as log.txt in folder (ARL/state, made by ARL on the PC). */
bool log_save(const Log *log, const char *folder);
/* The same as name.txt (through name.new): arl bench writes bench.txt, so the last run's log stays. */
bool log_save_as(const Log *log, const char *folder, const char *name);

#endif
