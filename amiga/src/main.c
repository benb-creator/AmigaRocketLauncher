/* arl, the front end on the THEA1200 (thea1200-frontend.md). */
#include "cli.h"

#include <dos/dosextens.h>
#include <proto/exec.h>

/* For AmigaOS's Version command. */
__attribute__((used)) static const char version_tag[] = "$VER: arl " ARL_VERSION " (" ARL_DATE ")";

int main(int argc, char **argv)
{
    /* No "Please insert volume" requesters: a missing file is an answer, not a question (5.6). */
    struct Process *self = (struct Process *)FindTask(NULL);
    APTR window = self->pr_WindowPtr;
    self->pr_WindowPtr = (APTR)-1;
    int code = cli_run(argc, argv, stdout);
    self->pr_WindowPtr = window;
    return code;
}
