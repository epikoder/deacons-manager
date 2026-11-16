-- Foundation for the Rust server: roles and permissions, sessions, the audit
-- log, order sources and settings. The server is the only thing that talks to
-- these tables; the legacy PostgREST tables (orders, agents, affiliates,
-- auth.users, configs) are reused as they are.

CREATE SCHEMA IF NOT EXISTS rbac;
CREATE SCHEMA IF NOT EXISTS server;

-- ── Passwords ───────────────────────────────────────────────────────────────
-- auth.users' trigger hashes whatever is written to `password`, so a password
-- the server had already hashed was hashed again and could not sign in. Keep a
-- value that already is a bcrypt hash; hash anything else exactly as before.
CREATE OR REPLACE FUNCTION auth.encrypt_password()
  RETURNS TRIGGER
  AS $$
BEGIN
  -- bcrypt-guard: a value that already is a bcrypt hash is stored as it is.
  IF TG_OP = 'INSERT' OR NEW.password IS DISTINCT FROM OLD.password THEN
    IF NEW.password IS NOT NULL
       AND NEW.password !~ '^\$2[abxy]\$[0-9]{2}\$[./A-Za-z0-9]{53}$' THEN
      NEW.password = public.crypt(NEW.password, gen_salt('bf'));
    END IF;
  END IF;
  RETURN NEW;
END;
$$
LANGUAGE plpgsql;

