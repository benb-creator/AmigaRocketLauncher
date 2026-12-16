/* Milliseconds of a steady clock; only differences mean something (it wraps after 49 days).
   The implementation is sys/clock_amiga.c (timer.device's E-clock) or host/clock_posix.c. */
#ifndef ARL_BASE_CLOCK_H
#define ARL_BASE_CLOCK_H

#include "base/types.h"

/* Makes clock_ms work; on AmigaOS it opens timer.device. */
bool clock_open(void);
void clock_close(void);
uint32_t clock_ms(void);

#endif
