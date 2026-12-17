#include "check.h"
#include "scripted.h"

#include <string.h>

enum { UP = 0x4C, DOWN = 0x4D, RETURN = 0x44, ESC = 0x45, F10 = 0x59, SHIFT = 0x60 };
enum { GAME = 0x10000000, JOYSTICK = 0x30000000, RED = 1 << 22, BLUE = 1 << 23, PLAY = 1 << 21, JOY_UP = 1 << 3 };

/* The events of one pass that waits at most ms; their roles in roles. */
static uint32_t pass(Input *input, uint32_t ms, uint8_t *roles, InputEvent *last)
{
    input_wait(input, ms);
    uint32_t count = 0;
    InputEvent event;
    while (input_next(input, &event)) {
        roles[count++] = event.role;
        if (last)
            *last = event;
    }
    return count;
}

void test_input_repeats_a_held_direction(void)
{
    Script script;
    script_init(&script);
    script_key(&script, 1000, DOWN, true, 0, 0);
    script_key(&script, 4000, DOWN, false, 0, 0);
    Input input;
    input_init(&input, &script.source);
    uint8_t roles[16];
    InputEvent event;
    CHECK(pass(&input, 500, roles, &event) == 1 && roles[0] == ROLE_DOWN && !event.repeat);
    CHECK(event.device == DEVICE_KEYBOARD && input_busy(&input));
    /* The loop wakes for the repeat, not later: after 350 ms, then every 110, after 10 every 70. */
    uint32_t times[16], count = 0;
    while (script.now < 3000 && count < 16) {
        uint32_t got = pass(&input, 500, roles, &event);
        if (got) {
            CHECK(got == 1 && roles[0] == ROLE_DOWN && event.repeat);
            times[count++] = script.now;
        }
        CHECK(script.last_wait <= 350);
    }
    CHECK(count == 16);
    CHECK(times[0] == 1350 && times[1] == 1460 && times[9] == 2340 && times[10] == 2450 && times[11] == 2520);
    while (script.now < 4000)
        pass(&input, 500, roles, NULL);
    CHECK(pass(&input, 500, roles, NULL) == 0 && !input_busy(&input));
}

void test_input_a_acts_on_release_and_held_is_b(void)
{
    Script script;
    script_init(&script);
    script_key(&script, 1000, RETURN, true, 0, 0);
    script_key(&script, 1100, RETURN, false, 0, 0);
    script_key(&script, 2000, RETURN, true, 0, 0);
    script_key(&script, 3000, RETURN, false, 0, 0);
    Input input;
    input_init(&input, &script.source);
    uint8_t roles[16];
    CHECK(pass(&input, 500, roles, NULL) == 0);
    CHECK(pass(&input, 500, roles, NULL) == 1 && roles[0] == ROLE_A && script.now == 1100);
    CHECK(pass(&input, 2000, roles, NULL) == 0 && script.now == 2000);
    /* Held 700 ms: B, at once; the release does nothing more. */
    CHECK(pass(&input, 2000, roles, NULL) == 1 && roles[0] == ROLE_B && script.now == 2700);
    CHECK(pass(&input, 2000, roles, NULL) == 0 && script.now == 3000);
}

void test_input_keys_by_role(void)
{
    Script script;
    script_init(&script);
    script_key(&script, 1000, UP, true, 0, QUALIFIER_SHIFT);
    script_key(&script, 1000, 0x22, true, 'd', QUALIFIER_CTRL);
    script_key(&script, 1000, 0x10, true, 'q', QUALIFIER_CTRL);
    script_key(&script, 1000, 0x24, true, 'g', 0);
    script_key(&script, 1000, 0x02, true, '2', 0);
    script_key(&script, 1000, ESC, true, 0, 0);
    script_key(&script, 1000, F10, true, 0, 0);
    script_key(&script, 1000, 0x53, true, 0, 0);
    script_key(&script, 1000, 0x42, true, 0, 0);
    /* The system's own repeat, and a key whose press was not seen. */
    script_key(&script, 1000, ESC, true, 0, QUALIFIER_REPEAT);
    script_key(&script, 1000, RETURN, false, 0, 0);
    Input input;
    input_init(&input, &script.source);
    input_wait(&input, 0);
    uint8_t expected[] = {ROLE_L, ROLE_FAVOURITE, ROLE_QUIT, ROLE_LETTER, ROLE_LETTER, ROLE_B, ROLE_MENU, ROLE_X,
        ROLE_HOME};
    InputEvent event;
    for (uint32_t i = 0; i < sizeof expected; i++) {
        CHECK(input_next(&input, &event) && event.role == expected[i]);
        if (i == 3)
            CHECK(event.letter == 'G');
        if (i == 4)
            CHECK(event.letter == '#');
    }
    CHECK(!input_next(&input, &event));
}

