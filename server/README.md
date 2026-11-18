# Deacons server

Rust (Salvo, sqlx, Postgres). One API for three kinds of caller, each with its own sign-in and scope.

| Prefix | Who | Checked by |
|---|---|---|
| `/auth/*` | everyone: login (`portal`: office, agent, affiliate), refresh, logout, me, change password | rate limits, bcrypt |
| `/api/*` | office staff | the role's permissions, by path (`perms::area_of`) |
| `/agent/*` | delivery agents | their own agent id, taken from the session |
| `/affiliate/*` | affiliates | their own affiliate id and order sources |
| `/public/*` | storefront pages (any domain) | per-client rate limit; prices always from the database |

Answers are `{ "status": "success", "data": … }` or `{ "status": "failed", "error": { "name", "message" } }`; exports are CSV downloads.

## Sessions

An 8-hour access token (HS256) names a session; a 30-day opaque refresh token is stored hashed and rotated on use. Revoking a session (logout, password change, role change, disabling an account) ends it at once, because every request checks the session row.

## Permissions

`perms.rs` holds the areas and the path-to-area rule; a test checks every area has a route. `*` is owner. Granting `*` or `team.*`, making owners and resetting passwords are owner-only in the handlers. The last owner can't be removed or demoted.

## Migrations

`migrations/` are applied in order by `prep50-books migrate` (an advisory lock, one transaction each, recorded in `server.migration`):

1. `foundation`: the bcrypt guard on `auth.encrypt_password`, `rbac`, sessions, audit log, settings, order sources.
2. `stock_and_agents`: agent logins, the stock ledger and stocktakes, extra order columns.
3. `storefront`: products, themes, stores, domains, affiliate logins, markups, order metadata, snapshots.

## Accountability model (stock)

`stock.entry` is append-only; the sign of `qty` is fixed by `kind`; one live `delivered` line per order and book. `public.agents.books` (the old JSON) is rewritten from the ledger on every change, so older screens and reports still read the right numbers. Negative holdings are flagged, not blocked: a shortfall is something to see, not something that stops a delivery.

## Storefronts

`modules/storefront/publish.rs` builds one JSON snapshot per store (prices, theme, contact, states), hashes it, and writes it to the bucket only when it changed, together with `hosts.json` and the loader assets in `assets/`. A page on an affiliate's host loads `…/affiliates/v1/loader.js`, which reads those files directly from the bucket. Orders go to `POST /public/orders` and become ordinary rows in `public.orders` with `source` = the store's name, so confirming, assigning, delivery and earnings all work as for any other source.

## Themes

`affiliates.theme` holds a template (`html`), its `css` and a `font_url`. `modules/storefront/themes.rs` defines the template language (`{{value}}`, `{{#if v}}…{{else}}…{{/if}}`, `{{#each products}}…{{/each}}`, `{{order_form}}`, `data-p50-choose`), lists the placeholders (`GET /api/storefront/theme-reference`) and rejects, at save time, scripts, frames, forms, event handlers, code-running links, `@import`, unknown placeholders and unbalanced blocks. The built-in themes live in `themes/` and are added by `prep50-books migrate` when missing (never overwritten). The snapshot a store publishes carries `vars` (everything a theme can print, worked out once here) next to the theme, and `assets/store.js` draws it inside a shadow root, scrubbing the result again. A store's details (name, phone, WhatsApp number and message, email, address, tagline, about, links) are `affiliates.site` columns, saved by `storefront/profile.rs` for both the office and the affiliate. `/public/assets/*` serves the loader, script, style and the built-in pictures (the dashboard's previews use them; published stores read the bucket copies).

## Order sync

`modules/sync` pulls each active source in `server.order_source` (two parsers: `jamb_waec`, `product_table`) every `SYNC_INTERVAL_SECS`, inserting with `ON CONFLICT (source, id) DO NOTHING`. A source is retired by handing it over to a storefront (`replaced_by`): pulling stops, orders already in stay, and its name can never change because it is stamped on them.

## Website checks

`modules/health` visits every storefront address (`https://<host>`, also looking for the storefront loader in the page) and every order source's `site_url` each `HEALTH_INTERVAL_SECS` (default 900) when `SYNC_ENABLED=true`, keeping the latest result in `server.health` and a history in `server.health_log` (45 days) for uptime. A page load is counted when a storefront posts to `POST /public/hit` (a few per visitor per half hour). `classify()` turns an address's results into the status (tested). The same address can be both a store's domain and an order source, so checks are keyed by kind and address.

## Payments

Agents turn in the money for delivered orders (`modules/payments`). `payments.remittance` is one payment by one agent (online through Paystack, or recorded by the office, or a command-line backfill) and `payments.remittance_order` holds the many orders in it; `public.orders.payment_status` is `unpaid`, `processing` or `paid`. `settle` is the one place an online payment is confirmed: it asks Paystack (verify), checks amount and currency, and applies the payment and its orders in one transaction; the webhook, the agent's checkout callback, the office's "check with Paystack" and a background pass all call it, and it is idempotent. `gateway.rs` is the only code that talks to Paystack. `prep50-books mark-paid` backfills. Locally, `scripts/mock_paystack.py` stands in for Paystack.

## Building a release by hand

`scripts/build-release.sh` builds the linux/amd64 release binary in Docker (`Dockerfile.build`, the same Rust image as the deploy `Dockerfile`, 1.95 because the dependencies need it) and leaves it in `dist/release/` under the name `[[bin]]` has in `Cargo.toml` (`prep50-books`), with its `.sha256` and the `COMMIT` it was built from. It refuses to build with uncommitted changes (the binary has to match its commit), checks the checksum and that the binary really is x86-64 (an arm64 binary on an amd64 server fails with "Exec format error"), and prints how to put it on a server: keep the running binary as `<name>.previous`, copy the new one in, run `<name> migrate`, restart. The migrations, storefront loader and built-in themes are compiled into the binary, so nothing else needs copying. On an Apple Silicon Mac the amd64 compile runs under emulation and is slow the first time. `PLATFORM=linux/arm64` builds natively into `dist/release-arm64/` (to try the script; never the server's binary); `ALLOW_DIRTY=1` skips the clean-tree check.

## Tests

`cargo test` covers the rules, permissions, phone handling, webhook signatures and the source parsers. `scripts/smoke_payments.py` runs the whole turn-in flow against the Paystack stand-in. `scripts/smoke.py` exercises the API end to end (roles, agent and affiliate scoping, stock ledger and stocktakes, delivery, storefront orders and publishing, exports, sessions) against a running server.
