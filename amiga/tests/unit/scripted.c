#include "scripted.h"

#include "base/file.h"
#include "check.h"

#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

static uint32_t script_wait(InputSource *source, uint32_t ms)
{
    Script *script = (Script *)source;
    script->last_wait = ms;
    uint32_t until = script->now + ms;
    if (script->next < script->count && script->times[script->next] < until)
        until = script->times[script->next] > script->now ? script->times[script->next] : script->now;
    script->now = until;
    return script->now;
}

static bool script_next(InputSource *source, RawEvent *event)
{
    Script *script = (Script *)source;
    if (script->next >= script->count || script->times[script->next] > script->now)
        return false;
    *event = script->events[script->next++];
    return true;
}

static uint32_t script_pad(InputSource *source, uint8_t port)
{
    Script *script = (Script *)source;
    script->pad_reads[port]++;
    return script->pad[port];
}

static void script_show_pointer(InputSource *source, bool shown)
{
    ((Script *)source)->pointer_shown = shown;
}

static void script_attach(InputSource *source, void *window)
{
    ((Script *)source)->window = window;
}

static const InputSourceKind script_kind = {script_wait, script_next, script_pad, script_show_pointer, script_attach};

void script_init(Script *script)
{
    memset(script, 0, sizeof *script);
    script->source.kind = &script_kind;
    script->now = 1000;
    script->pointer_shown = true;
}

void script_add(Script *script, uint32_t at, RawEvent event)
{
    script->times[script->count] = at;
    script->events[script->count++] = event;
}

void script_key(Script *script, uint32_t at, uint8_t code, bool down, char letter, uint8_t qualifiers)
{
    script_add(script, at, (RawEvent){down ? RAW_KEY_DOWN : RAW_KEY_UP, code, letter, qualifiers, 0, 0});
}

/* Copies the file from to the folder to as name. */
static void copy(const char *from, const char *to, const char *name)
{
    File file;
    CHECK(file_open(&file, from));
    uint8_t *data = malloc(file.size ? file.size : 1);
    CHECK(file_read(&file, 0, data, file.size));
    file_close(&file);
    char path[700], tmp[710];
    snprintf(path, sizeof path, "%s/%s", to, name);
    snprintf(tmp, sizeof tmp, "%s.tmp", path);
    CHECK(file_replace(path, tmp, data, file.size));
    free(data);
}

const char *script_folder(const char *name, bool without_catalog)
{
    static char folder[300];
    char ui[320], state[320], catalog[320];
    snprintf(folder, sizeof folder, "%.200s", test_path(name));
    snprintf(ui, sizeof ui, "%s/ui", folder);
    snprintf(state, sizeof state, "%s/state", folder);
    snprintf(catalog, sizeof catalog, "%s/catalog", folder);
    mkdir(folder, 0755), mkdir(ui, 0755), mkdir(state, 0755);
    static const char *const fonts[] = {"title-xl.fnt", "title.fnt", "body.fnt", "label.fnt", "meta.fnt",
        "icons-24.fnt", "icons-19.fnt", "shapes.fnt"};
    for (int i = 0; i < 8; i++)
        copy(i == 5 || i == 6 ? "tests/fixtures/ui/icons-19.fnt" : "tests/fixtures/ui/meta.fnt", ui, fonts[i]);
    if (without_catalog)
        return folder;
    mkdir(catalog, 0755);
    DIR *dir = opendir("tests/fixtures/catalog");
    struct dirent *entry;
    while (dir && (entry = readdir(dir)))
        if (entry->d_name[0] != '.') {
            char from[600];
            snprintf(from, sizeof from, "tests/fixtures/catalog/%s", entry->d_name);
            copy(from, catalog, entry->d_name);
        }
    if (dir)
        closedir(dir);
    return folder;
}
