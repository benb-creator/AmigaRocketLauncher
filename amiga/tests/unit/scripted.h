/* For the tests of input, widgets and App: a scripted InputSource with its own clock, and an ARL
   folder with the sample catalog and fonts. */
#ifndef ARL_TESTS_SCRIPTED_H
#define ARL_TESTS_SCRIPTED_H

#include "ui/input.h"

typedef struct {
    InputSource source; /* first */
    uint32_t now;
    RawEvent events[64];
    uint32_t times[64];
    uint32_t count, next;
    uint32_t pad[2];       /* what ReadJoyPort reports per port */
    uint32_t pad_reads[2];
    uint32_t last_wait;    /* ms asked by the last wait */
    bool pointer_shown;
    void *window;
} Script;

void script_init(Script *script);
/* An event that comes at time at. */
void script_add(Script *script, uint32_t at, RawEvent event);
void script_key(Script *script, uint32_t at, uint8_t code, bool down, char letter, uint8_t qualifiers);
/* An ARL folder in the tests' folder: ui/ with the sample font and icons under every name, an empty
   state/, and catalog/ with the sample catalog unless without_catalog. */
const char *script_folder(const char *name, bool without_catalog);

#endif
