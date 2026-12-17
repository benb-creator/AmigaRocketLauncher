#define _XOPEN_SOURCE 700

#include "base/file.h"

#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

bool file_open(File *file, const char *path)
{
    int fd = open(path, O_RDONLY);
    if (fd < 0)
        return false;
    struct stat info;
    if (fstat(fd, &info) != 0 || !S_ISREG(info.st_mode) || info.st_size > INT32_MAX) {
        close(fd);
        return false;
    }
    file->handle = fd;
    file->size = (uint32_t)info.st_size;
    return true;
}

bool file_read(const File *file, uint32_t offset, void *buffer, uint32_t size)
{
    uint8_t *to = buffer;
    while (size > 0) {
        ssize_t got = pread((int)file->handle, to, size, (off_t)offset);
        if (got <= 0)
            return false;
        to += got;
        offset += (uint32_t)got;
        size -= (uint32_t)got;
    }
    return true;
}

void file_close(File *file)
{
    close((int)file->handle);
}

bool file_exists(const char *path)
{
    struct stat info;
    return stat(path, &info) == 0;
}

bool file_rename(const char *from, const char *to)
{
    return rename(from, to) == 0;
}

bool file_replace(const char *path, const char *tmp, const void *data, uint32_t size)
{
    int fd = open(tmp, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0)
        return false;
    const uint8_t *from = data;
    uint32_t left = size;
    while (left > 0) {
        ssize_t put = write(fd, from, left);
        if (put <= 0)
            break;
        from += put;
        left -= (uint32_t)put;
    }
    if (close(fd) != 0 || left > 0) {
        unlink(tmp);
        return false;
    }
    return rename(tmp, path) == 0;
}

bool file_delete(const char *path)
{
    return unlink(path) == 0;
}

bool file_full_name(const char *path, char *out, uint32_t size)
{
    char full[PATH_MAX];
    if (!realpath(path, full) || strlen(full) >= size)
        return false;
    strcpy(out, full);
    return true;
}
