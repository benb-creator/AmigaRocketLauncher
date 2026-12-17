#include "ui/input.h"

#include <string.h>

/* lowlevel.library's ReadJoyPort: the type in bits 28-31, then buttons and directions. */
enum { PAD_TYPE = 0xF0000000u, PAD_GAME = 0x10000000u, PAD_JOYSTICK = 0x30000000u };

/* The pad's buttons by role: THEGAMEPAD as a CD32 pad (thea1200-frontend.md 2). Which button arrives
   as which is not verified (open point 3); the device run checks this table. */
static const struct {
    uint32_t bit;
    uint8_t role;
} pad_roles[] = {
    {1u << 3, ROLE_UP}, {1u << 2, ROLE_DOWN}, {1u << 1, ROLE_LEFT}, {1u << 0, ROLE_RIGHT},
    {1u << 22, ROLE_A},    /* red; a joystick's fire */
    {1u << 23, ROLE_B},    /* blue; a joystick's second button */
    {1u << 18, ROLE_X},    /* green */
    {1u << 17, ROLE_Y},    /* yellow */
    {1u << 20, ROLE_L},    /* reverse */
    {1u << 19, ROLE_R},    /* forward */
    {1u << 21, ROLE_MENU}, /* play */
};

/* Raw key codes of the Amiga keyboard. */
static const struct {
    uint8_t code, role;
} key_roles[] = {
    {0x4C, ROLE_UP}, {0x4D, ROLE_DOWN}, {0x4F, ROLE_LEFT}, {0x4E, ROLE_RIGHT},
    {0x44, ROLE_A}, {0x43, ROLE_A}, {0x40, ROLE_A}, /* Return, Enter, Space */
    {0x45, ROLE_B}, {0x41, ROLE_B},                 /* Esc, Backspace */
    {0x53, ROLE_X},                                 /* F4 */
    {0x42, ROLE_HOME},                              /* Tab */
    {0x59, ROLE_MENU},                              /* F10 */
};

static bool late(uint32_t now, uint32_t time)
{
    return (int32_t)(now - time) >= 0;
}

/* ms until time, 0 when it has come, at most limit. */
static uint32_t until(uint32_t now, uint32_t time, uint32_t limit)
{
    return late(now, time) ? 0 : time - now < limit ? time - now : limit;
}

/* The event added, or NULL when the queue is full. */
static InputEvent *input_add(Input *input, uint8_t role, uint8_t device, bool repeat)
{
    InputEvent *last = &input->queue[(input->first + input->count + INPUT_QUEUE - 1) % INPUT_QUEUE];
    /* Pointer moves are joined, so a fast mouse can't fill the queue. */
    if (role == ROLE_POINT && input->count > 0 && last->role == ROLE_POINT) {
        last->x = input->x, last->y = input->y;
        return last;
    }
    if (input->count == INPUT_QUEUE)
        return NULL;
    InputEvent *event = &input->queue[(input->first + input->count++) % INPUT_QUEUE];
    *event = (InputEvent){role, device, repeat, 0, input->x, input->y};
    return event;
}

static void input_set_pointer(Input *input, bool shown)
{
    if (input->pointer_shown != shown)
        input->source->kind->show_pointer(input->source, shown);
    input->pointer_shown = shown;
}

static void input_press(Input *input, uint8_t role, uint8_t device, uint8_t key)
{
    input->device = device;
    input_set_pointer(input, false);
    if (role == ROLE_A) {
        input->a_down = true, input->a_was_b = false, input->a_device = device, input->a_since = input->now;
        return;
    }
    input_add(input, role, device, false);
    if (role <= ROLE_RIGHT || role == ROLE_L || role == ROLE_R) {
        input->held = role, input->held_device = device, input->held_key = key;
        input->next_repeat = input->now + 350;
        input->repeats = 0;
    }
}

static void input_release(Input *input, uint8_t role, uint8_t device, uint8_t key)
{
    if (role == ROLE_A && input->a_down && input->a_device == device) {
        input->a_down = false;
        if (!input->a_was_b)
            input_add(input, ROLE_A, device, false);
    } else if (input->held == role && input->held_device == device && input->held_key == key)
        input->held = ROLE_NONE;
}

