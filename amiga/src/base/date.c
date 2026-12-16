#include "base/date.h"

Date date_from_amiga(uint32_t seconds)
{
    /* Days since 0000-03-01 to a date, as in Howard Hinnant's civil_from_days; 1978-01-01 is day
       2922 after 1970-01-01. */
    uint32_t days = seconds / 86400 + 2922 + 719468;
    uint32_t era = days / 146097, day_of_era = days % 146097;
    uint32_t year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    uint32_t day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    uint32_t month = (5 * day_of_year + 2) / 153, day = day_of_year - (153 * month + 2) / 5 + 1;
    month = month < 10 ? month + 3 : month - 9;
    Date date = {(uint16_t)(era * 400 + year_of_era + (month <= 2)), (uint8_t)month, (uint8_t)day,
        (uint8_t)(seconds % 86400 / 3600), (uint8_t)(seconds % 3600 / 60)};
    return date;
}
