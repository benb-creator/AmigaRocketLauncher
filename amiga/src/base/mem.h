/* Memory with a count of the bytes in use and a limit: the only place that allocates. */
#ifndef ARL_BASE_MEM_H
#define ARL_BASE_MEM_H

#include "base/types.h"

typedef struct {
    uint32_t used;  /* bytes handed out */
    uint32_t limit; /* mem_alloc refuses what would go beyond */
} Mem;

void mem_init(Mem *mem, uint32_t limit);
/* A block of size bytes, or NULL when the limit or the system refuses it. */
void *mem_alloc(Mem *mem, uint32_t size);
/* Gives back a block of mem_alloc; NULL is ignored. */
void mem_free(Mem *mem, void *block);

#endif
