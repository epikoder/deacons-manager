-- A theme can also carry a thank-you page: shown in place of the store once an order has gone through.
-- `seed_hash` remembers what a built-in theme was seeded with, so an unedited built-in is refreshed when the
-- server ships a newer copy while an edited one is left alone.
ALTER TABLE affiliates.theme
    ADD COLUMN IF NOT EXISTS thanks_html text NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS thanks_css  text NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS seed_hash   text NOT NULL DEFAULT '';
