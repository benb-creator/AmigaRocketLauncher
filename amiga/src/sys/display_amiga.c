#include "sys/display.h"

#include <graphics/displayinfo.h>
#include <intuition/intuition.h>
#include <proto/graphics.h>
#include <proto/intuition.h>

DisplayError amiga_screen_open(Display *display, const uint8_t *depths, uint32_t depth_count)
{
    /* BestModeID of Picasso96 40.42 answers 640×400 when asked for 1280×720 (appendix A, B02):
       the modes are looked up here. */
    ScreenMode modes[32];
    uint32_t count = 0;
    ULONG id = INVALID_ID;
    while ((id = NextDisplayInfo(id)) != (ULONG)INVALID_ID && count < 32) {
        struct DimensionInfo dims;
        struct DisplayInfo info;
        if (!GetDisplayInfoData(NULL, (UBYTE *)&dims, sizeof dims, DTAG_DIMS, id)
            || !GetDisplayInfoData(NULL, (UBYTE *)&info, sizeof info, DTAG_DISP, id) || info.NotAvailable)
            continue;
        uint16_t width = (uint16_t)(dims.Nominal.MaxX - dims.Nominal.MinX + 1);
        uint16_t height = (uint16_t)(dims.Nominal.MaxY - dims.Nominal.MinY + 1);
        if (width == DISPLAY_WIDTH && height == DISPLAY_HEIGHT)
            modes[count++] = (ScreenMode){id, width, height, dims.MaxDepth};
    }
    int pick = display_pick_mode(modes, count, depths, depth_count);
    if (pick < 0)
        return DISPLAY_NO_MODE;
    display->mode = modes[pick];
    UWORD pens[] = {(UWORD)~0};
    struct Screen *screen = OpenScreenTags(NULL, SA_DisplayID, display->mode.id, SA_Width, DISPLAY_WIDTH,
        SA_Height, DISPLAY_HEIGHT, SA_Depth, display->mode.depth, SA_Quiet, TRUE, SA_ShowTitle, FALSE,
        SA_Type, CUSTOMSCREEN, SA_Draggable, FALSE, SA_Exclusive, TRUE, SA_Pens, (ULONG)pens,
        SA_Title, (ULONG) "Amiga Rocket Launcher", TAG_DONE);
    if (!screen)
        return DISPLAY_NO_SCREEN;
    /* The window only takes input; pictures go to the screen's bitmap directly. */
    struct Window *window = OpenWindowTags(NULL, WA_CustomScreen, (ULONG)screen, WA_Left, 0, WA_Top, 0,
        WA_Width, DISPLAY_WIDTH, WA_Height, DISPLAY_HEIGHT, WA_Borderless, TRUE, WA_Backdrop, TRUE,
        WA_Activate, TRUE, WA_RMBTrap, TRUE, WA_SimpleRefresh, TRUE, WA_NoCareRefresh, TRUE,
        WA_ReportMouse, TRUE, WA_BackFill, (ULONG)LAYERS_NOBACKFILL,
        WA_IDCMP, IDCMP_RAWKEY | IDCMP_MOUSEBUTTONS | IDCMP_MOUSEMOVE, TAG_DONE);
    if (!window) {
        CloseScreen(screen);
        return DISPLAY_NO_SCREEN;
    }
    display->screen = screen;
    display->window = window;
    return DISPLAY_OK;
}

void amiga_screen_close(Display *display)
{
    CloseWindow(display->window);
    CloseScreen(display->screen);
    display->window = display->screen = NULL;
}