/* The role of a raw key; letters and Ctrl combinations go by the keymap's character. */
static uint8_t key_role(const RawEvent *raw)
{
    char letter = raw->letter >= 'A' && raw->letter <= 'Z' ? (char)(raw->letter + 32) : raw->letter;
    if (raw->qualifiers & QUALIFIER_CTRL)
        return letter == 'd' ? ROLE_FAVOURITE : letter == 'q' ? ROLE_QUIT : ROLE_NONE;
    for (uint32_t i = 0; i < sizeof key_roles / sizeof key_roles[0]; i++)
        if (key_roles[i].code == raw->code) {
            uint8_t role = key_roles[i].role;
            /* Shift + cursor up / down: previous / next letter, as the Amiga has no Page Up / Down. */
            if (raw->qualifiers & QUALIFIER_SHIFT && (role == ROLE_UP || role == ROLE_DOWN))
                return role == ROLE_UP ? ROLE_L : ROLE_R;
            return role;
        }
    return (letter >= 'a' && letter <= 'z') || (letter >= '0' && letter <= '9') ? ROLE_LETTER : ROLE_NONE;
}

static void input_raw(Input *input, const RawEvent *raw)
{
    switch (raw->kind) {
    case RAW_KEY_DOWN: {
        /* The system's own key repeat is not used: directions repeat by ARL's rule. */
        if (raw->qualifiers & QUALIFIER_REPEAT || raw->code >= 128)
            return;
        input->keys[raw->code] = true;
        uint8_t role = key_role(raw);
        /* Any key hides the pointer, also one without a role. */
        input_set_pointer(input, false);
        if (role == ROLE_LETTER) {
            input->device = DEVICE_KEYBOARD;
            InputEvent *event = input_add(input, ROLE_LETTER, DEVICE_KEYBOARD, false);
            if (event)
                event->letter = raw->letter >= '0' && raw->letter <= '9' ? '#' : (char)(raw->letter & ~32);
        } else if (role != ROLE_NONE)
            input_press(input, role, DEVICE_KEYBOARD, raw->code);
        break;
    }
    case RAW_KEY_UP:
        if (raw->code >= 128 || !input->keys[raw->code])
            return;
        input->keys[raw->code] = false;
        for (uint32_t i = 0; i < sizeof key_roles / sizeof key_roles[0]; i++)
            if (key_roles[i].code == raw->code) {
                uint8_t role = key_roles[i].role;
                input_release(input, role == ROLE_A ? ROLE_A : input->held, DEVICE_KEYBOARD, raw->code);
            }
        break;
    case RAW_MOVE:
        input->x = raw->x, input->y = raw->y;
        input->device = DEVICE_MOUSE;
        input->pointer_moved = input->now;
        input_set_pointer(input, true);
        input_add(input, ROLE_POINT, DEVICE_MOUSE, false);
        break;
    case RAW_BUTTON_DOWN:
        input->x = raw->x, input->y = raw->y;
        input->device = DEVICE_MOUSE;
        input->buttons |= (uint8_t)(1 << raw->code);
        break;
    case RAW_BUTTON_UP:
        /* A click acts on release, where the pointer is then. */
        if (!(input->buttons & 1 << raw->code))
            return;
        input->buttons &= (uint8_t)~(1 << raw->code);
        input->x = raw->x, input->y = raw->y;
        input_add(input, raw->code == 0 ? ROLE_A : ROLE_B, DEVICE_MOUSE, false);
        break;
    case RAW_WHEEL: {
        InputEvent *event = input_add(input, ROLE_WHEEL, DEVICE_MOUSE, false);
        if (event)
            event->y = raw->y;
        break;
    }
    case RAW_BREAK:
        input_add(input, ROLE_BREAK, input->device, false);
        break;
    }
}

