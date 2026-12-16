/* The Display backends of AmigaOS (thea1200-frontend.md 5.4) and what they share. */
#ifndef ARL_SYS_DISPLAY_H
#define ARL_SYS_DISPLAY_H

#include "ui/display.h"

/* Picasso96API.library, cybergraphics.library, and 8 bit through WriteChunkyPixels. */
extern const DisplayKind display_p96, display_cgx, display_chunky8;

/* Opens 1280×720 in the first of depths the display database has, as an own screen with one
   borderless window over it for input; sets display->mode, screen and window. */
DisplayError amiga_screen_open(Display *display, const uint8_t *depths, uint32_t depth_count);
void amiga_screen_close(Display *display);

#endif
