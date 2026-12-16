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
/* Writes the lines as log.txt in folder (ARL/state, made by ARL on the PC). */
bool log_save(const Log *log, const char *folder);

#endif
