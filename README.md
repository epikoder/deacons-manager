# Deacons Manager

The back office of Deacon's Publishers' book distribution. The **office** confirms orders pulled from the affiliate sites, hands them to delivery **agents**, watches stock and money, and manages the **affiliates** and their storefronts. **Agents** and **affiliates** sign in to their own portals in the same dashboard.

Design rules live in [brand.md](brand.md). The server's own notes are in [server/README.md](server/README.md).

## How it fits together

```
affiliate sites ──(server polls)──▶ ┌────────────────┐        ┌───────────────┐
storefront pages ──(place order)──▶ │ Deacons server │ ─────▶ │  PostgreSQL   │
                                    │  (Rust, RBAC)  │        │ legacy tables │
dashboard (static React) ─ API ───▶ └───────┬────────┘        └───────────────┘
  office · agent · affiliate                │
                                            └─▶ public bucket: storefront files
```

- **`server/`**: the Rust server (Salvo, sqlx). It is the only thing that talks to the database. Every request is checked against who is signed in: office staff by **role and permission**, agents and affiliates by **ownership** (they only reach their own orders, stock or store).
- **`pages/`, `src/`**: the dashboard, a static React app (Vike, Tailwind 4, daisyUI 5). It has no backend of its own and talks only to the server (`src/api/client.ts`).
- The database keeps the legacy tables (`public.orders`, `public.agents`, `public.affiliates`, `auth.users`, the earning functions), so history and the older PostgREST consumers carry on. The server adds `rbac`, `stock`, `affiliates` (storefronts) and `server` schemas.

## What it does

