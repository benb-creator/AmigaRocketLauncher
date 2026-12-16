/* The InputSource of AmigaOS: the window's messages, a timer.device request for the waits, Ctrl-C,
   and the pad through lowlevel.library (thea1200-frontend.md 2, 5.3). */
#ifndef ARL_SYS_INPUT_H
#define ARL_SYS_INPUT_H

#include "ui/input.h"

typedef struct {
    InputSource source; /* first */
    struct Window *window;
    struct MsgPort *port;
    struct timerequest *timer;
    bool broken; /* Ctrl-C came and is not reported yet */
} AmigaInput;

bool amiga_input_open(AmigaInput *input);
void amiga_input_close(AmigaInput *input);

#endif
