-- Books and music can be asked for too, as a release from the sources, which is what's downloaded once it's approved.
CREATE TABLE requests_new (
    id             INTEGER PRIMARY KEY,
    user_id        INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    provider       TEXT NOT NULL, -- anilist | tmdb | release
    provider_id    TEXT NOT NULL,
    title          TEXT NOT NULL,
    year           INTEGER,
    poster         TEXT,
    overview       TEXT,
    library        TEXT,
    state          TEXT NOT NULL DEFAULT 'pending', -- pending | approved | declined
    series_id      INTEGER REFERENCES series(id) ON DELETE SET NULL,
    note           TEXT,
    created_at     INTEGER NOT NULL,
    decided_at     INTEGER,
    decided_by     INTEGER REFERENCES users(id) ON DELETE SET NULL,
    kind           TEXT NOT NULL DEFAULT 'show' CHECK (kind IN ('show', 'movie', 'book', 'music')),
    approval_token BLOB,
    release        TEXT, -- JSON
    download_id    INTEGER REFERENCES downloads(id) ON DELETE SET NULL
);

INSERT INTO requests_new (id, user_id, provider, provider_id, title, year, poster, overview, library, state, series_id,
    note, created_at, decided_at, decided_by, kind, approval_token)
SELECT id, user_id, provider, provider_id, title, year, poster, overview, library, state, series_id,
    note, created_at, decided_at, decided_by, kind, approval_token
FROM requests;

DROP TABLE requests;
ALTER TABLE requests_new RENAME TO requests;
CREATE INDEX requests_by_title ON requests(provider, kind, provider_id, state);
CREATE INDEX requests_by_download ON requests(download_id);
