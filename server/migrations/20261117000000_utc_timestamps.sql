-- Order times (and when an agent or affiliate was added) were timestamps without a time zone, so nothing said
-- whose clock they were on. They are UTC: the existing values are read as UTC and the columns become
-- `timestamptz`, so every time is one absolute moment and each screen shows it in the viewer's own time.
-- New rows get `now()`, which is UTC. Days are still cut at midnight in Lagos when the server groups or
-- filters by day (see the queries that say `AT TIME ZONE 'Africa/Lagos'`).
--
-- The one view over these columns (`public.affiliate_orders`, used by the older PostgREST apps) has to be
-- dropped to change its columns' type; it is recreated as it was, with its owner and grants.
DO $$
DECLARE
  v_def text;
  v_owner name;
  v_acl aclitem[];
  r record;
BEGIN
  IF to_regclass('public.affiliate_orders') IS NOT NULL THEN
    SELECT pg_get_viewdef(c.oid, true), pg_get_userbyid(c.relowner)::name, c.relacl
      INTO v_def, v_owner, v_acl
      FROM pg_class c WHERE c.oid = 'public.affiliate_orders'::regclass;
    DROP VIEW public.affiliate_orders;
  END IF;

  -- Only columns that are still without a zone, so running it twice changes nothing.
  FOR r IN
    SELECT table_name, column_name FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name IN ('orders', 'agents', 'affiliates')
      AND data_type = 'timestamp without time zone'
  LOOP
    EXECUTE format('ALTER TABLE public.%I ALTER COLUMN %I TYPE timestamptz USING %I AT TIME ZONE ''UTC''', r.table_name, r.column_name, r.column_name);
  END LOOP;

  IF v_def IS NOT NULL THEN
    EXECUTE 'CREATE VIEW public.affiliate_orders AS ' || v_def;
    EXECUTE format('ALTER VIEW public.affiliate_orders OWNER TO %I', v_owner);
    IF v_acl IS NOT NULL THEN
      FOR r IN SELECT (aclexplode(v_acl)).* LOOP
        IF r.grantee <> 0 AND pg_get_userbyid(r.grantee)::name = v_owner THEN CONTINUE; END IF;
        EXECUTE format('GRANT %s ON public.affiliate_orders TO %s', r.privilege_type,
                       CASE WHEN r.grantee = 0 THEN 'PUBLIC' ELSE quote_ident(pg_get_userbyid(r.grantee)::name) END);
      END LOOP;
    END IF;
  END IF;
END $$;
