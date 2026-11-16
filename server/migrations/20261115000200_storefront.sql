-- Affiliate storefronts: each affiliate can have a page (published as static
-- files, see the server's publish module), prices (default + markup), a theme,
-- domains and their own dashboard logins. An affiliate is a row in
-- public.affiliates; a storefront extends it (affiliates.site). Orders placed on
-- a storefront are ordinary rows in public.orders with source = the site's
-- slug, so confirming, assigning, delivering and earnings all work as before.

CREATE SCHEMA IF NOT EXISTS affiliates;

CREATE TABLE IF NOT EXISTS affiliates.product (
  id           serial PRIMARY KEY,
  code         text NOT NULL UNIQUE CHECK (code ~ '^[a-z][a-z0-9_-]{1,39}$'),
  name         text NOT NULL,
  item         text NOT NULL,                       -- what public.orders.item holds
  exam         text NOT NULL DEFAULT '',            -- 'jamb', 'waec' or 'both'
  books        integer NOT NULL DEFAULT 0 CHECK (books >= 0),
  books_config jsonb NOT NULL DEFAULT '{}',         -- subject -> count, if fixed
  price        integer NOT NULL CHECK (price >= 0),
  sort         integer NOT NULL DEFAULT 0,
  active       boolean NOT NULL DEFAULT true,
  created_at   timestamptz NOT NULL DEFAULT now(),
  updated_at   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS affiliates.theme (
  id         serial PRIMARY KEY,
  key        text NOT NULL UNIQUE CHECK (key ~ '^[a-z][a-z0-9_-]{1,39}$'),
  name       text NOT NULL,
  tokens     jsonb NOT NULL,
  is_default boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS affiliate_theme_one_default ON affiliates.theme (is_default) WHERE is_default;

CREATE TABLE IF NOT EXISTS affiliates.site (
  affiliate_id   uuid PRIMARY KEY REFERENCES public.affiliates (id) ON DELETE CASCADE,
  slug           text NOT NULL UNIQUE CHECK (slug ~ '^[a-z][a-z0-9-]{1,39}$'),
  status         text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
  whatsapp_phone text NOT NULL DEFAULT '',
  theme_id       integer REFERENCES affiliates.theme (id) ON DELETE SET NULL,
  pixel_id       text NOT NULL DEFAULT '',
  notes          text NOT NULL DEFAULT '',
  created_at     timestamptz NOT NULL DEFAULT now(),
  updated_at     timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS affiliates.domain (
  host         text PRIMARY KEY CHECK (host = lower(host)),
  affiliate_id uuid NOT NULL REFERENCES affiliates.site (affiliate_id) ON DELETE CASCADE,
  created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS affiliate_domain_affiliate ON affiliates.domain (affiliate_id);

-- Logins for the affiliate dashboard (separate from the office's).
CREATE TABLE IF NOT EXISTS affiliates.account (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  affiliate_id  uuid NOT NULL REFERENCES public.affiliates (id) ON DELETE CASCADE,
  email         text NOT NULL,
  full_name     text NOT NULL DEFAULT '',
  password_hash text NOT NULL,
  status        text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
  last_login_at timestamptz,
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS affiliate_account_email ON affiliates.account (lower(email));

-- An affiliate's markup on a product's default price. No row = the default.
CREATE TABLE IF NOT EXISTS affiliates.price (
  affiliate_id uuid NOT NULL REFERENCES affiliates.site (affiliate_id) ON DELETE CASCADE,
  product_id   integer NOT NULL REFERENCES affiliates.product (id) ON DELETE CASCADE,
  markup       integer NOT NULL CHECK (markup >= 0),
  updated_at   timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (affiliate_id, product_id)
);

-- What a storefront order was priced at (the order row itself carries the
-- amount the customer paid, the office charge and the books).
CREATE TABLE IF NOT EXISTS affiliates.order_meta (
  order_id    uuid PRIMARY KEY REFERENCES public.orders (_id) ON DELETE CASCADE,
  product_id  integer REFERENCES affiliates.product (id) ON DELETE SET NULL,
  base_price  integer NOT NULL,
  markup      integer NOT NULL DEFAULT 0,
  source_host text NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS affiliates.snapshot (
  affiliate_id uuid PRIMARY KEY REFERENCES affiliates.site (affiliate_id) ON DELETE CASCADE,
  hash         text NOT NULL,
  published_at timestamptz NOT NULL DEFAULT now()
);

INSERT INTO affiliates.product (code, name, item, exam, books, price, sort) VALUES
  ('jamb', 'JAMB Bundle',        'Jamb Science',        'jamb', 4,  15000, 1),
  ('waec', 'WAEC Bundle',        'Waec Science',        'waec', 7,  20000, 2),
  ('both', 'JAMB & WAEC Bundle', 'Jamb & Waec Science', 'both', 11, 30000, 3)
ON CONFLICT (code) DO NOTHING;

INSERT INTO affiliates.theme (key, name, tokens, is_default) VALUES
  ('prep50',  'Prep50 blue',  '{"primary":"#2f3bff","primaryText":"#ffffff","accent":"#ffb020","background":"#f5f6fb","surface":"#ffffff","text":"#13131f","muted":"#5d6075","radius":"16px"}', true),
  ('emerald', 'Emerald',      '{"primary":"#0f9d6b","primaryText":"#ffffff","accent":"#f5a524","background":"#f2f8f5","surface":"#ffffff","text":"#10201a","muted":"#55685f","radius":"14px"}', false),
  ('sunset',  'Sunset',       '{"primary":"#f05a28","primaryText":"#ffffff","accent":"#1c2541","background":"#fff7f2","surface":"#ffffff","text":"#2a1710","muted":"#7a5c50","radius":"12px"}', false),
  ('royal',   'Royal purple', '{"primary":"#6d3fd8","primaryText":"#ffffff","accent":"#f4b942","background":"#f7f4fd","surface":"#ffffff","text":"#1e1533","muted":"#665d7d","radius":"18px"}', false),
  ('slate',   'Slate',        '{"primary":"#1f2937","primaryText":"#ffffff","accent":"#22c1c3","background":"#f3f4f6","surface":"#ffffff","text":"#111827","muted":"#6b7280","radius":"8px"}', false),
  ('rose',    'Rose',         '{"primary":"#d6336c","primaryText":"#ffffff","accent":"#2b8a3e","background":"#fff5f8","surface":"#ffffff","text":"#2b1320","muted":"#80566a","radius":"20px"}', false)
ON CONFLICT (key) DO NOTHING;
