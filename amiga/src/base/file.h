/* Files on the stick: read at an offset, written as a whole and swapped in.
   The implementation is sys/file_amiga.c on AmigaOS and host/file_posix.c on Linux. */
#ifndef ARL_BASE_FILE_H
#define ARL_BASE_FILE_H

#include "base/types.h"

/* A file opened for reading. */
typedef struct {
    intptr_t handle; /* AmigaDOS file handle, or POSIX descriptor */
    uint32_t size;
} File;

/* Opens path for reading; false when it is missing, can't be read, or is 2 GiB or larger
   (AmigaOS 3.1 seeks with 32 bits, signed). */
bool file_open(File *file, const char *path);
/* Reads exactly size bytes at offset; false on any shortfall. */
bool file_read(const File *file, uint32_t offset, void *buffer, uint32_t size);
void file_close(File *file);
/* Whether path names an existing file or folder. */
bool file_exists(const char *path);
/* Writes data as tmp, then puts tmp in place of path. On AmigaOS path is deleted first, as Rename
   does not replace a file; a reader that finds no path takes tmp (stick-catalog.md 8). */
bool file_replace(const char *path, const char *tmp, const void *data, uint32_t size);
/* Puts from in place of to (both in one folder); false when from is missing (to is then kept) or
   can't be renamed. On AmigaOS to is deleted first, as Rename does not replace a file. */
bool file_rename(const char *from, const char *to);
/* Deletes the file path; false when it can't (also when it is missing). */
bool file_delete(const char *path);
/* The full name of an existing path, without assigns or PROGDIR: ("USB Fixed:Games" for
   "PROGDIR:/Games"), for command lines that run in another process; false when it doesn't fit. */
bool file_full_name(const char *path, char *out, uint32_t size);
/* dir and name joined into out ("DH2:" + "ARL" is "DH2:ARL"); false when it doesn't fit. */
bool file_join(char *out, uint32_t size, const char *dir, const char *name);

#endif
