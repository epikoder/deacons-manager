-- How the affiliates' websites are doing: whether they are reachable (checked by
-- the server on a timer), whether the storefront stub is on the page, and how
-- many times the storefront page was loaded each day.

-- Page loads per storefront per day (counted by a beacon from the page).
CREATE TABLE IF NOT EXISTS affiliates.site_day (
  affiliate_id uuid NOT NULL REFERENCES affiliates.site (affiliate_id) ON DELETE CASCADE,
  day          date NOT NULL,
  views        integer NOT NULL DEFAULT 0,
  PRIMARY KEY (affiliate_id, day)
);

-- The latest check of each address the server watches: an affiliate's domain,
-- or the site an order source is pulled from.
CREATE TABLE IF NOT EXISTS server.health (
  target       text NOT NULL,
  kind         text NOT NULL CHECK (kind IN ('domain', 'source')),
  affiliate_id uuid REFERENCES affiliates.site (affiliate_id) ON DELETE CASCADE,
  source_id    integer REFERENCES server.order_source (id) ON DELETE CASCADE,
  ok           boolean NOT NULL,
  http_status  integer,
  latency_ms   integer,
  embed_found  boolean,
  error        text NOT NULL DEFAULT '',
  fail_streak  integer NOT NULL DEFAULT 0,
  checked_at   timestamptz NOT NULL DEFAULT now(),
  -- A store's domain and an order source can be the same address, so both kinds are kept apart.
  PRIMARY KEY (kind, target)
);
CREATE INDEX IF NOT EXISTS server_health_affiliate ON server.health (affiliate_id) WHERE affiliate_id IS NOT NULL;

-- Every check, for uptime over time (pruned after 45 days).
CREATE TABLE IF NOT EXISTS server.health_log (
  id          bigserial PRIMARY KEY,
  target      text NOT NULL,
  kind        text NOT NULL,
  at          timestamptz NOT NULL DEFAULT now(),
  ok          boolean NOT NULL,
  http_status integer,
  latency_ms  integer
);
CREATE INDEX IF NOT EXISTS server_health_log_target ON server.health_log (kind, target, at DESC);
