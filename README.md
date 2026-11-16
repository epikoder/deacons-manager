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
- **Two ways to show a store**: each address is either a **snippet** (the affiliate pastes a few lines into a page on their own hosting, as before; every existing address works this way) or **domain only** (the affiliate points a CNAME, or an A record for a bare domain, at the connection address set in Settings, and the system serves the store page itself, with the store's name and tagline for search and sharing; nothing to paste or upload). Switch an address between the two at any time under Storefronts → the store → Addresses, which shows the DNS records to add and whether the domain already points here. HTTPS for these domains comes from the edge proxy (`docker compose --profile edge up -d edge`, `docker/Caddyfile`): it gets a certificate the first time a domain is visited, but only after asking `/public/domain-check`, so only registered domains ever get one. Point the proxy's public IP and name at Settings → Connection IP / Connection address.
- **Roles and permissions**: Owner, Manager, Dispatcher, Stock keeper, Accountant, Viewer, and any role the owner adds. Permissions are `area.read`, `area.write`, `area.*` or `*` over ten areas.
- **Exports**: orders, agents, the stock ledger, stock differences, affiliates and earnings as CSV. Each download is in the activity log.
- **Themes**: a theme is a complete page design (an HTML template, its CSS and a font), not a colour set. It prints each store's own details through placeholders such as `{{phone}}`, `{{whatsapp_link}}`, `{{facebook}}`, `{{price_jamb}}` and loops over the bundles with `{{#each products}}`; `{{order_form}}` places the built-in order form. The page is drawn inside a shadow root so it can't clash with the affiliate's site, and templates can't contain scripts, frames or forms. The default theme, "Prep50 sales page", is the current Prep50 landing page from `deacons-resource-manager` (the swarm design: story, how topic-by-topic practice works, book covers, sample pages, results, pricing, FAQ, order form); "Prep50 classic" keeps the older red sales letter,. A theme can also have a thank-you page (its own HTML and CSS, with `{{order_ref}}`, `{{order_first_name}}`, `{{order_product}}`, `{{order_amount_text}}` and `{{order_phone}}`) that replaces the store once an order goes through; `data-p50-back` on a link returns to the store. A store's "Store details" form shows only the fields its chosen theme prints (the rest are under "Other details"), and warns when a field the theme always prints is empty. Save and Publish buttons stay disabled until something has changed. Storefronts → Themes has an editor with Edit and Preview tabs (double-click in the template for placeholders, common blocks and the theme's own files) and an **Import theme** button: a `.zip` (or one `.html` page) with `index.html`, `style.css`, optional `thanks.html`, `theme.json` and pictures/fonts/PDFs is read into the editor, links to its files become `{{theme_url}}path`, `html`/`body` selectors become the theme's wrapper, scripts and forms are dropped, and nothing is saved until Save is pressed; the files are stored with the theme and published to the bucket; every store (and each affiliate, from their own dashboard) sets its name, phone, WhatsApp number and message, email, address, tagline, about text and social links under "Store details", and picks a theme from a gallery drawn with their own details.
- **Order sources and storefronts**: the older websites the server pulls orders from are replaced by storefronts over time. Everything lives in the same `public.orders` table, under the source's name and tied to the affiliate through their source list, so history carries over. A source's name can't change (it is stamped on its orders); instead a source is "handed over" to a storefront, which stops the pulling and keeps every order.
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
```

`smoke.py` expects the local owner `owner@local.test` with password `localtest123` and creates its own agent, affiliate and store.

## Server commands

| Command | What it does |
|---|---|
| `deacons-server` | run the API (and the order pull when `SYNC_ENABLED=true`) |
| `deacons-server migrate` | apply the server's migrations (recorded in `server.migration`, safe to repeat) |
| `deacons-server owner --email … [--name …] [--generate] [--promote]` | create an owner; the password comes from `DEACONS_PASSWORD` (never an argument) or `--generate`; `--promote` makes an existing user an owner |
| `deacons-server reset-password --email … [--generate]` | set someone's office password and end their sessions |

Existing users are mapped on first migration: the old `admin` role becomes **Owner**, everyone else **Manager**.

## Deploying

1. Back up the database. Run the legacy migrations if the database is new (`./scripts/migrate.sh`).
2. Run `deacons-server migrate` **before** starting the new server (it adds tables and a password-hashing guard so passwords the server hashes aren't hashed twice).
3. Set the server's environment (see `server/.env.example`): `DATABASE_URL`, `JWT_SECRET`, `CORS_ORIGINS` (the dashboard's address), `PUBLIC_API_URL` (where the server is reached from outside; storefronts send orders there), `SYNC_ENABLED=true`, and the `S3_*` variables for publishing storefronts. Create an owner with the CLI.
4. Set **Settings → Public API address** (or `PUBLIC_API_URL`) before the first publish, then **Storefronts → Publish all**.
5. Build the dashboard with `VITE_API_URL=https://your-server bun run build` and serve `dist/client`. Detail pages (`/agents/<id>`) are client routes, so the host must fall back to `index.html` for unknown paths.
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
