#include "sys/system.h"

#include <exec/execbase.h>
#include <exec/memory.h>
#include <intuition/intuition.h>
#include <proto/dos.h>
#include <proto/exec.h>
#include <proto/intuition.h>

#include <stdio.h>

/* The optional libraries. Their bases are defined here, so that libnix does not open them itself
   and end the program when one is missing. */
struct Library *P96Base, *CyberGfxBase, *LowLevelBase, *KeymapBase;

void system_open(char *found, size_t size)
{
    P96Base = OpenLibrary((CONST_STRPTR) "Picasso96API.library", 2);
    CyberGfxBase = OpenLibrary((CONST_STRPTR) "cybergraphics.library", 40);
    LowLevelBase = OpenLibrary((CONST_STRPTR) "lowlevel.library", 40);
    KeymapBase = OpenLibrary((CONST_STRPTR) "keymap.library", 37);
    struct Library *libraries[] = {P96Base, CyberGfxBase, LowLevelBase};
    const char *names[] = {"Picasso96API", "cybergraphics", "lowlevel"};
    size_t used = (size_t)snprintf(found, size, "Kickstart %u.%u, libraries:", SysBase->LibNode.lib_Version,
        SysBase->SoftVer);
    for (int i = 0; i < 3 && used < size; i++)
        used += (size_t)(libraries[i] ? snprintf(found + used, size - used, " %s %u.%u", names[i],
            libraries[i]->lib_Version, libraries[i]->lib_Revision) : snprintf(found + used, size - used, " no %s", names[i]));
    if (used < size)
        snprintf(found + used, size - used, "; free memory %lu, chip %lu, largest block %lu",
            (unsigned long)AvailMem(MEMF_ANY), (unsigned long)AvailMem(MEMF_CHIP),
            (unsigned long)AvailMem(MEMF_ANY | MEMF_LARGEST));
}

void system_close(void)
{
    struct Library *all[] = {P96Base, CyberGfxBase, LowLevelBase, KeymapBase};
    for (int i = 0; i < 4; i++)
        if (all[i])
            CloseLibrary(all[i]);
}

void system_alert(const char *headline, const char *text, const char *button)
{
    struct EasyStruct easy = {sizeof easy, 0, (UBYTE *)"Amiga Rocket Launcher", (UBYTE *)"%s\n\n%s", (UBYTE *)button};
    EasyRequest(NULL, &easy, NULL, (ULONG)headline, (ULONG)text);
}

void system_pause(uint32_t ms)
{
    Delay((LONG)(ms / 20));
}

uint32_t system_free_memory(void)
{
    return (uint32_t)AvailMem(MEMF_ANY);
}
