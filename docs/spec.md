# Amiga Rocket Launcher – Specification

Source: https://github.com/benb-creator/AmigaRocketLauncher/issues/1

## Hardware and environment

The launcher must run on:
* TheA1200
* Raspberry Pi 4 and 5

Ideally, it also runs on:
* Linux AMD64
* Windows AMD64
* Mac M
* TheA500Mini
* Single board computers based on ARM64 with Linux

## Startup

The app is started either:
* at boot, from a USB stick
* from Amiga Workbench
* from the native desktop (Linux, Windows, Mac)

## Game and app sources

The games and applications can be coming from:

### USB-stick
* WHDLoad
* ADF - including multiple files
* DMS
* The same above compressed (within a ZIP file, or 7z), or an ISO, or compressed inside an ISO
* A directory structure in the USB stick and ISO is also displayed in the laucher, as one of multiple ways to find the games

### Online
* Amigaland
* archive.org
* Other legal sources with lots of games
* No illegal sources

You may hardcode those sources. Write specific listing and download clients for each site. (For other sources, the user will manually download and put them on the USB stick.)

Online games are displayed similarly to games that are already loaded locally. There's a switch that allows to show only local games or both. When I select an online game, it is downloaded transparently to the local USB stick, saved there, and added to the local collection.

## Metadata

### Kinds of data

We need at least the following information about a game:
* Name
* Year first published
* Description
* Cover image
* Which floppy disk images (may be multiple)
* Load and emulator settings
  * Which Amiga firmware version?
  * Graphics settings
  * Other emulation settings like CPU speed, JIT etc.
  * Can the floppy disk be loaded without delay, and/or can it be installed on a harddrive?

Ideally, we also have:
* Description of keyboard, mouse and gamepad mappings
* Manual from publisher
* Instructions from other users on how to use the game/app
* Other images
* Screenshots
* Ratings from users
* Reviews from users or magazines
* Online videos from reviews, player watching etc.

### Inside the compressed archive

If a zip or other archive clearly contains only a single game or app (e.g. 1-5 .adf or .dms files, all with a similar name prefix to the archive itself), then show them as single game and load them together. If there is an image in the same archive, use that as cover image. If there is a text file in the archive, use that as description. Skip text files that are not about the game, e.g. don't mention the game's name in any spelling form etc.

### Online enrichment

There may be multiple online sources available for the metadata, some next to the downloads, and some independent without downloads.

For local games, check online sources for additional data about the game. Do the same for downloaded online games where the original source does not provide all data and other sources have more data.

Fetch the data, and save it locally. Save it to a local database, and next to the game files itself in a directory or files - use existing structured convensions where possible, e.g. WHDLoad or similar. If the database gets lost, or a new stick is inserted, load the data from those files. Once fetched, use only the local data, don't refetch, unless the user specifically invokes a menu item to do that.

When fetching the data, be efficient and don't overload or strain servers.

## UI

### Browsing

* It should be easy to browse many games.
* Arrange the games/apps in both dimensions x and y as a grid.
* Allow categorization, with multiple criteria:
  * Directories (including nested) on USB stick or online source
  * Genre of game (nested genres, to avoid 500 games in genre "Action")
  * Other categories that might make sense
* Source (allow to select)
  * On device
  * Which USB stick - there may be multiple
  * Online, per source
* Filters

### UI style
* Similar to movie launchers with local movie stores.
* For each game: Cover image, optionally title as text, but nothing else. Minimalistic.
* Feels like going to a cinema
* Animations when moving focus to another game, going into a category etc.

### Game details
Show the informationa available for that game, see Metadata | Kinds of Data.

## Implementation

### Base software

* Use Amiberry in the latest version.
* Use Amiga firmware from the device (e.g. TheA1200), or from the USB stick. If both are missing, refer the user to Amiga Forever online shop.
* Do not illegally download any firmware, games or other software off the Internet. Only legal sources.

### Programming language and code design

* Your choice of Rust, Go, or TypeScript. Tell me what you chose.
* Avoid global functions and global variables where possible. (other than for generic util functions.)
* Code style like Parula mail app.
* Use Object Orientation and Gang of Four design patterns. Classes express inherent semantic concepts.
* Use observers. Logic uses observable collections, and each object is also observable.
* UI and logic is strictly separated in the code. The logic has no access to the UI, but UI uses that to be informed of changes in the logic.
* Multiple UI implementations are possible and easy to implement, but we build only one for now.

### Agents
* The orchestrator does no work, and does not review the code, and does not merging, but all work is done in agents.
* Research is done with Opus 5.5 agents, xhigh.
* UX/UI design and software design is done with Fable 5.x agents, xhigh. Use them very targetted, with all information already prepared by the research agents. The design agents only make decisions, no research, prototypes or coding, but only a description of how it should be. (If it's easy to make the description as HTML or graphic, do that.)
* Coding is done with Opus 5.5 agents, xhigh.

