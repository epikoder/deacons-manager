-- Agents' accountability: what an agent was given, what they delivered or sold,
-- what they returned, and what they say they hold. Replaces the loose
-- `agents.books` JSON as the record (the JSON is still kept in step, so the
-- old screens and reports keep working).

CREATE SCHEMA IF NOT EXISTS stock;

-- What an agent can do on an order beyond "pending" and "delivered".
ALTER TABLE public.orders
  ADD COLUMN IF NOT EXISTS failed_reason text,
  ADD COLUMN IF NOT EXISTS agent_note text,
  ADD COLUMN IF NOT EXISTS note text,
  ADD COLUMN IF NOT EXISTS updated_at timestamp DEFAULT CURRENT_TIMESTAMP;
CREATE INDEX IF NOT EXISTS orders_agent_idx ON public.orders (agent_id) WHERE agent_id IS NOT NULL;

-- An agent's login to their own portal (one per agent).
CREATE TABLE IF NOT EXISTS stock.agent_account (
  agent_id      uuid PRIMARY KEY REFERENCES public.agents (id) ON DELETE CASCADE,
  email         text NOT NULL,
  password_hash text NOT NULL,
  status        text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
  last_login_at timestamptz,
  created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS stock_agent_account_email ON stock.agent_account (lower(email));

-- The ledger. `qty` is the effect on what the agent holds: books given to them
-- are positive; books delivered, sold directly or returned are negative.
--   opening      what the old `agents.books` said when this started
--   issued       the office gave the agent books
--   returned     the agent gave books back
--   delivered    an order was delivered (written when it is marked delivered)
--   direct_sale  the agent sold books outside an order
--   adjustment   the office corrected the record (a reason is required)
-- An entry is never edited or deleted: a mistake is voided, with a reason.
CREATE TABLE IF NOT EXISTS stock.entry (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  agent_id    uuid NOT NULL REFERENCES public.agents (id),
  kind        text NOT NULL CHECK (kind IN ('opening', 'issued', 'returned', 'delivered', 'direct_sale', 'adjustment')),
  subject     text NOT NULL,
  qty         integer NOT NULL CHECK (qty <> 0),
  order_id    uuid REFERENCES public.orders (_id) ON DELETE SET NULL,
  amount      integer CHECK (amount IS NULL OR amount >= 0),   -- money taken, for a direct sale
  party       text NOT NULL DEFAULT '',                        -- who bought, for a direct sale
  note        text NOT NULL DEFAULT '',
  actor_kind  text NOT NULL,
  actor_id    text NOT NULL,
  actor_name  text NOT NULL DEFAULT '',
  created_at  timestamptz NOT NULL DEFAULT now(),
  voided_at   timestamptz,
  voided_by   text,
  void_reason text,
  CONSTRAINT stock_entry_sign CHECK (
    (kind IN ('opening', 'issued') AND qty > 0)
    OR (kind IN ('returned', 'delivered', 'direct_sale') AND qty < 0)
    OR kind = 'adjustment')
);
CREATE INDEX IF NOT EXISTS stock_entry_agent ON stock.entry (agent_id, created_at DESC);
CREATE INDEX IF NOT EXISTS stock_entry_order ON stock.entry (order_id) WHERE order_id IS NOT NULL;
-- An order is delivered once: one live ledger line per order and subject.
CREATE UNIQUE INDEX IF NOT EXISTS stock_entry_delivered_once
  ON stock.entry (order_id, subject) WHERE kind = 'delivered' AND voided_at IS NULL;

-- What an agent reports holding, checked against what the ledger says they
-- should hold. A difference is a variance the office reviews.
CREATE TABLE IF NOT EXISTS stock.count (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  agent_id    uuid NOT NULL REFERENCES public.agents (id),
  counted     jsonb NOT NULL,
  expected    jsonb NOT NULL,
  variance    jsonb NOT NULL,                  -- counted - expected, by subject
  note        text NOT NULL DEFAULT '',
  status      text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'dismissed')),
  actor_name  text NOT NULL DEFAULT '',
  created_at  timestamptz NOT NULL DEFAULT now(),
  reviewed_by text,
  reviewed_at timestamptz,
  review_note text
);
CREATE INDEX IF NOT EXISTS stock_count_agent ON stock.count (agent_id, created_at DESC);
CREATE INDEX IF NOT EXISTS stock_count_open ON stock.count (status) WHERE status = 'open';

-- Start the ledger from what the old record said.
INSERT INTO stock.entry (agent_id, kind, subject, qty, note, actor_kind, actor_id, actor_name)
SELECT a.id, 'opening', b.key, b.value::int, 'Carried over from the old agent record', 'system', 'migration', 'Migration'
FROM public.agents a, LATERAL json_each_text(coalesce(a.books, '{}'::json)) b
WHERE b.value ~ '^[0-9]+$' AND b.value::int > 0
  AND NOT EXISTS (SELECT 1 FROM stock.entry e WHERE e.agent_id = a.id AND e.kind = 'opening');
