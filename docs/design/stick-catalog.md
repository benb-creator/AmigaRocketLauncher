# Stick catalog, version 1.0

The stick catalog lists the games of a stick prepared by ARL ("Prepare stick for THEA1200") for a small front end that runs as an Amiga program (THEA1200 route B, `architecture.md` 7.6). It is made to be read by a 68020 program in C without a parser: fixed-size big-endian records, strings by offset, pictures as ILBM.

Writer: `StickCatalog::write` (`crates/arl-store/src/catalog.rs`), called by `StickPrep` (`crates/arl-core/src/stick_prep.rs`). Reference reader: `StickCatalog::read` in the same file; its tests write a catalog of version 1.1 and read it.

## Files

All files are in `ARL/catalog/` on the stick.

| File | Content |
|---|---|
| `catalog.hdr` | Header, 32 bytes in version 1.0 |
| `games.dat` | Game records |
| `cats.dat` | Category records |
| `catgames.dat` | Game indexes of the categories, 4 bytes each |
| `strings.dat` | Strings |
| `covers/<id>.iff` | Covers |

A catalog without `catalog.hdr` does not exist. The writer removes the header first and writes it last; each file is written to `<name>.arl-tmp` and renamed. A reader that finds no header shows no catalog.

## Rules

- All integers are unsigned and big-endian; offsets and counts are 4 bytes, indexes into `cats.dat` are 2 bytes with `0xFFFF` for none.
- Strings: ISO-8859-1, ended by a 0 byte, addressed by their byte offset in `strings.dat`. Offset 0 is the empty string. The writer stores each string once. Letters outside ISO-8859-1 lose their accents (`Ł` → `L`, `Œ` → `OE`), typographic quotes and dashes become `'` `"` `-`, other characters `?`.
- Paths are relative to the stick root with `/`, in the case they have on the stick.
- Versions: a reader accepts a catalog with its major version and any minor version. A minor version only adds fields at the end of records, adds files, or adds codes. Readers step through records by the record sizes in the header, never by the sizes they know, and read only the first 32 bytes of the header.
- Unknown codes: a game with an unknown `kind` or `format` is skipped, a category with an unknown `tree` too, with its children; references to skipped entries are dropped. An unknown `chipset` or `model` counts as AGA or A1200 (THEA1200's own machine).
- Games are sorted by sort title; categories come parents before children. A game is listed in the deepest category of each tree that applies to it.

## `catalog.hdr`

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | magic `ARLC` |
| 4 | 2 | major version = 1 |
| 6 | 2 | minor version = 0 |
| 8 | 4 | number of games |
| 12 | 4 | number of categories |
| 16 | 4 | size of `strings.dat` |
| 20 | 4 | created, seconds since 1978-01-01 (the Amiga's epoch) |
| 24 | 2 | size of a game record = 40 |
| 26 | 2 | size of a category record = 20 |
| 28 | 4 | reserved, 0 |

## `games.dat`

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | id: ARL's game id, stable while ARL's database lives |
| 4 | 4 | title (string) |
| 8 | 4 | sort title (string): lower case, articles moved, numbers padded |
| 12 | 4 | path (string): the `.lha`, the `.m3u`, the single image, the `.cue`, or the drawer |
| 16 | 4 | launch arguments (string): slave name and options for WHDLoad drawers; else empty |
| 20 | 4 | cover (string): file name in `covers/`; empty when there is none |
| 24 | 2 | year, 0 when unknown |
| 26 | 1 | kind: 0 game, 1 application, 2 demo, 3 disk magazine |
| 27 | 1 | format: 0 WHDLoad archive, 1 WHDLoad drawer, 2 floppy playlist (`.m3u`), 3 single floppy image, 4 CD image, 5 hard file |
| 28 | 1 | chipset: 0 OCS, 1 ECS, 2 AGA |
| 29 | 1 | model: 0 A500, 1 A500+, 2 A600, 3 A1200, 4 A4000, 5 CD32, 6 CDTV |
| 30 | 1 | players, 0 when unknown; 2 for two at once or in turns, 3 for three or more |
| 31 | 1 | number of game disks (floppies), 1 for a CD, else 0 |
| 32 | 2 | primary genre: index into `cats.dat` of its deepest category, `0xFFFF` for none |
| 34 | 2 | flags: bit 0 NTSC, bit 1 favourite, bit 2 CD32 pad, bit 3 mouse |
| 36 | 4 | reserved, 0 |

## `cats.dat` and `catgames.dat`

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | parent index, `0xFFFF` for a top category |
| 2 | 2 | tree: 0 genres, 1 folders, 2 years, 3 publishers |
| 4 | 4 | name (string) |
| 8 | 4 | index of the first entry in `catgames.dat` |
| 12 | 4 | number of entries |
| 16 | 4 | reserved, 0 |

`catgames.dat` holds 4-byte game indexes (positions in `games.dat`, from 0), grouped by category in the order of `cats.dat`.

| Tree | Categories written by ARL |
|---|---|
| Genres | ARL's genre tree, each level a category ("Shooter" → "Run and gun") |
| Folders | The folders of the prepared stick ("Games" → "A"); the game's own folder of a cue sheet is not one |
| Years | One per year, flat |
| Publishers | One per publisher, flat |

## Covers

`covers/<id>.iff`: IFF ILBM (`FORM`, `ILBM`), 144×180 pixels, chunks `BMHD`, `CMAP`, `BODY` in this order, each padded to an even size.

| Chunk | Content |
|---|---|
| `BMHD` | 144, 180, position 0, 0, 8 planes, no mask, compression 1 (ByteRun1), transparent colour 0, aspect 1:1, page 144×180 |
| `CMAP` | 256 colours, 3 bytes each (R, G, B with 8 bits); unused entries black |
| `BODY` | Per row, the 8 planes from bit 0 up, each 18 bytes (rows are padded to 16 pixels), each plane row packed alone with ByteRun1 |

ByteRun1: a byte `n` from 0 to 127 is followed by `n + 1` bytes to copy; `n` from −1 to −127 (as signed byte) by one byte to repeat `1 − n` times; −128 is skipped.

The colours are chosen per cover by median cut over 15-bit colours; the picture is made like ARL's grid thumbnail (a 4:5 cover fills the tile, another shape is centred on a blurred copy of itself). The writer is `arl_media::Ilbm`; `arl-core` gets it as a `CoverEncoder` set by the program. A cover is made again when its image is newer than the `.iff`; covers of games no longer in the catalog are removed.

## Reading from C (sketch)

```c
/* After reading catalog.hdr into hdr[32] and checking "ARLC" and major == 1: */
ULONG games = get32(hdr + 8), gsize = get16(hdr + 24);
for (ULONG i = 0; i < games; i++) {
    UBYTE *g = gamesdat + i * gsize;          /* step by the size in the header */
    if (g[26] > 3 || g[27] > 5) continue;     /* unknown kind or format: skip */
    char *title = strings + get32(g + 4);
    char *path = strings + get32(g + 12);
}
```
