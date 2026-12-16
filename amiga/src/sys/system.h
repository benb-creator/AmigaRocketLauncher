/* What main needs of AmigaOS besides the backends and the input: the optional libraries, a
   requester in the system's font, a pause. Apart from main.c, whose headers would clash with
   AmigaOS's (Input, struct Screen). */
#ifndef ARL_SYS_SYSTEM_H
#define ARL_SYS_SYSTEM_H

#include "base/types.h"

/* Opens Picasso96API, cybergraphics, lowlevel and keymap when they are there; found gets them,
   their versions and the free memory, for the log. */
void system_open(char *found, size_t size);
void system_close(void);
/* Waits for the button. */
void system_alert(const char *headline, const char *text, const char *button);
void system_pause(uint32_t ms);
/* Bytes of memory free. */
uint32_t system_free_memory(void);

#endif
