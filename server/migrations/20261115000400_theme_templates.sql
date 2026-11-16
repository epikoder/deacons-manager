-- Themes are complete designs (HTML template + CSS), not colour sets, and a
-- store carries the details a theme prints: phone, links, address, tagline.

ALTER TABLE affiliates.theme
  ADD COLUMN IF NOT EXISTS description text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS html        text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS css         text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS font_url    text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS builtin     boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS updated_at  timestamptz NOT NULL DEFAULT now();

-- The first themes were only colour sets. They are replaced by the built-in designs
-- (seeded by `deacons-server migrate`); stores that used one fall back to the default.
DELETE FROM affiliates.theme WHERE html = '';

ALTER TABLE affiliates.site
  ADD COLUMN IF NOT EXISTS display_name     text NOT NULL DEFAULT '',   -- blank: the affiliate's name
  ADD COLUMN IF NOT EXISTS phone            text NOT NULL DEFAULT '',   -- blank: the affiliate's phone
  ADD COLUMN IF NOT EXISTS whatsapp_message text NOT NULL DEFAULT '',   -- blank: the office's message
  ADD COLUMN IF NOT EXISTS email            text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS address          text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS tagline          text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS about            text NOT NULL DEFAULT '',
  ADD COLUMN IF NOT EXISTS links            jsonb NOT NULL DEFAULT '{}';
