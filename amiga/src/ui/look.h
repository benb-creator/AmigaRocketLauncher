/* The look at 1280×720: colours of ux.md 1.1, margins, and the numbers of icons and shapes. */
#ifndef ARL_UI_LOOK_H
#define ARL_UI_LOOK_H

#include "ui/canvas.h"

enum {
    COLOUR_BG = RGB565(0x11, 0x12, 0x18),
    COLOUR_SURFACE = RGB565(0x1C, 0x1E, 0x28),
    COLOUR_SURFACE_HI = RGB565(0x2A, 0x2D, 0x3A),
    COLOUR_LINE = RGB565(0x3A, 0x3E, 0x4E),
    COLOUR_TEXT = RGB565(0xEB, 0xEB, 0xEB),
    COLOUR_TEXT_DIM = RGB565(0xA9, 0xAD, 0xBA),
    COLOUR_TEXT_FAINT = RGB565(0x70, 0x75, 0x8A),
    COLOUR_ACCENT = RGB565(0xEB, 0x8A, 0x1E),
    COLOUR_OK = RGB565(0x5F, 0xBF, 0x7F),
    COLOUR_ERROR = RGB565(0xE5, 0x60, 0x4F),
};

/* Safe margins at 1280×720 (thea1200-frontend.md 1.2). */
enum { MARGIN_X = 64, MARGIN_Y = 36 };

/* Numbers in icons-24.fnt and icons-19.fnt, and in shapes.fnt (stick-catalog.md 7). */
enum {
    ICON_ARROW_LEFT = 1, ICON_CHEVRON_DOWN, ICON_MORE, ICON_STAR, ICON_STAR_FILL, ICON_PLAY, ICON_PLAY_OFF, ICON_EXIT,
    ICON_INFO, ICON_WARNING, ICON_ERROR, ICON_CHECK,
    ICON_PAD_A = 32, ICON_PAD_B, ICON_PAD_X, ICON_PAD_Y, ICON_PAD_L, ICON_PAD_R, ICON_PAD_MENU, ICON_PAD_DPAD,
    ICON_MOUSE_LEFT, ICON_MOUSE_RIGHT,
};
enum { SHAPE_GLOW = 1, SHAPE_RING, SHAPE_ROUND_8, SHAPE_ROUND_14, SHAPE_ROUND_16, SHAPE_ROUND_21 };

#endif
