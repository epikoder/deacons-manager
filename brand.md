# Deacons back office: brand and design system

Source of truth for how the dashboard looks, reads and behaves. The code follows this file; a screen that disagrees with it is a bug in the screen.

The look is the Deacons Publishers brand, the same one the public site uses (`prep50.ng/brand.md`): one orange, a warm off-white page, ink text and a warm hairline. **Light mode only.**

## Overview

The dashboard is the working tool of Deacons Publishers' book distribution: the **office** confirms orders, hands them to delivery **agents**, watches stock, money and the affiliates' websites; **agents** and **affiliates** sign in to their own portals in the same app. It is a static React app (Vike, Tailwind CSS 4, daisyUI 5) with no backend of its own: everything goes through the Deacons server (`server/`), which checks every request against who is signed in.

Principles:

1. **Needs attention first, then totals, then history.** The overview opens with a warm panel, "Waiting on you"; the coloured tiles beside it are the totals; charts and tables follow.
2. **Accountability is visible.** Stock is a ledger that is never edited, only voided with a reason; every change is in the activity log; every download is logged.
3. **Every kind of thing has a colour _and_ a shape**, so nothing depends on colour alone.
4. **What a person can't do is not shown.** Nav, buttons and pages follow the role; the server enforces it regardless.
5. **Phones first for agents.** One hand, big cards, big buttons, tabs along the bottom.
6. Motion is for arrival, never decoration, and stops with `prefers-reduced-motion`.

## Three portals, three sign-in pages

| Portal    | Who                                     | Sign in           | Home         | Shell                                    |
| --------- | --------------------------------------- | ----------------- | ------------ | ---------------------------------------- |
| Office    | Staff, by role                          | `/login`          | `/`          | Paper rail (240px) + top bar; drawer under 1024px |
| Agent     | People who distribute the books         | `/agent-login`    | `/agent`     | Top bar; tabs along the bottom on phones |
| Affiliate | Resellers: orders, earnings, their store | `/affiliate-login` | `/affiliate` | Top bar; tabs along the bottom on phones |

Each sign-in page is one centred card with the logo, its own title and one line of copy, email and password, and a single solid button. They are separate pages with separate wording ("Deacons back office", "Agent portal", "Affiliate dashboard"). Someone signed in to one portal who opens another's page is sent to their own home; signing out returns to that portal's own sign-in. Built with `VITE_DEMO=1`, each page also lists the seeded demo accounts (see the README).

## Colour

All tokens live in `pages/tailwind.css` as the daisyUI theme `deacons`. No new hex outside that file.

| Token                    | Value     | Use                                                                 |
| ------------------------ | --------- | ------------------------------------------------------------------- |
| `--brand` / `primary`    | `#CC6600` | Solid buttons, active icons, links' underline accent, focus ring    |
| `--brand-dark`           | `#A85200` | Button hover, text on a tint, link text                             |
| `--brand-tint` / `accent`| `#FFF4E8` | Pills, the hero panel, active portal tab                            |
| `--ink` / `base-content` | `#171719` | Headings and body text                                              |
| `--ink-soft`             | `#5C5F66` | Supporting copy, labels, table headers                              |
| `--paper` / `base-200`   | `#FAF9F6` | Page background, input fill. Never pure white for the page          |
| `--card` / `base-100`    | `#FFFFFF` | Cards, top bar, modals                                              |
| `--line` / `base-300`    | `#E8E6E1` | Every border and divider                                            |
| success                  | `#1C7A3C` | Delivered, up, active                                               |
| error                    | `#C0392B` | Failed, down, shortfalls, destructive                               |
| warning                  | `#E0A030` | Pending, slow, needs review                                         |

Category colours, each with a shape and a `tone-N` tile class (white text on all of them):

| Var       | Colour           | Shape            | Used for                          |
| --------- | ---------------- | ---------------- | --------------------------------- |
| `--cat-1` | `#CC6600` orange | square `sh-sq`   | Orders, volume, page loads        |
| `--cat-2` | `#171719` ink    | circle `sh-ci`   | What affiliates are owed, delivery pay |
| `--cat-3` | `#1C7A3C` green  | diamond `sh-di`  | Delivered, live, healthy          |
| `--cat-4` | `#5C5F66` grey   | card `sh-cd`     | Quiet and secondary figures       |
| `--cat-5` | `#A85200` dark orange | triangle `sh-tr` | Money, work waiting          |

Status chips get a shape from CSS (dot, ring, square, diamond); opt out with `no-shape` for plain labels. A resting card has **no shadow**: the border defines it. Shadow means floating (menus, dialogs, toasts).

Semantic colour appears on the icon and the text, never as a filled banner; a toast stays white with a coloured left edge.

## Type

- **Inter** (variable, self-hosted through `@fontsource-variable/inter`) everywhere. Display (`.disp`): Inter 750 with tight tracking for headlines and every number that matters. `font-mono` for ids, passwords and snippets.
- **Never uppercase.** No `text-transform: uppercase`, no all-caps copy. Title case or sentence case; emphasis comes from weight and colour.
- Body 14px in the office. Table headers are 12.5px, 600, `--ink-soft`. Tables become one card per row under 640px (cells carry `data-label`; `data-primary`, `data-actions`, `data-full` shape the card).