-- ── Roles and permissions ───────────────────────────────────────────────────
-- A permission is `area.read`, `area.write`, `area.*` or `*`; write implies
-- read. Areas: dashboard, orders, agents, stock, affiliates, storefronts,
-- exports, settings, audit, team. One role per office user.
CREATE TABLE IF NOT EXISTS rbac.role (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name        text NOT NULL CHECK (name ~ '^[a-z][a-z0-9_-]{1,39}$'),
  label       text NOT NULL,
  description text NOT NULL DEFAULT '',
  permissions text[] NOT NULL DEFAULT '{}',
  is_system   boolean NOT NULL DEFAULT false,
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS rbac_role_name ON rbac.role (name);

CREATE TABLE IF NOT EXISTS rbac.member (
  user_id     uuid PRIMARY KEY REFERENCES auth.users (id) ON DELETE CASCADE,
  role_id     uuid NOT NULL REFERENCES rbac.role (id),
  assigned_by text,
  assigned_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS rbac_member_role ON rbac.member (role_id);

INSERT INTO rbac.role (name, label, description, permissions, is_system) VALUES
  ('owner', 'Owner', 'Everything, including the team, roles and passwords.', ARRAY['*'], true),
  ('manager', 'Manager', 'Every area except the team and roles.',
    ARRAY['dashboard.*','orders.*','agents.*','stock.*','affiliates.*','storefronts.*','exports.*','settings.*','audit.*'], true),
  ('dispatcher', 'Dispatcher', 'Confirms orders and hands them to agents.',
    ARRAY['dashboard.read','orders.*','agents.read','stock.read','affiliates.read'], false),
  ('stock_keeper', 'Stock keeper', 'Issues books to agents and reviews what they report.',
    ARRAY['dashboard.read','orders.read','agents.*','stock.*','exports.read'], false),
  ('accountant', 'Accountant', 'Reads everything and exports records.',
    ARRAY['dashboard.read','orders.read','agents.read','stock.read','affiliates.read','storefronts.read','exports.*','audit.read'], false),
  ('viewer', 'Viewer', 'Read-only access to every area but the team.',
    ARRAY['dashboard.read','orders.read','agents.read','stock.read','affiliates.read','storefronts.read','audit.read'], false)
ON CONFLICT (name) DO UPDATE
  SET permissions = EXCLUDED.permissions, label = EXCLUDED.label, description = EXCLUDED.description
  WHERE rbac.role.is_system;

-- Existing logins keep what they could do: admins were everything (owner),
-- everyone else could work on orders, agents and affiliates (manager).
INSERT INTO rbac.member (user_id, role_id, assigned_by)
SELECT u.id, r.id, 'migration'
FROM auth.users u
JOIN rbac.role r ON r.name = CASE WHEN u.role = 'admin' THEN 'owner' ELSE 'manager' END
WHERE u.deleted_at IS NULL
ON CONFLICT (user_id) DO NOTHING;

-- ── Sessions ────────────────────────────────────────────────────────────────
-- A signed-in person (office, agent or affiliate). The access token names the
-- session; deleting or revoking it signs the person out at once. The refresh
-- token is kept only as a hash.
CREATE TABLE IF NOT EXISTS server.session (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  kind         text NOT NULL CHECK (kind IN ('office', 'agent', 'affiliate')),
  principal_id uuid NOT NULL,
  refresh_hash text NOT NULL UNIQUE,
  user_agent   text NOT NULL DEFAULT '',
  created_at   timestamptz NOT NULL DEFAULT now(),
  expires_at   timestamptz NOT NULL,
  revoked_at   timestamptz
);
CREATE INDEX IF NOT EXISTS server_session_principal ON server.session (kind, principal_id);

-- ── Audit log ───────────────────────────────────────────────────────────────
-- Who changed what: orders handed out or delivered, stock moved, roles changed.
CREATE TABLE IF NOT EXISTS server.audit (
  id         bigserial PRIMARY KEY,
  at         timestamptz NOT NULL DEFAULT now(),
  actor_kind text NOT NULL,
  actor_id   text NOT NULL,
  actor_name text NOT NULL DEFAULT '',
  action     text NOT NULL,
  entity     text NOT NULL,
  entity_id  text NOT NULL DEFAULT '',
  detail     jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS server_audit_at ON server.audit (at DESC);
CREATE INDEX IF NOT EXISTS server_audit_entity ON server.audit (entity, entity_id);

-- ── Settings ────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS server.setting (
  key        text PRIMARY KEY,
  value      jsonb NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now(),
  updated_by text
);

INSERT INTO server.setting (key, value) VALUES
  ('office_rate', '10'),
  ('whatsapp_group_link', '""'),
  ('whatsapp_message', '"Hello, I would like to order Prep50 books."'),
  ('max_markup', '20000'),
  ('api_url', '""')
ON CONFLICT (key) DO NOTHING;

-- ── Order sources ───────────────────────────────────────────────────────────
-- The affiliate sites whose orders are pulled in (the browser used to poll
-- these; the server does it now). `kind` says how the site answers:
--   jamb_waec      the older api.php sites
--   product_table  the /api/orders_v1 sites
CREATE TABLE IF NOT EXISTS server.order_source (
  id             serial PRIMARY KEY,
  name           text NOT NULL UNIQUE,
  url            text NOT NULL,
  kind           text NOT NULL CHECK (kind IN ('jamb_waec', 'product_table')),
  site_url       text NOT NULL DEFAULT '',
  since          date NOT NULL DEFAULT '2024-11-01',
  active         boolean NOT NULL DEFAULT true,
  last_pulled_at timestamptz,
  last_error     text NOT NULL DEFAULT '',
  last_count     integer NOT NULL DEFAULT 0
);

INSERT INTO server.order_source (name, url, kind, site_url, since) VALUES
  ('Prep50Book',  'https://prep50book.prep50mobileapp.com.ng/api.php',     'jamb_waec',     'https://prep50book.prep50mobileapp.com.ng',     '2024-12-01'),
  ('Prep50BookList', 'https://prep50booklist.prep50mobileapp.com.ng/api.php', 'jamb_waec',  'https://prep50booklist.prep50mobileapp.com.ng', '2024-12-01'),
  ('Prep50BookSales', 'https://prep50sales.prep50mobileapp.com.ng/api.php', 'jamb_waec',    'https://prep50sales.prep50mobileapp.com.ng',    '2024-12-01'),
  ('Nkemobi',     'https://nkemobi.prep50mobileapp.com.ng/api.php',        'jamb_waec',     'https://nkemobi.prep50mobileapp.com.ng',        '2024-12-01'),
  ('Mommacare',   'https://mommacare.com.ng/api.php',                      'jamb_waec',     'https://mommacare.com.ng',                      '2024-12-01'),
  ('Arinze',      'https://arinze.prep50.com.ng/api/orders_v1',            'product_table', 'https://arinze.prep50.com.ng',                  '2024-12-01'),
  ('Nnacho',      'https://nnacho.prep50.com.ng/api/orders_v1',            'product_table', 'https://nnacho.prep50.com.ng',                  '2024-12-01'),
  ('Emeka',       'https://emeka.prep50.com.ng/api/orders_v1',             'product_table', 'https://emeka.prep50.com.ng',                   '2024-12-01'),
  ('Ella',        'https://ella.prep50.com.ng/api/orders_v1',              'product_table', 'https://ella.prep50.com.ng',                    '2025-09-01'),
  ('utme2026topcandidate', 'https://utme2026topcandidate.prep50.com.ng/api/orders_v1', 'product_table', 'https://utme2026topcandidate.prep50.com.ng', '2025-09-01'),
  ('Nanyalove',   'https://nanyalove.com.ng/api.php',                      'jamb_waec',     'https://nanyalove.com.ng',                      '2025-05-01'),
  ('Winbest',     'https://www.winbestinternational.com.ng/api.php',       'jamb_waec',     'https://www.winbestinternational.com.ng',       '2025-05-01')
ON CONFLICT (name) DO NOTHING;
