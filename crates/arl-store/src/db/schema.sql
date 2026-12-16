-- The cache database (appendix H). Raise CacheDb::VERSION with every change: a file of another
-- version is deleted and created anew. Sources are the JSON of `SourceId`; columns of enums,
-- lists and nested records hold JSON.

CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE source (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    serial TEXT,
    last_seen INTEGER NOT NULL,
    ticked INTEGER NOT NULL,
    download_target INTEGER NOT NULL,
    last_scan INTEGER
) WITHOUT ROWID;

-- Each file of a source as the last scan saw it, with its hashes once computed.
CREATE TABLE file (
    source TEXT NOT NULL,
    path_folded TEXT NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    sha1 BLOB,
    crc32 INTEGER,
    md5 BLOB,
    PRIMARY KEY (source, path_folded)
) WITHOUT ROWID;

-- AUTOINCREMENT: ids of deleted games and variants are never given again.
CREATE TABLE game (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The text form of `GameKey` for lookups; the key itself is restored from its JSON.
    key TEXT NOT NULL,
    key_json TEXT NOT NULL,
    title TEXT NOT NULL,
    sort_title TEXT NOT NULL,
    kind TEXT NOT NULL,
    year INTEGER,
    genre TEXT,
    genres TEXT NOT NULL,
    publisher TEXT,
    developer TEXT,
    players TEXT NOT NULL,
    models TEXT NOT NULL,
    controls TEXT NOT NULL,
    languages TEXT NOT NULL,
    formats TEXT NOT NULL,
    rating REAL,
    has_manual INTEGER NOT NULL,
    cover_path TEXT,
    cover_kind TEXT NOT NULL,
    cover_version INTEGER NOT NULL,
    cover_fetch TEXT NOT NULL,
    favourite INTEGER NOT NULL,
    last_played INTEGER,
    play_count INTEGER NOT NULL,
    added INTEGER NOT NULL,
    metadata_state TEXT NOT NULL,
    match_state TEXT NOT NULL,
    chosen INTEGER
);
CREATE INDEX game_key ON game (key);

CREATE TABLE variant (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    game INTEGER NOT NULL REFERENCES game (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    folder TEXT NOT NULL,
    media TEXT NOT NULL,
    name TEXT NOT NULL,
    languages TEXT NOT NULL,
    licence TEXT,
    hashes_known INTEGER NOT NULL,
    -- Ids found in the files.
    clues TEXT NOT NULL,
    -- The layers of the emulator settings.
    settings TEXT NOT NULL
);
CREATE INDEX variant_game ON variant (game);
CREATE INDEX variant_source ON variant (source, game);

-- The files of each variant, to find the variants of a changed or vanished file.
CREATE TABLE variant_file (
    source TEXT NOT NULL,
    path_folded TEXT NOT NULL,
    variant INTEGER NOT NULL REFERENCES variant (id) ON DELETE CASCADE,
    PRIMARY KEY (source, path_folded, variant)
) WITHOUT ROWID;
CREATE INDEX variant_file_variant ON variant_file (variant);

CREATE TABLE rom (
    path TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    -- Version and revision.
    kickstart TEXT NOT NULL,
    models TEXT NOT NULL,
    role TEXT NOT NULL,
    crc32 INTEGER NOT NULL,
    sha1 BLOB NOT NULL,
    encoded INTEGER NOT NULL,
    from_thea1200 INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX rom_source ON rom (source);

-- Ended jobs, in the text forms of the job service.
CREATE TABLE job_history (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    subject TEXT NOT NULL,
    state TEXT NOT NULL,
    ended INTEGER NOT NULL
);

-- The tables of the metadata service (T43), the online service (T47) and the reference index
-- (T40), as appendix H outlines them; their tasks define the contents.

-- What each provider said about the games of a key (the text form of `GameKey`), so a merge can
-- be repeated without fetching. The user's edits are the records of the provider "user".
CREATE TABLE metadata_record (
    game_key TEXT NOT NULL,
    provider TEXT NOT NULL,
    fetched INTEGER NOT NULL,
    record TEXT NOT NULL,
    PRIMARY KEY (game_key, provider)
) WITHOUT ROWID;

-- The merged full form of a game for its details page.
CREATE TABLE details (
    game INTEGER PRIMARY KEY REFERENCES game (id) ON DELETE CASCADE,
    details TEXT NOT NULL
);

-- The pictures and texts a scan found with a variant.
CREATE TABLE found_media (
    variant INTEGER PRIMARY KEY REFERENCES variant (id) ON DELETE CASCADE,
    media TEXT NOT NULL
);

-- The user's answer to the match of a game: a known game, or none of the candidates.
CREATE TABLE match_choice (
    game INTEGER PRIMARY KEY REFERENCES game (id) ON DELETE CASCADE,
    choice TEXT NOT NULL
);

-- The entries of the online lists by the key of their source ("aminet"): the catalog entry and
-- the variant it is in the library.
CREATE TABLE online_entry (
    source TEXT NOT NULL,
    entry TEXT NOT NULL,
    variant INTEGER NOT NULL,
    record TEXT NOT NULL,
    PRIMARY KEY (source, entry)
) WITHOUT ROWID;
CREATE INDEX online_entry_variant ON online_entry (variant);

-- Where the last fetch of each online list ended.
CREATE TABLE online_list (
    source TEXT PRIMARY KEY,
    state TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE known_game (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    year INTEGER,
    ids TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE known_alias (
    kind TEXT NOT NULL,
    value TEXT NOT NULL,
    known TEXT NOT NULL,
    PRIMARY KEY (kind, value, known)
) WITHOUT ROWID;
