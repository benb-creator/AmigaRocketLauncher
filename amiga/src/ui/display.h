/* The screen and its back buffer (thea1200-frontend.md 5.4): everything is drawn into the buffer
   in RAM, and changed rectangles are copied to the screen. A DisplayKind is a backend: p96, cgx and
   chunky8 in sys/ (sys/display.h), memory on the host (host/display_memory.h). */
#ifndef ARL_UI_DISPLAY_H
#define ARL_UI_DISPLAY_H

#include "base/log.h"
#include "ui/canvas.h"

enum { DISPLAY_WIDTH = 1280, DISPLAY_HEIGHT = 720 };

/* How the screen stores a pixel; "PC" is little-endian (Picasso96's names). */
typedef enum {
    PIXELS_RGB565,
    PIXELS_RGB565PC,
    PIXELS_BGR565PC,
    PIXELS_RGB555,
    PIXELS_RGB555PC,
    PIXELS_BGR555PC,
    PIXELS_RGB24,
    PIXELS_BGR24,
    PIXELS_ARGB32,
    PIXELS_ABGR32,
    PIXELS_RGBA32,
    PIXELS_BGRA32,
    PIXELS_LUT8,
    PIXELS_UNKNOWN,
} PixelFormat;

/* A mode of the display database. */
typedef struct {
    uint32_t id;
    uint16_t width, height, depth;
} ScreenMode;

typedef enum {
    DISPLAY_OK,
    DISPLAY_NO_LIBRARY, /* the backend's library is missing */
    DISPLAY_NO_MODE,    /* no mode of 1280×720 in a depth the backend can show */
    DISPLAY_NO_SCREEN,  /* the system refused to open the screen */
    DISPLAY_NO_MEMORY,
} DisplayError;

typedef struct Display Display;

typedef struct {
    const char *name;
    /* Opens the screen; on failure leaves nothing open. */
    DisplayError (*open)(Display *display, Log *log);
    /* Copies rectangles of the back buffer to the screen. */
    void (*flush)(Display *display, const Rect *rects, uint32_t count);
    void (*close)(Display *display);
} DisplayKind;

/* Ways of copying to the screen; a backend that has two picks the faster when it opens. */
enum { COPY_LOCK, COPY_PIXEL_ARRAY };

struct Display {
    const DisplayKind *kind;
    Mem *mem;
    uint16_t *pixels; /* the back buffer: width × height, RGB565 in the processor's byte order */
    uint16_t width, height;
    ScreenMode mode;
    PixelFormat format;
    uint8_t copy;       /* COPY_*, for backends with two ways; arl bench changes it to measure both */
    bool picked;        /* copy is kept from an earlier open, not measured again */
    void *screen;       /* AmigaOS: struct Screen; NULL on the host */
    void *window;       /* AmigaOS: the window that gets input; NULL on the host */
    uint8_t *line;      /* the backend's buffer for converted rows */
    uint8_t *table;     /* chunky8: RGB565 to pen */
    uint32_t flushed;   /* pixels copied so far, for tests and arl bench */
};

/* Opens the first of kinds (ending with NULL) that can show 1280×720; its name goes into the log.
   With the screen comes a back buffer from mem. The error is the most telling of all kinds'. */
DisplayError display_open(Display *display, Mem *mem, const DisplayKind *const *kinds, Log *log);
/* Opens display again after display_close (after a game): its kind with the way of copying it had,
   which is not measured again; when that kind no longer opens, as display_open. */
DisplayError display_reopen(Display *display, Mem *mem, const DisplayKind *const *kinds, Log *log);
void display_flush(Display *display, const Rect *rects, uint32_t count);
void display_close(Display *display);

/* For backends with two ways of copying: copies a quarter of the buffer once each way and keeps
   the faster in display->copy; unless picked. */
void display_pick_copy(Display *display);
/* The index of the mode to open among count: 1280×720, the first depth of depths that one has; -1
   for none. */
int display_pick_mode(const ScreenMode *modes, uint32_t count, const uint8_t *depths, uint32_t depth_count);
/* Bytes per pixel of format. */
uint32_t display_bytes(PixelFormat format);
const char *display_format_name(PixelFormat format);
/* count pixels of the back buffer in format at to; LUT8 goes through table. */
void display_convert(PixelFormat format, const uint16_t *from, uint8_t *to, uint32_t count, const uint8_t *table);
/* The 8-bit screen's colours as 0xRRGGBB: 4 of the UI, then a cube of 6 × 7 × 6 (3.6). */
void display_palette(uint32_t colours[256]);
/* RGB565 to the pen of display_palette, 65,536 entries. */
void display_make_table(uint8_t *table);

#endif
