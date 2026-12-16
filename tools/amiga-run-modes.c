/* For tools/amiga-run.sh: SDL's headless video drivers offer no full-screen modes, and Amiberry
   gives its RTG board only the host's modes. Loaded into Amiberry with LD_PRELOAD, this offers
   1920x1080, 1280x720 and 1024x768, made from the desktop mode, so the Amiga gets the front end's. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stddef.h>
#include <stdint.h>

/* SDL3's SDL_DisplayMode. */
typedef struct {
    uint32_t display;
    uint32_t format;
    int w, h;
    float pixel_density, refresh_rate;
    int refresh_numerator, refresh_denominator;
    void *internal;
} Mode;

const Mode *const *SDL_GetFullscreenDisplayModes(uint32_t display, int *count)
{
    static const int sizes[][2] = {{1920, 1080}, {1280, 720}, {1024, 768}};
    enum { SIZES = sizeof sizes / sizeof sizes[0] };
    const Mode *const *(*real)(uint32_t, int *) = (const Mode *const *(*)(uint32_t, int *))dlsym(RTLD_NEXT, __func__);
    void *(*allocate)(size_t) = (void *(*)(size_t))dlsym(RTLD_NEXT, "SDL_malloc");
    void (*release)(void *) = (void (*)(void *))dlsym(RTLD_NEXT, "SDL_free");
    const Mode *(*desktop)(uint32_t) = (const Mode *(*)(uint32_t))dlsym(RTLD_NEXT, "SDL_GetDesktopDisplayMode");
    int found = 0;
    const Mode *const *modes = real(display, &found);
    const Mode *template = desktop(display);
    Mode **list = template ? allocate((SIZES + 1) * sizeof *list + SIZES * sizeof(Mode)) : NULL;
    if (!list) {
        if (count)
            *count = found;
        return modes;
    }
    /* One block, as SDL makes it: the callers give it back with SDL_free. */
    Mode *mode = (Mode *)(list + SIZES + 1);
    for (int i = 0; i < SIZES; i++) {
        mode[i] = *template;
        mode[i].w = sizes[i][0];
        mode[i].h = sizes[i][1];
        mode[i].internal = NULL;
        list[i] = &mode[i];
    }
    list[SIZES] = NULL;
    if (modes)
        release((void *)modes);
    if (count)
        *count = SIZES;
    return (const Mode *const *)list;
}
