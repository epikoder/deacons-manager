-- An order source can be archived: hidden from the Settings list and from website status, nothing pulled, and
-- everything kept (its orders, its name, its address and how it was read, and its status history). It can be
-- brought back. Archiving replaces deleting, which lost the address and the status history.
ALTER TABLE server.order_source ADD COLUMN IF NOT EXISTS archived_at timestamptz;
