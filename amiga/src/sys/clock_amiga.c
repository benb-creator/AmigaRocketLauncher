#include "base/clock.h"

#include <devices/timer.h>
#include <exec/io.h>
#include <proto/exec.h>
#include <proto/timer.h>

/* The device base that ReadEClock's call stub needs, like a library base (thea1200-frontend.md 5.2). */
struct Device *TimerBase;
static struct timerequest request;

bool clock_open(void)
{
    if (OpenDevice((CONST_STRPTR)TIMERNAME, UNIT_ECLOCK, &request.tr_node, 0) != 0)
        return false;
    TimerBase = request.tr_node.io_Device;
    return true;
}

void clock_close(void)
{
    if (!TimerBase)
        return;
    CloseDevice(&request.tr_node);
    TimerBase = NULL;
}

uint32_t clock_ms(void)
{
    struct EClockVal now;
    ULONG rate = ReadEClock(&now);
    return (uint32_t)((((uint64_t)now.ev_hi << 32) | now.ev_lo) * 1000 / rate);
}
