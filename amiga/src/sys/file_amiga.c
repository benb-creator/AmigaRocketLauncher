#include "base/file.h"

#include <dos/dos.h>
#include <proto/dos.h>

bool file_open(File *file, const char *path)
{
    BPTR handle = Open((CONST_STRPTR)path, MODE_OLDFILE);
    if (!handle)
        return false;
    /* Seek returns the position before the move: the second call gives the size. */
    LONG size = Seek(handle, 0, OFFSET_END) < 0 ? -1 : Seek(handle, 0, OFFSET_BEGINNING);
    if (size < 0) {
        Close(handle);
        return false;
    }
    file->handle = (intptr_t)handle;
    file->size = (uint32_t)size;
    return true;
}

bool file_read(const File *file, uint32_t offset, void *buffer, uint32_t size)
{
    BPTR handle = (BPTR)file->handle;
    return Seek(handle, (LONG)offset, OFFSET_BEGINNING) >= 0 && Read(handle, buffer, (LONG)size) == (LONG)size;
}

void file_close(File *file)
{
    Close((BPTR)file->handle);
}

bool file_exists(const char *path)
{
    BPTR lock = Lock((CONST_STRPTR)path, ACCESS_READ);
    if (lock)
        UnLock(lock);
    return lock != 0;
}

bool file_rename(const char *from, const char *to)
{
    if (!file_exists(from))
        return false;
    DeleteFile((CONST_STRPTR)to);
    return Rename((CONST_STRPTR)from, (CONST_STRPTR)to);
}

bool file_replace(const char *path, const char *tmp, const void *data, uint32_t size)
{
    BPTR handle = Open((CONST_STRPTR)tmp, MODE_NEWFILE);
    if (!handle)
        return false;
    bool written = Write(handle, (APTR)data, (LONG)size) == (LONG)size;
    if (!Close(handle) || !written) {
        DeleteFile((CONST_STRPTR)tmp);
        return false;
    }
    DeleteFile((CONST_STRPTR)path);
    return Rename((CONST_STRPTR)tmp, (CONST_STRPTR)path);
}

bool file_delete(const char *path)
{
    return DeleteFile((CONST_STRPTR)path);
}

bool file_full_name(const char *path, char *out, uint32_t size)
{
    BPTR lock = Lock((CONST_STRPTR)path, ACCESS_READ);
    bool named = lock && NameFromLock(lock, (STRPTR)out, (LONG)size);
    if (lock)
        UnLock(lock);
    return named;
}
