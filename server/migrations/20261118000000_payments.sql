-- Agents turn in the money for what they deliver. A delivered order is "unpaid" until its money has been turned
-- in; an agent turns in several orders at once, in one payment, so a payment (`payments.remittance`) holds many
-- orders (`payments.remittance_order`) and each order carries its own payment status.
--
--   unpaid      delivered, money not turned in yet (the starting point for every order)
--   processing  in a payment that has been started online and not yet confirmed
--   paid        its money has been turned in (online, or recorded by the office)
--
-- What an agent turns in for one order is the order's amount less their delivery pay (they keep that out of the
-- cash). Online payments go through Paystack and are confirmed by the server (webhook and a verify call), never
-- by the browser. The office can also record payments by hand, for a few orders or a whole date range, so older
-- orders can catch up (`method` says which: paystack, manual, or backfill from the command line).

CREATE SCHEMA IF NOT EXISTS payments;

CREATE TABLE IF NOT EXISTS payments.remittance (
  id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  reference        text NOT NULL UNIQUE,
  agent_id         uuid NOT NULL REFERENCES public.agents (id),
  method           text NOT NULL CHECK (method IN ('paystack', 'manual', 'backfill')),
  status           text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'success', 'failed', 'abandoned')),
  amount           bigint NOT NULL CHECK (amount >= 0),      -- naira turned in (sum of the orders' amounts)
  order_count      integer NOT NULL CHECK (order_count >= 0),
  email            text NOT NULL DEFAULT '',                 -- who Paystack knows the payer as
  access_code      text,                                     -- opens the Paystack checkout for this payment
  paystack_id      bigint,
  channel          text,
  fee              bigint,                                   -- what Paystack kept, in kobo
  gateway_response text,
  note             text NOT NULL DEFAULT '',
  actor_kind       text NOT NULL,
  actor_id         text NOT NULL,
  actor_name       text NOT NULL DEFAULT '',
  created_at       timestamptz NOT NULL DEFAULT now(),
  paid_at          timestamptz,
  updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS payments_remittance_agent ON payments.remittance (agent_id, created_at DESC);
CREATE INDEX IF NOT EXISTS payments_remittance_status ON payments.remittance (status, created_at DESC);

-- The orders in a payment, with what each was worth when it was turned in.
CREATE TABLE IF NOT EXISTS payments.remittance_order (
  remittance_id uuid NOT NULL REFERENCES payments.remittance (id) ON DELETE CASCADE,
  order_id      uuid NOT NULL REFERENCES public.orders (_id) ON DELETE CASCADE,
  order_amount  integer NOT NULL,
  delivery_cost integer NOT NULL DEFAULT 0,
  amount        integer NOT NULL CHECK (amount >= 0),         -- order_amount - delivery_cost, never below zero
  PRIMARY KEY (remittance_id, order_id)
);
CREATE INDEX IF NOT EXISTS payments_remittance_order_order ON payments.remittance_order (order_id);

ALTER TABLE public.orders
  ADD COLUMN IF NOT EXISTS payment_status text NOT NULL DEFAULT 'unpaid' CHECK (payment_status IN ('unpaid', 'processing', 'paid')),
  ADD COLUMN IF NOT EXISTS paid_on timestamptz,
  ADD COLUMN IF NOT EXISTS payment_id uuid REFERENCES payments.remittance (id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS orders_owed_idx ON public.orders (agent_id) WHERE delivery_status = 'delivered' AND payment_status <> 'paid';
CREATE INDEX IF NOT EXISTS orders_payment_idx ON public.orders (payment_id) WHERE payment_id IS NOT NULL;

-- The new area, for the roles that come with the system: the manager and accountant handle money; a viewer can look.
UPDATE rbac.role SET permissions = array_append(permissions, 'payments.*')
 WHERE name IN ('manager', 'accountant') AND NOT EXISTS (SELECT 1 FROM unnest(permissions) p WHERE p LIKE 'payments.%');
UPDATE rbac.role SET permissions = array_append(permissions, 'payments.read')
 WHERE name = 'viewer' AND NOT EXISTS (SELECT 1 FROM unnest(permissions) p WHERE p LIKE 'payments.%');