/* The state of port as ReadJoyPort reports it; 0 for anything but a pad or a joystick. */
static uint32_t input_pad(const Input *input, uint8_t port)
{
    uint32_t state = input->source->kind->pad(input->source, port), type = state & PAD_TYPE;
    return type == PAD_GAME || type == PAD_JOYSTICK ? state : 0;
}

static void input_read_pad(Input *input, uint8_t port)
{
    uint32_t state = input_pad(input, port), type = state & PAD_TYPE;
    uint32_t changed = state ^ input->pad[port];
    input->pad[port] = state;
    if (!changed)
        return;
    uint8_t device = type == PAD_GAME ? DEVICE_PAD : DEVICE_JOYSTICK;
    if (device == DEVICE_JOYSTICK && changed & ~PAD_TYPE)
        input->joystick_used = input->now;
    for (uint32_t i = 0; i < sizeof pad_roles / sizeof pad_roles[0]; i++)
        if (changed & pad_roles[i].bit) {
            if (state & pad_roles[i].bit)
                input_press(input, pad_roles[i].role, device, 0xFF);
            else
                input_release(input, pad_roles[i].role, device, 0xFF);
        }
}

void input_init(Input *input, InputSource *source)
{
    memset(input, 0, sizeof *input);
    input->source = source;
    input->now = input->pointer_moved = source->kind->wait(source, 0);
    input->pointer_shown = true;
    input->pad[0] = input_pad(input, 0);
    input->mouse_port = input->pad[0] != 0;
    input->pad[1] = input_pad(input, 1);
}

void input_wait(Input *input, uint32_t ms)
{
    uint32_t wait = ms;
    if (input->held != ROLE_NONE)
        wait = until(input->now, input->next_repeat, wait);
    if (input->a_down && !input->a_was_b)
        wait = until(input->now, input->a_since + 700, wait);
    if (input->pointer_shown)
        wait = until(input->now, input->pointer_moved + 3000, wait);
    input->now = input->source->kind->wait(input->source, wait);
    RawEvent raw;
    while (input->source->kind->next(input->source, &raw))
        input_raw(input, &raw);
    input_read_pad(input, 1);
    if (input->mouse_port)
        input_read_pad(input, 0);
    if (input->held != ROLE_NONE && late(input->now, input->next_repeat)) {
        input_add(input, input->held, input->held_device, true);
        uint32_t step = input->repeats < 10 ? 110 : 70;
        input->repeats++;
        /* After a late pass the rhythm starts again from now, without a burst. */
        input->next_repeat = late(input->now, input->next_repeat + step) ? input->now + step : input->next_repeat + step;
    }
    if (input->a_down && !input->a_was_b && late(input->now, input->a_since + 700)) {
        input->a_was_b = true;
        input_add(input, ROLE_B, input->a_device, false);
    }
    if (input->pointer_shown && late(input->now, input->pointer_moved + 3000))
        input_set_pointer(input, false);
}

bool input_next(Input *input, InputEvent *event)
{
    if (input->count == 0)
        return false;
    *event = input->queue[input->first];
    input->first = (uint8_t)((input->first + 1) % INPUT_QUEUE);
    input->count--;
    return true;
}

bool input_busy(const Input *input)
{
    /* A joystick port can't tell an idle joystick from none: it counts while it was used lately. */
    return input->held != ROLE_NONE || input->a_down || (input->pad[1] & PAD_TYPE) == PAD_GAME
        || (input->mouse_port && (input->pad[0] & PAD_TYPE) == PAD_GAME)
        || (input->joystick_used && input->now - input->joystick_used < 30000);
}

void input_reset(Input *input)
{
    input->held = ROLE_NONE;
    input->a_down = false;
    input->buttons = 0;
    memset(input->keys, 0, sizeof input->keys);
    input->pad[1] = input_pad(input, 1);
    if (input->mouse_port)
        input->pad[0] = input_pad(input, 0);
    input->count = 0;
    /* The screen's new window shows the system's pointer; the last input was the quit key. */
    input->pointer_shown = true;
    input_set_pointer(input, false);
}
