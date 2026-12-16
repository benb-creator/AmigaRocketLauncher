#define _POSIX_C_SOURCE 200809L

#include "base/clock.h"

#include <time.h>

bool clock_open(void)
{
    return true;
}

void clock_close(void)
{
}

uint32_t clock_ms(void)
{
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint32_t)((uint64_t)now.tv_sec * 1000 + (uint64_t)now.tv_nsec / 1000000);
}
