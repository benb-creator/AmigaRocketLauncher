/* Observers of an object (thea1200-frontend.md 5.2): the object calls them after a change is
   complete, never from inside another call to a listener. */
#ifndef ARL_BASE_LISTENER_H
#define ARL_BASE_LISTENER_H

#include "base/types.h"

/* what: the object's kind of change; index: what changed, by the object's own numbering. */
typedef struct {
    void (*call)(void *observer, int what, uint32_t index);
    void *observer;
} Listener;

/* The few observers of one object. */
typedef struct {
    Listener items[4];
    uint32_t count;
} Listeners;

/* false when there are already four. */
static inline bool listeners_add(Listeners *listeners, Listener listener)
{
    if (listeners->count == sizeof listeners->items / sizeof listeners->items[0])
        return false;
    listeners->items[listeners->count++] = listener;
    return true;
}

static inline void listeners_remove(Listeners *listeners, void *observer)
{
    for (uint32_t i = 0; i < listeners->count; i++) {
        if (listeners->items[i].observer == observer)
            listeners->items[i--] = listeners->items[--listeners->count];
    }
}

static inline void listeners_call(const Listeners *listeners, int what, uint32_t index)
{
    for (uint32_t i = 0; i < listeners->count; i++)
        listeners->items[i].call(listeners->items[i].observer, what, index);
}

#endif