- **Orders**: pulled from the affiliate sites by the server on a timer (no browser needs to be open), plus orders placed on storefronts. Confirm, assign, deliver, fail, reopen, archive. Search by name, phone in any format, address or order number.
- **Agents and accountability**: each agent has a portal login. They see only their own orders, mark them delivered or "couldn't deliver", record direct sales, and count their stock. Stock is an **append-only ledger** (issued, returned, delivered, direct sale, adjustment); mistakes are voided with a reason. An agent's stocktake is compared with the ledger and any difference goes to the office to accept or dismiss. An order can only be delivered by an agent with its books listed, and its books leave that agent's stock in the same step.
- **Affiliates and storefronts**: each affiliate can have a page published to a public bucket and loaded by a one-line stub on their own site. The office sets default prices, themes, the WhatsApp group and message once; affiliates set their own markup, theme and WhatsApp number from their dashboard. The page survives the server being down (ordering falls back to WhatsApp). Earnings use one formula: what the customer paid, less the books, the office's cut and delivery, never below zero; the office's cut is taken on the default price only.
- **Three ways to connect an address** (Storefronts → the store → Addresses): the two below, and **Own page, own form** for a page that keeps its own design and only connects its order form (next section). The store's **Deployment guide** shows the tabs that fit the addresses it has.
- **Two ways to show a store**: each address is either a **snippet** (the affiliate pastes a few lines into a page on their own hosting, as before; every existing address works this way) or **domain only** (the affiliate points a CNAME, or an A record for a bare domain, at the connection address set in Settings, and the system serves the store page itself, with the store's name and tagline for search and sharing; nothing to paste or upload). Switch an address between the two at any time under Storefronts → the store → Addresses, which shows the DNS records to add and whether the domain already points here. HTTPS for these domains comes from the edge proxy (`docker compose --profile edge up -d edge`, `docker/Caddyfile`): it gets a certificate the first time a domain is visited, but only after asking `/public/domain-check`, so only registered domains ever get one. Point the proxy's public IP and name at Settings → Connection IP / Connection address.
- **Roles and permissions**: Owner, Manager, Dispatcher, Stock keeper, Accountant, Viewer, and any role the owner adds. Permissions are `area.read`, `area.write`, `area.*` or `*` over eleven areas.
- **Money agents turn in**: agents pay for several delivered orders at once through Paystack; every order carries a payment status; the office can record payments by hand, by selection or by date range, and a command catches older orders up. See "Money agents turn in" below.
- **Exports**: orders, agents, payments, the stock ledger, stock differences, affiliates and earnings as CSV. Each download is in the activity log.
- **Themes**: a theme is a complete page design (an HTML template, its CSS and a font), not a colour set. It prints each store's own details through placeholders such as `{{phone}}`, `{{whatsapp_link}}`, `{{facebook}}`, `{{price_jamb}}` and loops over the bundles with `{{#each products}}`; `{{order_form}}` places the built-in order form. The page is drawn inside a shadow root so it can't clash with the affiliate's site, and templates can't contain scripts, frames or forms. The default theme, "Prep50 sales page", is the current Prep50 landing page from `deacons-resource-manager` (the swarm design: story, how topic-by-topic practice works, book covers, sample pages, results, pricing, FAQ, order form); "Prep50 classic" keeps the older red sales letter,. A theme can also have a thank-you page (its own HTML and CSS, with `{{order_ref}}`, `{{order_first_name}}`, `{{order_product}}`, `{{order_amount_text}}` and `{{order_phone}}`) that replaces the store once an order goes through; `data-p50-back` on a link returns to the store. A store's "Store details" form shows only the fields its chosen theme prints (the rest are under "Other details"), and warns when a field the theme always prints is empty. Save and Publish buttons stay disabled until something has changed. Storefronts → Themes has an editor with Edit and Preview tabs (double-click in the template for placeholders, common blocks and the theme's own files) and an **Import theme** button: a `.zip` (or one `.html` page) with `index.html`, `style.css`, optional `thanks.html`, `theme.json` and pictures/fonts/PDFs is read into the editor, links to its files become `{{theme_url}}path`, `html`/`body` selectors become the theme's wrapper, scripts and forms are dropped, and nothing is saved until Save is pressed; the files are stored with the theme and published to the bucket; every store (and each affiliate, from their own dashboard) sets its name, phone, WhatsApp number and message, email, address, tagline, about text and social links under "Store details", and picks a theme from a gallery drawn with their own details.
- **The office's number**: Settings → Customer contact has the Deacons phone number. Every store's thank-you page says the office will call from it (the built-in message, and `{{office_phone}}` / `{{office_call_link}}` in a theme), never a store's own number or the customer's.
- **The thank-you address:** when an order goes through, the store moves the page to `/thank-you` (a history change, not a reload, so a host without such a page can't break the order) and shows the theme's thank-you page there, counts a Meta Pixel `PageView` for that address and a `Lead` once per order. Opening or reloading `/thank-you` draws the thank-you page too, so on an address served from here (domain only) both the home page and `/thank-you` work by themselves, and on an affiliate's own hosting the store's page has a **Deployment guide** (shown only when an address uses their own hosting) with the files for it: **Static site** is an `index.html` and a `thank-you/index.html` that each hold the snippet; **cPanel (PHP)** is an `index.php` that keeps its own copy of the store in a `p50-store` folder beside it (the loader, script, style and the store's data), plus a one-line `thank-you/index.php`. Every page also carries the favicon, title, description and share picture in its HTML (a chat app reads the page without running scripts), so a link shared on WhatsApp or Facebook shows a preview: the hosted-domain page and the PHP page fill them from the store's name and tagline, the static files have them written in. Publishing a store also writes `sites/<slug>.hash`, a small file that changes whenever the theme, prices, contact details or the store's own script change; the PHP file looks at it at most every two minutes and downloads the files again only when it differs, keeps the last copy if the download fails, and falls back to loading from the bucket like the snippet if it has never had one. Back and forward switch between the store and the thank-you page.
- **Order sources and storefronts**: the older websites the server pulls orders from are replaced by storefronts over time. Everything lives in the same `public.orders` table, under the source's name and tied to the affiliate through their source list, so history carries over. A source's name can't change (it is stamped on its orders); instead a source is "handed over" to a storefront, which stops the pulling and keeps every order.
- **Pages with their own design (only the order form connected)**: a page like prep50.ng/buy-books keeps its own layout and sends only its order to `POST /public/orders` (open to any origin) with `{ site, full_name, phone, email, state, address, bundles }`. The entries in `bundles` (`"jamb-science"`, or `{ product, stream }`; streams are science, art, commercial) make **one order with one number** (item "Jamb Science + Waec Art", the total priced by the server; `separate: true` gives one order per bundle), and the answer has `ref`, `refs`, `orders`, `item` and `amount`; a refusal is `{ error: { message } }`. A plain HTML form can use the published `form.js` instead (`<form data-p50-form data-site="…" data-success="/thank-you">`, fields found by name, `<div data-p50-bundles>` and `<select data-p50-states>` filled from the store so the bundles and prices stay in the database, `[data-p50-total]`, a `p50:order` event, a hidden spam field added for you), and the store's **Deployment guide** has a third tab, "Own page, own form", with the form markup and a React/Vue example ready to copy for that store. `form.js` is published with the other store files (Publish all). **prep50.ng**: its form is connected in the address mode **Own page, own form**: it draws its bundles and prices from the `prep50` store (Storefronts → Prices; the page keeps a built-in list only as a safety net if the server can't be reached) and posts to the Deacons server (`VITE_ORDERS_URL`, default `https://console.prep50.ng`), no longer to its own table. The 35 orders that table holds are brought across once by `server/scripts/one-off/import-prep50ng-orders.sh` (it only reads the old database, shows what it would do before `APPLY=1` writes it, and keeps each order's old `BK-` number); delete that folder afterwards.
- **Website status and performance**: the server visits each affiliate's addresses (and the sites orders are pulled from) every 15 minutes and records whether they answer, how fast, and whether the storefront snippet is on the page; storefront pages count their own loads. Storefronts → Websites shows each store's status, page loads, orders and orders per load; each store, and each affiliate's own dashboard, shows a 30-day chart.
- **Activity log**: who changed what, for office, agents and affiliates alike, plus storefront orders (logged against the store), storefront publishes and detail changes, and a website going down or coming back. Filter by person, kind of actor or thing.
- **Times**: every time is stored as an exact moment (UTC, `timestamptz`; the migration `20261117000000_utc_timestamps` reads the older order times as UTC) and the dashboard shows each one in the viewer's own time zone. Grouping and filtering by day, month or year (the overview, charts, store performance, the date filters, the earnings export) cut the day at midnight in Lagos, since that is the business's day. CSV files print times in Lagos time.

## Local development

You need [Bun](https://bun.sh), Rust (1.88+) and Docker.

```bash
bun install
docker compose up -d db rest                      # Postgres :5433 (PostgREST :3001 is for older apps only)
./docker/apply-migrations.sh                      # the legacy tables
docker compose exec -T db psql -U postgres -d deacons < docker/seed-dev.sql   # optional sample data
docker compose up -d storage                      # RustFS standing in for the public S3 bucket (API :9100, console :9101)
docker compose up storage-init                    # creates the public-read bucket `deacons` (once); S3_* values: server/.env.example

cd server
cp .env.example .env                              # set JWT_SECRET (32+ characters)
cargo run -- migrate                              # the server's own tables
DEACONS_PASSWORD='choose-one' cargo run -- owner --email you@example.com --name "Your Name"
cargo run                                         # http://127.0.0.1:8090

cd ..
bun run dev                                       # the dashboard, http://localhost:3000
```

Each portal has its own sign-in page: `/login` (office), `/agent-login` (agents), `/affiliate-login` (affiliates). The dashboard calls `http://localhost:8090` in development; set `VITE_API_URL` at build time for other addresses. The server must list the dashboard's origin in `CORS_ORIGINS`.

### Demo data

To see every screen filled in, load the demo into the local database (it only talks to the `deacons-manager-db-1` container and **replaces** the orders, agents, affiliates and stock in it):

```bash
python3 server/scripts/seed_demo.py
VITE_DEMO=1 bun run dev        # the sign-in pages then list the demo accounts; click one to fill the form
```

The demo has eight agents with ledgers and a few open stock differences, ninety days of orders from the affiliate sites, nine affiliates with seven storefronts in every website status, page loads, uptime history and an activity log. Accounts (password `Demo1234!`): office `owner|manager|dispatcher|stock|accountant|viewer@demo.test`; agents `chidi|aisha|tunde@demo.test`; affiliates `nanya|winbest|momma@demo.test`. Pressing "Check all websites now" replaces the made-up website checks with real ones.

Checks:

```bash
bun run typecheck && bun run build                # the dashboard
cd server && cargo test                           # rules, permissions, parsers
python3 server/scripts/smoke.py                   # end to end against a running server
python3 server/scripts/smoke_payments.py          # money turned in, against a server wired to the Paystack stand-in
```

`smoke.py` expects the local owner `owner@local.test` with password `localtest123` and creates its own agent, affiliate and store.

`smoke_payments.py` needs a server started with `PAYSTACK_SECRET_KEY`, `PAYSTACK_PUBLIC_KEY` and `PAYSTACK_BASE_URL` pointing at `server/scripts/mock_paystack.py` (made-up keys; it never talks to Paystack), and an owner given by `SMOKE_OWNER` / `SMOKE_PASSWORD`. It creates its own agents and orders, so it can be repeated.

## Server commands

| Command | What it does |
|---|---|
| `prep50-books` | run the API (and the order pull when `SYNC_ENABLED=true`) |
| `prep50-books migrate` | apply the server's migrations (recorded in `server.migration`, safe to repeat) |
| `prep50-books owner --email … [--name …] [--generate] [--promote]` | create an owner; the password comes from `DEACONS_PASSWORD` (never an argument) or `--generate`; `--promote` makes an existing user an owner |
| `prep50-books reset-password --email … [--generate]` | set someone's office password and end their sessions |
| `prep50-books mark-paid (--all \| --before YYYY-MM-DD) [--agent …] [--yes]` | mark delivered orders as already turned in (see "Money agents turn in"); without `--yes` it only says what it would do |

Existing users are mapped on first migration: the old `admin` role becomes **Owner**, everyone else **Manager**.

## Money agents turn in

An agent who delivers an order owes the office what the customer paid, less the delivery pay they keep (`order amount − delivery pay`, never below zero). They turn it in from **Payments** in their portal: tick the delivered orders they are paying for and pay them together, in one online payment through Paystack. Every order carries its own payment status: **unpaid** (the start), **being paid** while an online payment is open, **paid** once its money is confirmed.

- **The server starts and confirms every payment.** It opens the payment with Paystack (the secret key never leaves it) and hands the browser only the code that opens that one checkout. Whether the money arrived is never taken from the browser: the server asks Paystack, on the `charge.success` webhook (checked against its HMAC-SHA512 signature) and again when the checkout closes. The amount and currency must match what was asked for, and a payment is applied once however many times it is confirmed.
- **Delivery pay must be set first.** What an agent keeps decides what they owe, so an order whose delivery pay the office hasn't set yet can't be paid for online (the agent sees "waiting for the office"; the office sees "pay not set"). The office can still record such a payment by hand.
- **A payment holds many orders** (`payments.remittance` and `payments.remittance_order`); the orders in an open payment can't be put in a second one. An unfinished payment can be continued or cancelled by the agent or the office; one left open is checked with Paystack after 30 minutes and let go if the money never came.
- **The office can record payments by hand** (**Payments → Record payments**): tick orders and mark them paid or unpaid, or update every order delivered in a date range (optionally one agent's), with a preview first. One payment is written per agent. Only payments recorded by hand can be undone; money that came through Paystack can't be marked unpaid here.
- **Catching up older orders:** `prep50-books mark-paid --before 2026-10-31 --yes` (or `--all`, optionally `--agent <id|email|phone|name>`) marks every unpaid delivered order as already turned in, one `backfill` payment per agent, each order dated when it was delivered so past months read as paid. Without `--yes` it only says what it would change.
- **Money screens:** **Payments → Money** (what agents owe, what came in and how, by month and by day, per agent), the Overview, the agent's profile and the agent portal. CSVs: `payments.csv` and `payment-orders.csv`, and payment columns on `orders.csv` and `agents.csv`. Access is its own area, `payments` (owner and manager: everything; accountant: everything; viewer: read).
- **Setting up Paystack:** put `PAYSTACK_SECRET_KEY` and `PAYSTACK_PUBLIC_KEY` in the server's environment, and in the Paystack dashboard (Settings → API Keys & Webhooks) set the webhook URL to `https://<your server>/public/paystack/webhook`. Without the secret key agents can't pay online (the office can still record payments). Paystack's fee is taken from what the office receives; the agent pays exactly what they owe.

## Deploying

1. Back up the database. Run the legacy migrations if the database is new (`./scripts/migrate.sh`).
2. Run `prep50-books migrate` **before** starting the new server (it adds tables and a password-hashing guard so passwords the server hashes aren't hashed twice, and the payments tables: every existing delivered order starts out **unpaid**, so run `prep50-books mark-paid` for the ones that were settled before this existed).
3. Set the server's environment (see `server/.env.example`): `DATABASE_URL`, `JWT_SECRET`, `CORS_ORIGINS` (the dashboard's address), `PUBLIC_API_URL` (where the server is reached from outside; storefronts send orders there), `SYNC_ENABLED=true`, the `S3_*` variables for publishing storefronts, and `PAYSTACK_SECRET_KEY` / `PAYSTACK_PUBLIC_KEY` for online payments (then set the webhook URL in Paystack, see above). Create an owner with the CLI.
4. **Allow browsers to read the bucket.** Affiliates' pages (on other domains) load their store data from the bucket, which the browser only allows if the bucket answers with CORS headers. Local RustFS gets this from `docker/init-bucket.sh`; a hosted bucket needs it applied once, with the keys for that bucket (DigitalOcean Spaces: Settings → CORS Configurations, origin `*`, methods `GET` and `HEAD`; or `AWS_ACCESS_KEY_ID=… AWS_SECRET_ACCESS_KEY=… aws s3api put-bucket-cors --bucket <bucket> --endpoint-url https://<region>.digitaloceanspaces.com --cors-configuration file://docker/bucket-cors.json`). Without it every store shows only its fallback "call or WhatsApp" line. Check with `curl -s -D - -o /dev/null -H "Origin: https://example.com" <bucket url>/<prefix>/sites/<slug>.json | grep -i access-control`: it must print `access-control-allow-origin`.
4. Set **Settings → Public API address** (or `PUBLIC_API_URL`) before the first publish, then **Storefronts → Publish all**.
5. Build the dashboard with `VITE_API_URL=https://your-server bun run build` and serve `dist/client` as a static site (it needs no server of its own). The detail pages (`/agents/<id>`, `/affiliates/<id>`, `/storefronts/<id>`) can't be prerendered for every id, so each is prerendered **once** as a placeholder (`/agents/_/`, …; `+onBeforePrerenderStart.ts`) and the host must serve that placeholder for every id; the page reads its real id from the address (`useRouteId`). A plain "fall back to `index.html`" is **not** enough: it would show the Overview page at a detail address. The rules, in the host's own syntax:

   ```
   # nginx
   location ~ ^/(agents|affiliates|storefronts)/[^/]+/index\.pageContext\.json$ { try_files /$1/_/index.pageContext.json =404; }
   location ~ ^/(agents|affiliates|storefronts)/[^/]+/?$ { try_files /$1/_/index.html =404; }

   # Caddy
   @detail path_regexp detail ^/(agents|affiliates|storefronts)/[^/]+/?$
   rewrite @detail /{re.detail.1}/_/index.html

   # Firebase Hosting (rewrites): { "source": "/agents/*/index.pageContext.json", "destination": "/agents/_/index.pageContext.json" },
   #                              { "source": "/agents/**", "destination": "/agents/_/index.html" }   (the same pair for affiliates and storefronts)
   ```
6. Put the server behind TLS (the proxy should pass `X-Forwarded-For`; sign-in and public-order rate limits use it).

Order pulling moves from the browser to the server, so turn off any other copy of the old dashboard that still polls, or orders are fetched twice (they are de-duplicated by source and order number, so the only cost is load).

## Layout

```
server/                   Rust server: src/{auth,modules,rules.rs,perms.rs}, migrations/, assets/ (storefront loader)
pages/                    Vike routes: (office)/…, agent/…, affiliate/…, login/
src/api/                  the one client for the server; session and guards
src/ui/                   shared components (kit, modal, confirm, toast, books, dialogs)
src/layouts/              office rail, portal shell
migrations/               the legacy tables (applied by docker/apply-migrations.sh or scripts/migrate.sh)
docker/                   local Postgres image, migration replay, seed
brand.md                  design system and the rules screens carry
```
