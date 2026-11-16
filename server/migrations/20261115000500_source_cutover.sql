-- An order source (an affiliate's older website the server pulls orders from) is replaced by a
-- storefront. Its orders stay exactly where they are (public.orders, under the source's name, tied
-- to the affiliate through their source list), and the source is retired rather than deleted.
ALTER TABLE server.order_source
  ADD COLUMN IF NOT EXISTS replaced_by text NOT NULL DEFAULT '',   -- slug of the storefront that took over
  ADD COLUMN IF NOT EXISTS retired_at  timestamptz;
