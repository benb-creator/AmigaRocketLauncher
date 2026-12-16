/* arl, the front end on the THEA1200 (thea1200-frontend.md). */
#include "cli.h"

/* For AmigaOS's Version command. */
__attribute__((used)) static const char version_tag[] = "$VER: arl " ARL_VERSION " (" ARL_DATE ")";

int main(int argc, char **argv)
{
    return cli_run(argc, argv, stdout);
}
