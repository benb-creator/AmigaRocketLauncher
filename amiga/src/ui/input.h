/* Keys, mouse and pad turned into events by role (thea1200-frontend.md 2, ux.md 5): repeat of the
   directions, hold A for 700 ms = B, the device used last, pointer hiding. The system side is an
   InputSource: sys/input_amiga.c, or a scripted one in the tests. */
#ifndef ARL_UI_INPUT_H
#define ARL_UI_INPUT_H

#include "base/types.h"

typedef enum {
    ROLE_NONE,
    ROLE_UP,
    ROLE_DOWN,
    ROLE_LEFT,
    ROLE_RIGHT,
    ROLE_A,
    ROLE_B,
    ROLE_X,
    ROLE_Y,
    ROLE_L,
    ROLE_R,
    ROLE_HOME,
    ROLE_MENU,
    ROLE_FAVOURITE, /* Ctrl+D */
    ROLE_QUIT,      /* Ctrl+Q: asks first */
    ROLE_LETTER,    /* a letter key: jump to that letter */
    ROLE_POINT,     /* the pointer moved: focus what is under it */
    ROLE_WHEEL,     /* y: notches, down positive */
    ROLE_BREAK,     /* Ctrl-C from the Shell: end at once */
} Role;

enum { DEVICE_KEYBOARD, DEVICE_MOUSE, DEVICE_PAD, DEVICE_JOYSTICK };

typedef struct {
    uint8_t role;
    uint8_t device;
    bool repeat;  /* made by holding a direction */
    char letter;  /* ROLE_LETTER: 'A' to 'Z', '#' for a digit */
    int16_t x, y; /* DEVICE_MOUSE: where the pointer is; ROLE_WHEEL: notches in y */
} InputEvent;

/* What the system reports. */
typedef enum {
    RAW_KEY_DOWN,
    RAW_KEY_UP,
    RAW_MOVE,
    RAW_BUTTON_DOWN, /* code 0 left, 1 right */
    RAW_BUTTON_UP,
    RAW_WHEEL,
    RAW_BREAK,
} RawKind;

enum { QUALIFIER_SHIFT = 1, QUALIFIER_CTRL = 2, QUALIFIER_REPEAT = 4 };

typedef struct {
    uint8_t kind;
    uint8_t code;       /* RAW_KEY_*: the Amiga's raw key code; RAW_BUTTON_*: the button */
    char letter;        /* RAW_KEY_DOWN: the character of the keymap, 0 for none */
    uint8_t qualifiers; /* QUALIFIER_* */
    int16_t x, y;       /* RAW_MOVE and buttons: the pointer; RAW_WHEEL: notches in y */
} RawEvent;

typedef struct InputSource InputSource;

typedef struct {
    /* Sleeps until the system has an event, or ms passed; returns clock_ms. */
    uint32_t (*wait)(InputSource *source, uint32_t ms);
    bool (*next)(InputSource *source, RawEvent *event);
    /* The pad as lowlevel.library's ReadJoyPort reports it (type in bits 28-31, buttons, directions);
       port is 0 or 1. 0 when there is none to read. */
    uint32_t (*pad)(InputSource *source, uint8_t port);
    void (*show_pointer)(InputSource *source, bool shown);
    /* The window whose events count; NULL while there is none (before a game). */
    void (*attach)(InputSource *source, void *window);
} InputSourceKind;

struct InputSource {
    const InputSourceKind *kind;
};

enum { INPUT_QUEUE = 16 };

typedef struct {
    InputSource *source;
    uint32_t now;
    uint8_t device;      /* used last */
    int16_t x, y;        /* the pointer */
    bool pointer_shown;
    uint32_t pointer_moved;
    bool mouse_port;     /* port 0 had a pad or joystick at start, so it is read too */
    uint32_t pad[2];     /* last state per port */
    uint32_t joystick_used; /* time of the last joystick input */
    uint8_t buttons;     /* mouse buttons seen going down */
    /* The direction being repeated; held_key is its raw key, 0xFF for a pad. */
    uint8_t held, held_device, held_key;
    uint32_t next_repeat;
    uint8_t repeats;
    /* A, which acts on release; held 700 ms it is B. */
    bool a_down, a_was_b;
    uint8_t a_device;
    uint32_t a_since;
    bool keys[128];      /* raw keys seen going down: a release of another one is ignored */
    InputEvent queue[INPUT_QUEUE];
    uint8_t first, count;
} Input;

/* Port 1 (the joystick port) is read on every pass; port 0, the mouse port, only when it has a pad
   or joystick at start, so the mouse stays untouched. */
void input_init(Input *input, InputSource *source);
/* Sleeps at most ms, or less when a repeat or hold is due; then takes what the system reported. */
void input_wait(Input *input, uint32_t ms);
bool input_next(Input *input, InputEvent *event);
/* Whether the loop should wake often: a pad to read, a key held. */
bool input_busy(const Input *input);
/* After a game: forgets keys and buttons held (their releases count for nothing) and hides the pointer. */
void input_reset(Input *input);

#endif
