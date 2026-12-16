/* What widgets and screens share: the drawing context, hints, and the kinds of screens on the
   App's stack. */
#ifndef ARL_UI_UI_H
#define ARL_UI_UI_H

#include "ui/input.h"
#include "ui/look.h"

/* What widgets draw with. */
typedef struct {
    Canvas *canvas;
    const Fonts *fonts;
    uint8_t device; /* used last: the glyphs of the hints follow it */
} Ui;

/* An action of the hint bar: a glyph and a word; second is a role shown beside the first (L R). */
typedef struct {
    uint8_t role, second;
    const char *word;
} Hint;

enum { HINTS = 6 };

struct App;
/* The tag is not "Screen": AmigaOS has a struct Screen. */
typedef struct ArlScreen Screen;

/* A page (Library, Details, a message) or an overlay (a panel, a dialog) on the App's stack. */
typedef struct {
    void (*input)(Screen *screen, struct App *app, const InputEvent *event);
    /* Draws what overlaps ui->canvas->clip. */
    void (*draw)(Screen *screen, Ui *ui);
    /* The hints for the bar, at most HINTS. */
    uint32_t (*hints)(Screen *screen, Hint *hints);
    /* Called on every pass of the loop; may be NULL. */
    void (*tick)(Screen *screen, struct App *app, uint32_t now);
    /* A dialog the screen opened with app_ask was answered: question as given, the button chosen
       (-1 when it was closed without one). May be NULL. */
    void (*answer)(Screen *screen, struct App *app, uint8_t question, int button);
    /* 0 for a page; for an overlay, the DARKEN_ level of what is under it. */
    uint8_t darken;
} ScreenKind;

struct ArlScreen {
    const ScreenKind *kind;
    Rect bounds; /* an overlay: the part it covers */
};

#endif
