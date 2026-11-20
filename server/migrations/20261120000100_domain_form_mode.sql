-- A third way for an address to be connected: `form`. The affiliate keeps their own page and design, and only the
-- page's order form sends orders here (the store itself is not shown from the bucket, so nothing checks for the
-- storefront snippet on the page).
DO $$
DECLARE c text;
BEGIN
  FOR c IN SELECT conname FROM pg_constraint WHERE conrelid = 'affiliates.domain'::regclass AND contype = 'c' AND pg_get_constraintdef(oid) ILIKE '%mode%' LOOP
    EXECUTE format('ALTER TABLE affiliates.domain DROP CONSTRAINT %I', c);
  END LOOP;
END $$;
ALTER TABLE affiliates.domain ADD CONSTRAINT domain_mode_check CHECK (mode IN ('stub', 'hosted', 'form'));
