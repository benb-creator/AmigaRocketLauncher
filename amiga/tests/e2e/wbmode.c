/* For the local runs in Amiberry: writes a screenmode.prefs that puts the Workbench on the
   front end's screen mode, 1280x720 in 16 bit (thea1200-frontend.md 5.4). Usage: wbmode <file>.
   Prints the mode it took and every mode of the display database. */
#include <graphics/displayinfo.h>
#include <graphics/modeid.h>
#include <proto/graphics.h>

#include <stdio.h>

int main(int argc, char **argv)
{
    if (argc != 2) {
        printf("usage: wbmode <screenmode.prefs to write>\n");
        return 10;
    }
    /* BestModeID of Picasso96 40.42 answers 640x400 when asked for 1280x720: look it up instead. */
    ULONG id = INVALID_ID, found = INVALID_ID;
    struct DimensionInfo dims;
    while ((id = NextDisplayInfo(id)) != (ULONG)INVALID_ID) {
        if (!GetDisplayInfoData(NULL, (UBYTE *)&dims, sizeof dims, DTAG_DIMS, id))
            continue;
        int width = dims.Nominal.MaxX - dims.Nominal.MinX + 1, height = dims.Nominal.MaxY - dims.Nominal.MinY + 1;
        printf("  0x%08lx %dx%d depth %d\n", (unsigned long)id, width, height, dims.MaxDepth);
        if (width == 1280 && height == 720 && dims.MaxDepth == 16)
            found = id;
    }
    if (found == (ULONG)INVALID_ID) {
        printf("no mode of 1280x720 in 16 bit\n");
        return 10;
    }
    /* IFF FORM PREF with a PrefHeader and a ScreenModePrefs (prefs/screenmode.h): 4 reserved
       longs, display id, width, height, depth, control (autoscroll). */
    unsigned char prefs[62] = {'F', 'O', 'R', 'M', 0, 0, 0, 54, 'P', 'R', 'E', 'F', 'P', 'R', 'H', 'D', 0, 0, 0, 6,
        0, 0, 0, 0, 0, 0, 'S', 'C', 'R', 'M', 0, 0, 0, 28};
    unsigned char *mode = prefs + 34 + 16;
    mode[0] = found >> 24, mode[1] = found >> 16, mode[2] = found >> 8, mode[3] = found;
    mode[4] = 1280 >> 8, mode[5] = 1280 & 255, mode[6] = 720 >> 8, mode[7] = 720 & 255;
    mode[9] = 16, mode[11] = 1;
    FILE *file = fopen(argv[1], "wb");
    if (!file || fwrite(prefs, sizeof prefs, 1, file) != 1 || fclose(file) != 0) {
        printf("can't write %s\n", argv[1]);
        return 10;
    }
    printf("mode 0x%08lx, 1280x720, depth 16\n", (unsigned long)found);
    return 0;
}
