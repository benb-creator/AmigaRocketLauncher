/* The host's Display: the back buffer only, which can be saved as a picture (make shots). */
#ifndef ARL_HOST_DISPLAY_MEMORY_H
#define ARL_HOST_DISPLAY_MEMORY_H

#include "ui/display.h"

extern const DisplayKind display_memory;

/* The back buffer as a binary PPM file. */
bool display_memory_save(const Display *display, const char *path);

#endif
