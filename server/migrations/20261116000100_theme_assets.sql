-- Files an imported or edited theme uses (pictures, fonts, PDFs). The database is the source of truth; they
-- are copied to the public bucket so a published store loads them from there.
CREATE TABLE IF NOT EXISTS affiliates.theme_asset (
    theme_id     integer     NOT NULL REFERENCES affiliates.theme (id) ON DELETE CASCADE,
    path         text        NOT NULL,
    content_type text        NOT NULL,
    size         integer     NOT NULL,
    bytes        bytea       NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (theme_id, path)
);
