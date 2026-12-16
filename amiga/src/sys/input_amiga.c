#include "sys/input.h"

#include "base/clock.h"

#include <devices/inputevent.h>
#include <devices/timer.h>
#include <dos/dos.h>
#include <intuition/intuition.h>
#include <libraries/lowlevel.h>
#include <proto/exec.h>
#include <proto/intuition.h>
#include <proto/keymap.h>
#include <proto/lowlevel.h>

/* An empty sprite hides the pointer: position and control, one line of data, the end; in chip memory. */
static __chip UWORD blank_pointer[6];

static uint32_t amiga_wait(InputSource *source, uint32_t ms)
{
    AmigaInput *input = (AmigaInput *)source;
    ULONG window = input->window ? 1ul << input->window->UserPort->mp_SigBit : 0;
    if (ms > 0) {
        input->timer->tr_node.io_Command = TR_ADDREQUEST;
        input->timer->tr_time.tv_secs = ms / 1000;
        input->timer->tr_time.tv_micro = ms % 1000 * 1000;
        SendIO(&input->timer->tr_node);
        /* Sleeps: the window's messages, the timer or Ctrl-C wake the task (5.3). */
        if (Wait(window | 1ul << input->port->mp_SigBit | SIGBREAKF_CTRL_C) & SIGBREAKF_CTRL_C)
            input->broken = true;
        if (!CheckIO(&input->timer->tr_node))
            AbortIO(&input->timer->tr_node);
        WaitIO(&input->timer->tr_node);
        /* WaitIO leaves the port's signal set when the reply came before it: the next Wait would
           return at once, and the loop would spin. */
        SetSignal(0, 1ul << input->port->mp_SigBit);
    } else if (SetSignal(0, SIGBREAKF_CTRL_C) & SIGBREAKF_CTRL_C)
        input->broken = true;
    return clock_ms();
}

static bool amiga_next(InputSource *source, RawEvent *event)
{
    AmigaInput *input = (AmigaInput *)source;
    if (input->broken) {
        input->broken = false;
        *event = (RawEvent){RAW_BREAK, 0, 0, 0, 0, 0};
        return true;
    }
    struct IntuiMessage *message;
    while (input->window && (message = (struct IntuiMessage *)GetMsg(input->window->UserPort))) {
        ULONG class = message->Class;
        UWORD code = message->Code, qualifier = message->Qualifier;
        *event = (RawEvent){0, 0, 0, 0, message->MouseX, message->MouseY};
        ReplyMsg(&message->ExecMessage);
        event->qualifiers = (uint8_t)((qualifier & (IEQUALIFIER_LSHIFT | IEQUALIFIER_RSHIFT) ? QUALIFIER_SHIFT : 0)
            | (qualifier & IEQUALIFIER_CONTROL ? QUALIFIER_CTRL : 0) | (qualifier & IEQUALIFIER_REPEAT ? QUALIFIER_REPEAT : 0));
        if (class == IDCMP_MOUSEMOVE) {
            event->kind = RAW_MOVE;
            return true;
        }
        if (class == IDCMP_MOUSEBUTTONS && (code & ~IECODE_UP_PREFIX) != IECODE_MBUTTON) {
            event->kind = code & IECODE_UP_PREFIX ? RAW_BUTTON_UP : RAW_BUTTON_DOWN;
            event->code = (code & ~IECODE_UP_PREFIX) == IECODE_LBUTTON ? 0 : 1;
            return true;
        }
        if (class != IDCMP_RAWKEY)
            continue;
        /* The wheel, as NewMouse drivers report it: raw keys 0x7A up and 0x7B down. */
        if (code == 0x7A || code == 0x7B) {
            *event = (RawEvent){RAW_WHEEL, 0, 0, 0, 0, code == 0x7A ? -1 : 1};
            return true;
        }
        if (code & IECODE_UP_PREFIX) {
            event->kind = RAW_KEY_UP;
            event->code = (uint8_t)(code & ~IECODE_UP_PREFIX);
            return true;
        }
        event->kind = RAW_KEY_DOWN;
        event->code = (uint8_t)code;
        /* The keymap's character without qualifiers, so Ctrl+D is 'd' and letters follow the layout. */
        if (KeymapBase) {
            struct InputEvent key = {0};
            key.ie_Class = IECLASS_RAWKEY;
            key.ie_Code = code;
            char text[4];
            if (MapRawKey(&key, (STRPTR)text, sizeof text, NULL) == 1)
                event->letter = text[0];
        }
        return true;
    }
    return false;
}

static uint32_t amiga_pad(InputSource *source, uint8_t port)
{
    (void)source;
    return LowLevelBase ? ReadJoyPort(port) : 0;
}

static void amiga_show_pointer(InputSource *source, bool shown)
{
    AmigaInput *input = (AmigaInput *)source;
    if (!input->window)
        return;
    if (shown)
        ClearPointer(input->window);
    else
        SetPointer(input->window, blank_pointer, 1, 16, 0, 0);
}

static void amiga_attach(InputSource *source, void *window)
{
    ((AmigaInput *)source)->window = window;
}

static const InputSourceKind amiga_input = {amiga_wait, amiga_next, amiga_pad, amiga_show_pointer, amiga_attach};

bool amiga_input_open(AmigaInput *input)
{
    input->source.kind = &amiga_input;
    input->window = NULL;
    input->broken = false;
    input->port = CreateMsgPort();
    input->timer = input->port ? (struct timerequest *)CreateIORequest(input->port, sizeof *input->timer) : NULL;
    if (input->timer && OpenDevice((CONST_STRPTR)TIMERNAME, UNIT_MICROHZ, &input->timer->tr_node, 0) == 0)
        return true;
    if (input->timer)
        DeleteIORequest(&input->timer->tr_node);
    if (input->port)
        DeleteMsgPort(input->port);
    input->timer = NULL;
    input->port = NULL;
    return false;
}

void amiga_input_close(AmigaInput *input)
{
    if (!input->timer)
        return;
    CloseDevice(&input->timer->tr_node);
    DeleteIORequest(&input->timer->tr_node);
    DeleteMsgPort(input->port);
    input->timer = NULL;
}