| Role                | Classes                                  |
| ------------------- | ---------------------------------------- |
| Page title          | `disp text-3xl sm:text-4xl leading-none` |
| Card title          | `disp text-xl`                           |
| Big number          | `disp text-5xl` to `text-7xl`            |
| Section description | `text-sm text-base-content/60`           |
| Field label         | `text-sm font-medium`                    |

## Shape

Pills for anything you click that holds a word (buttons, tabs, badges). Cards and panels 22px; modals 22px; small panels 14px; inputs are pills at the small size and 14px for text areas. The bigger the surface, the rounder the corner.

## Components (`src/ui`)

| Need                    | Use                                                                                          |
| ----------------------- | -------------------------------------------------------------------------------------------- |
| Page header, card, tile | `PageHeader`, `Card`, `Tile` in `kit.tsx`. One hero panel per page.                           |
| Table states            | `TableState` (skeleton, error with Retry, empty). Never a blank table.                        |
| Status                  | `Status` (shape + label); `HealthBadge` for a website's state.                                |
| Confirm / destructive   | `confirmAction({ title, message, confirmText, destructive, reason })`.                        |
| Toast                   | `toast.success/error/info`, `fail(e)` for a caught error.                                     |
| Dialog                  | `Modal`. Dialogs, not side panes, for creating and editing.                                   |
| Data                    | `useQuery` (keeps the last answer while refreshing), `useDebounced`.                          |
| Server                  | `src/api/client.ts` only: `get/post/put/patch/del`, `download` for CSV.                        |
| Gating                  | `useCan()(area, write?)`; the server is still the authority.                                  |

Buttons: `btn btn-sm`; one `btn btn-primary` per area; the others are white with a `#DCDFE4` border that darkens to ink on hover; cancel is `btn-ghost`; destructive is `btn-error`, or `btn-ghost text-error` in a row. Inputs sit on a paper fill with a `#E0DDD7` border and a 3px brand-tinted glow on focus. Icons are inline outline SVG in `icons.tsx`. The logo (`assets/logo.png`) is always shown as it is, never recoloured.

## Themes (the affiliates' storefront pages)

The storefront pages are not styled by this file: each is drawn by a **theme**, a complete design (HTML template + CSS + font) kept in Storefronts → Themes. The default, "Prep50 sales page", comes from `deacons-resource-manager` (red Materialize look, long sales letter, book covers); "Simple store" is a starting point. A theme prints a store's details through placeholders (`{{phone}}`, `{{whatsapp_link}}`, `{{facebook}}`, `{{price_jamb}}`…) and may not contain scripts, frames or forms. Dashboard screens show themes only as live previews (`ThemeFrame`), never restyled.

## Permissions

`area.read`, `area.write` (implies read), `area.*` or `*`. Areas: `dashboard`, `orders`, `agents`, `stock`, `affiliates`, `storefronts`, `exports`, `settings`, `audit`, `team`. Roles: Owner, Manager, Dispatcher, Stock keeper, Accountant, Viewer, plus any the owner adds. Only an owner can make owners, grant `*` or `team.*`, and reset another person's password; the last owner can't be removed. Changing a role signs the people in it out, so it applies at once. A restricted page shows "Your role can't open this page" naming the permission it needs. Agents and affiliates are not roles: each sees only their own orders, stock or store.

## Rules the screens carry

- **Stock is a ledger.** `opening`, `issued`, `returned`, `delivered`, `direct_sale`, `adjustment`. Nothing is edited or deleted; a mistake is voided with a reason and stays visible.
- **Delivery moves stock.** An order can be marked delivered only when it is with an agent and its books are listed; the books leave that agent's stock in the same step. Reopening puts them back.
- **Agents count blind.** A stocktake shows no starting numbers; a difference from the ledger goes to the office to accept (the ledger is corrected) or dismiss (with a reason).
- **Money.** An affiliate's earning is what the customer paid, less the books, the office's cut and the delivery pay, never below zero. The office's cut is on the default price only; a markup is the affiliate's.
- **Websites.** The server visits every affiliate address every 15 minutes and records answer, speed and whether the storefront snippet is on the page; storefront pages count their own loads. Statuses: Live, Slow (over 3 s), Storefront missing, Partly down, Down, Not checked yet, No address, Switched off.
- **Exports** are CSV with a byte-order mark (Excel-ready), formula-looking cells neutralised, and each download in the activity log.

## Voice and copy

- Sentence case. Buttons are verbs: Save, Publish, Record, Reset, Cancel.
- Plain and operational; explain consequences: "They are signed out and can't sign back in."
- Confirm titles are questions naming the subject: "Remove Ada Lovelace?". The message states the effect.
- Success toasts are past-tense facts: "Order delivered", "Ledger corrected". Errors pass the server's message through.
- Empty states say what is absent: "No orders match".
- Typographic quotes, the ellipsis character in placeholders, `·` as an inline separator. Money as ₦ with thousands separators; dates in Lagos time.
- A password is shown once, in a dialog, with "share these now".

## Do / Don't

- Do use daisyUI semantic classes and tokens; don't write hex, `bg-black` or `text-white` in components.
- Do give every category a colour and a shape.
- Do route every irreversible or access-changing click through `confirmAction`; never `window.confirm`.
- Do show skeletons while loading, and an empty and an error state with Retry on every list.
- Don't uppercase, don't add a dark mode, don't put shadows on resting cards.
- Don't call the server from a page directly; go through `src/api/client.ts`.
- Don't build `?id=` links; detail pages take their id from the path (`/agents/<id>`).
- Indent with tabs.