void test_input_mouse_points_clicks_and_hides(void)
{
    Script script;
    script_init(&script);
    script_add(&script, 1000, (RawEvent){RAW_MOVE, 0, 0, 0, 100, 200});
    script_add(&script, 1000, (RawEvent){RAW_MOVE, 0, 0, 0, 110, 210});
    script_add(&script, 1000, (RawEvent){RAW_BUTTON_DOWN, 0, 0, 0, 110, 210});
    script_add(&script, 1050, (RawEvent){RAW_BUTTON_UP, 0, 0, 0, 120, 220});
    script_add(&script, 1100, (RawEvent){RAW_BUTTON_DOWN, 1, 0, 0, 120, 220});
    script_add(&script, 1150, (RawEvent){RAW_BUTTON_UP, 1, 0, 0, 120, 220});
    script_add(&script, 1200, (RawEvent){RAW_WHEEL, 0, 0, 0, 0, 1});
    script_add(&script, 1300, (RawEvent){RAW_BUTTON_UP, 0, 0, 0, 0, 0});
    script_add(&script, 5000, (RawEvent){RAW_MOVE, 0, 0, 0, 100, 200});
    script_key(&script, 5100, SHIFT, true, 0, 0);
    Input input;
    input_init(&input, &script.source);
    uint8_t roles[16];
    InputEvent event;
    /* Moves are joined. */
    CHECK(pass(&input, 10, roles, &event) == 1 && roles[0] == ROLE_POINT && event.x == 110 && event.y == 210);
    CHECK(event.device == DEVICE_MOUSE && input.device == DEVICE_MOUSE && script.pointer_shown);
    CHECK(pass(&input, 100, roles, &event) == 1 && roles[0] == ROLE_A && event.x == 120 && event.device == DEVICE_MOUSE);
    CHECK(pass(&input, 100, roles, NULL) == 0);
    CHECK(pass(&input, 100, roles, NULL) == 1 && roles[0] == ROLE_B);
    CHECK(pass(&input, 100, roles, &event) == 1 && roles[0] == ROLE_WHEEL && event.y == 1);
    /* A release without its press counts for nothing. */
    CHECK(pass(&input, 100, roles, NULL) == 0);
    /* The pointer hides 3 s after the last move; the loop wakes for it. */
    while (script.now < 4000)
        pass(&input, 5000, roles, NULL);
    CHECK(script.now == 4000 && !script.pointer_shown);
    /* So does a key, also one without a role. */
    CHECK(pass(&input, 1000, roles, NULL) == 1 && roles[0] == ROLE_POINT && script.pointer_shown);
    CHECK(pass(&input, 1000, roles, NULL) == 0 && !script.pointer_shown);
}

void test_input_reads_the_pad(void)
{
    Script script;
    script_init(&script);
    script.pad[1] = GAME;
    Input input;
    input_init(&input, &script.source);
    uint8_t roles[16];
    InputEvent event;
    CHECK(input_busy(&input));
    /* The mouse port is not read when it reported a mouse. */
    uint32_t mouse_reads = script.pad_reads[0];
    script.pad[1] = GAME | RED;
    CHECK(pass(&input, 20, roles, NULL) == 0);
    script.pad[1] = GAME;
    CHECK(pass(&input, 20, roles, &event) == 1 && roles[0] == ROLE_A && event.device == DEVICE_PAD);
    script.pad[1] = GAME | BLUE | PLAY;
    CHECK(pass(&input, 20, roles, NULL) == 2 && roles[0] == ROLE_B && roles[1] == ROLE_MENU);
    script.pad[1] = GAME | JOY_UP;
    CHECK(pass(&input, 20, roles, NULL) == 1 && roles[0] == ROLE_UP);
    uint32_t repeats = 0;
    for (int i = 0; i < 30; i++)
        repeats += pass(&input, 20, roles, NULL);
    CHECK(repeats >= 2 && repeats <= 4);
    script.pad[1] = GAME;
    pass(&input, 20, roles, NULL);
    CHECK(script.pad_reads[0] == mouse_reads);

    /* A port of unknown type counts for nothing. */
    script_init(&script);
    script.pad[1] = 0x40000000;
    input_init(&input, &script.source);
    for (int i = 0; i < 5; i++)
        CHECK(pass(&input, 500, roles, NULL) == 0 && !input_busy(&input));

    /* A joystick: fire is A, held it is B; it keeps the loop awake only while it is used. */
    script_init(&script);
    script.pad[1] = JOYSTICK;
    input_init(&input, &script.source);
    CHECK(!input_busy(&input));
    script.pad[1] = JOYSTICK | RED;
    pass(&input, 20, roles, NULL);
    CHECK(input_busy(&input));
    uint32_t got = 0;
    for (int i = 0; i < 40 && !got; i++)
        got = pass(&input, 20, roles, &event);
    CHECK(got == 1 && roles[0] == ROLE_B && event.device == DEVICE_JOYSTICK);
    script.pad[1] = JOYSTICK;
    CHECK(pass(&input, 20, roles, NULL) == 0);
    script.now += 40000;
    pass(&input, 20, roles, NULL);
    CHECK(!input_busy(&input));
}

void test_input_reset_forgets_held_keys(void)
{
    Script script;
    script_init(&script);
    script_key(&script, 1000, F10, true, 0, 0);
    script_key(&script, 1300, F10, true, 0, QUALIFIER_REPEAT);
    script_key(&script, 1400, F10, false, 0, 0);
    script_key(&script, 1400, RETURN, false, 0, 0);
    Input input;
    input_init(&input, &script.source);
    uint8_t roles[16];
    CHECK(pass(&input, 100, roles, NULL) == 1 && roles[0] == ROLE_MENU);
    /* Back from a game: the quit key F10 is still down, and the new window shows the pointer. */
    script.pointer_shown = true;
    input_reset(&input);
    CHECK(!script.pointer_shown);
    while (script.now < 1500)
        CHECK(pass(&input, 100, roles, NULL) == 0);
    CHECK(!input_busy(&input));
}
