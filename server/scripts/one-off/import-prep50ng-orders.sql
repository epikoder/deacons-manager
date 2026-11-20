-- ONE-OFF (see import-prep50ng-orders.sh). Runs in one transaction: committed with APPLY=1, rolled back otherwise.
BEGIN;

CREATE TEMP TABLE src (
  order_ref text, full_name text, phone text, email text, state text, address text, items jsonb, total_amount int,
  status text, payment_status text, confirmed_subjects text, admin_note text, created_at timestamptz, updated_at timestamptz
) ON COMMIT DROP;
\copy src FROM '__CSV__' CSV

-- The store these orders count under, made if it isn't there yet. Its address is connected in "own page, own form" mode.
WITH a AS (
  INSERT INTO public.affiliates (fullname, phone, email, source_list)
  SELECT 'Prep50 (direct sales)', '09038356928', '', ARRAY[:'site'] WHERE NOT EXISTS (SELECT 1 FROM affiliates.site WHERE slug = :'site')
  RETURNING id
), s AS (
  INSERT INTO affiliates.site (affiliate_id, slug, notes) SELECT id, :'site', 'Orders from the prep50.ng /buy-books page.' FROM a RETURNING affiliate_id
)
INSERT INTO affiliates.domain (host, affiliate_id, mode) SELECT :'host', affiliate_id, 'form' FROM s ON CONFLICT (host) DO NOTHING;

-- Each old order, worked out the way a new one is: the bundles ticked become one order ("Jamb Science + Waec Art"),
-- priced as it was paid, with the office's cut taken from today's list price.
CREATE TEMP TABLE mapped ON COMMIT DROP AS
WITH lines AS (
  SELECT s.*, i.n,
         lower(i.it ->> 'exam') AS exam, lower(i.it ->> 'stream') AS stream, (i.it ->> 'price')::int AS price
    FROM src s, jsonb_array_elements(s.items) WITH ORDINALITY AS i(it, n)
), priced AS (
  SELECT l.*, p.id AS product_id, p.price AS list_price,
         CASE WHEN p.item LIKE '% Science' THEN regexp_replace(p.item, 'Science$', initcap(l.stream)) ELSE p.item || ' ' || initcap(l.stream) END AS item_name
    FROM lines l LEFT JOIN affiliates.product p ON p.code = l.exam
)
SELECT order_ref AS number,
       min(full_name) AS full_name, min(phone) AS phone, min(lower(email)) AS email, min(address) AS address,
       min(state) AS raw_state, min(total_amount) AS amount, min(status) AS status, min(payment_status) AS payment_status,
       min(confirmed_subjects) AS confirmed_subjects, min(admin_note) AS admin_note, min(created_at) AS created_at, min(updated_at) AS updated_at,
       string_agg(item_name, ' + ' ORDER BY n) AS item,
       (array_agg(product_id ORDER BY n))[1] AS product_id,
       sum(list_price)::int AS list_price,
       bool_or(product_id IS NULL) AS unknown_product
  FROM priced GROUP BY order_ref;

-- Nigerian states, the way the order list spells them ("Federal Capital Territory" is "FCT").
CREATE TEMP TABLE states (name text) ON COMMIT DROP;
INSERT INTO states VALUES ('Abia'),('Adamawa'),('Akwa Ibom'),('Anambra'),('Bauchi'),('Bayelsa'),('Benue'),('Borno'),('Cross River'),('Delta'),('Ebonyi'),('Edo'),('Ekiti'),('Enugu'),('FCT'),('Gombe'),('Imo'),('Jigawa'),('Kaduna'),('Kano'),('Katsina'),('Kebbi'),('Kogi'),('Kwara'),('Lagos'),('Nasarawa'),('Niger'),('Ogun'),('Ondo'),('Osun'),('Oyo'),('Plateau'),('Rivers'),('Sokoto'),('Taraba'),('Yobe'),('Zamfara');

\echo
\echo Not importable (an unknown bundle, or paid for already on the old site):
SELECT number, CASE WHEN unknown_product THEN 'no product with that code' ELSE 'payment status ' || payment_status END AS why
  FROM mapped WHERE unknown_product OR payment_status <> 'unpaid';

\echo
\echo Added:
INSERT INTO public.orders (id, source, email, fullname, phone, item, order_amount, address, state, delivery_status, office_charge, books, note,
                           confirmed_on, delivered_on, archived_on, created_at, updated_at)
SELECT m.number, :'site', m.email, trim(m.full_name), m.phone, m.item, m.amount, trim(m.address),
       coalesce((SELECT s.name FROM states s WHERE lower(s.name) = CASE WHEN lower(trim(m.raw_state)) IN ('federal capital territory', 'abuja', 'f.c.t') THEN 'fct' ELSE lower(trim(regexp_replace(m.raw_state, ' state$', '', 'i'))) END), trim(m.raw_state)),
       CASE WHEN m.status = 'delivered' THEN 'delivered' ELSE 'pending' END,
       ((m.list_price * coalesce((SELECT (value #>> '{}')::int FROM server.setting WHERE key = 'office_rate'), 10) + 50) / 100),
       '{}'::json,
       NULLIF(concat_ws(E'\n',
         CASE WHEN coalesce(m.confirmed_subjects, '') <> '' THEN 'Subjects confirmed: ' || m.confirmed_subjects END,
         NULLIF(m.admin_note, ''),
         CASE m.status WHEN 'dispatched' THEN 'On the old site this order was marked dispatched.' WHEN 'cancelled' THEN 'Cancelled on the old site.' END), ''),
       CASE WHEN m.status IN ('confirmed', 'dispatched', 'delivered') THEN m.updated_at END,
       CASE WHEN m.status = 'delivered' THEN m.updated_at END,
       CASE WHEN m.status = 'cancelled' THEN m.updated_at END,
       m.created_at, m.updated_at
  FROM mapped m
 WHERE NOT m.unknown_product AND m.payment_status = 'unpaid'
ON CONFLICT (source, id) DO NOTHING;

\echo Prices and the address each order came through:
INSERT INTO affiliates.order_meta (order_id, product_id, base_price, markup, source_host)
SELECT o._id, m.product_id, m.list_price, greatest(o.order_amount - m.list_price, 0), :'host'
  FROM public.orders o JOIN mapped m ON m.number = o.id
 WHERE o.source = :'site' AND NOT EXISTS (SELECT 1 FROM affiliates.order_meta x WHERE x.order_id = o._id);

\echo
\echo Now under the store:
SELECT count(*) AS orders, coalesce(sum(order_amount), 0) AS naira FROM public.orders WHERE source = :'site';

\echo
\echo States kept as written (not a Nigerian state):
SELECT m.number, m.raw_state FROM mapped m WHERE NOT EXISTS (SELECT 1 FROM states s WHERE lower(s.name) = CASE WHEN lower(trim(m.raw_state)) IN ('federal capital territory', 'abuja', 'f.c.t') THEN 'fct' ELSE lower(trim(regexp_replace(m.raw_state, ' state$', '', 'i'))) END);

\if :apply
  COMMIT;
  \echo Done: written.
\else
  ROLLBACK;
  \echo Nothing was written. Run again with APPLY=1 to write it.
\endif
