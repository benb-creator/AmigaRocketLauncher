#include "base/mem.h"

#include <stdlib.h>

/* Kept in front of each block, so mem_free knows its size; the union keeps the block aligned. */
typedef union {
    uint32_t size;
    double align_double;
    void *align_pointer;
} Header;

void mem_init(Mem *mem, uint32_t limit)
{
    mem->used = 0;
    mem->limit = limit;
}

void *mem_alloc(Mem *mem, uint32_t size)
{
    if (size > mem->limit - mem->used || size > UINT32_MAX - sizeof(Header))
        return NULL;
    Header *header = malloc(sizeof(Header) + size);
    if (!header)
        return NULL;
    header->size = size;
    mem->used += size;
    return header + 1;
}

void mem_free(Mem *mem, void *block)
{
    if (!block)
        return;
    Header *header = (Header *)block - 1;
    mem->used -= header->size;
    free(header);
}
