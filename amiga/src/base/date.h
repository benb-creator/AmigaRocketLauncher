/* Dates of the Amiga's clock, which counts seconds from 1978-01-01 00:00. */
#ifndef ARL_BASE_DATE_H
#define ARL_BASE_DATE_H

#include "base/types.h"

typedef struct {
    uint16_t year;
    uint8_t month, day, hour, minute; /* month and day from 1 */
} Date;

Date date_from_amiga(uint32_t seconds);

#endif
