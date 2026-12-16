#include "base/file.h"

#include <string.h>

bool file_join(char *out, uint32_t size, const char *dir, const char *name)
{
    size_t dir_length = strlen(dir), name_length = strlen(name);
    bool separator = dir_length > 0 && dir[dir_length - 1] != ':' && dir[dir_length - 1] != '/';
    if (dir_length + separator + name_length >= size)
        return false;
    memcpy(out, dir, dir_length);
    out[dir_length] = '/';
    memcpy(out + dir_length + separator, name, name_length + 1);
    return true;
}
