#!/usr/bin/env python3
"""Fills the LOCAL development database with a believable demo, so every screen has something to show:
office people in every role, agents with stock history and open differences, ninety days of orders from
the affiliate sites, affiliates with storefronts in every status (live, slow, partly down, down, not
checked, switched off, no address), page loads, uptime history and an activity log.

    python3 server/scripts/seed_demo.py            # replaces the demo data
    VITE_DEMO=1 bun run dev                        # shows the demo logins on the sign-in pages

It only ever talks to the Docker container `deacons-manager-db-1` (the local dev database) and DELETES the
orders, agents, affiliates and stock that are in it. Everything it creates uses the password Demo1234!.
"""
import random, subprocess, sys, uuid, json, urllib.request
from datetime import datetime, timedelta, timezone

import os
CONTAINER = "deacons-manager-db-1"
DB = os.environ.get("DEMO_DB", "deacons")  # the database inside the container
API = os.environ.get("DEMO_API", "http://127.0.0.1:8090")
PASSWORD = "Demo1234!"
rng = random.Random(7)
NOW = datetime.now(timezone.utc).replace(tzinfo=None)  # every time is UTC; the columns are timestamptz


def ts(d: datetime) -> str:
    return d.strftime("%Y-%m-%d %H:%M:%S")


def q(s) -> str:
    return "NULL" if s is None else "'" + str(s).replace("'", "''") + "'"


def uid() -> str:
    return str(uuid.UUID(int=rng.getrandbits(128), version=4))


def ago(days=0, hours=0, minutes=0):
    return NOW - timedelta(days=days, hours=hours, minutes=minutes)


JAMB = {
    "Science": ["English UTME", "Mathematics UTME", "Physics UTME", "Chemistry UTME"],
    "Art": ["English UTME", "Literature UTME", "Government UTME", "CRS UTME"],
    "Commercial": ["English UTME", "Mathematics UTME", "Commerce UTME", "Economics UTME"],
}
WAEC = {
    "Science": ["English SSCE", "Mathematics SSCE", "Physics SSCE", "Chemistry SSCE", "Biology SSCE", "Agriculture", "Civic Education and Trade subjects"],
    "Art": ["English SSCE", "Mathematics SSCE", "Literature SSCE", "Government SSCE", "CRS SSCE", "Economics SSCE", "Civic Education and Trade subjects"],
    "Commercial": ["English SSCE", "Mathematics SSCE", "Commerce SSCE", "Economics SSCE", "Financial Accounting", "Government SSCE", "Civic Education and Trade subjects"],
}
PRICE = {"jamb": 15000, "waec": 20000, "both": 30000}


def bundle():
    exam = rng.choices(["jamb", "waec", "both"], [5, 3, 2])[0]
    track = rng.choice(["Science", "Art", "Commercial"])
    if exam == "jamb":
        return exam, f"Jamb {track}", JAMB[track]
    if exam == "waec":
        return exam, f"Waec {track}", WAEC[track]
    return exam, f"Jamb & Waec {track}", JAMB[track] + WAEC[track]


FIRST = ["Adaeze", "Chinedu", "Ifeoma", "Emeka", "Ngozi", "Obinna", "Amaka", "Tochukwu", "Zainab", "Musa", "Halima", "Yusuf", "Bukola", "Segun", "Folake", "Tunde", "Blessing", "Godwin", "Eno", "Ime", "Chiamaka", "Uche", "Kelechi", "Nneka", "Sadiq", "Hauwa", "Damilola", "Kemi", "Peter", "Grace"]
LAST = ["Okafor", "Eze", "Nwosu", "Okeke", "Bello", "Ibrahim", "Abubakar", "Adeyemi", "Ojo", "Balogun", "Udoh", "Etim", "Nnamdi", "Obi", "Mohammed", "Lawal", "Ogunleye", "Eyo", "Okonkwo", "Anyanwu"]
STREETS = ["Market Road", "Church Street", "Ring Road", "Station Road", "Unity Avenue", "School Lane", "Independence Way", "Palm Close", "Airport Road", "Old Market Road"]
STATES_BY_AGENT = {"Anambra": ["Anambra", "Imo", "Abia", "Ebonyi", "Delta", "Edo"], "Kano": ["Kano", "Katsina", "Jigawa", "Bauchi", "Gombe"], "Lagos": ["Lagos", "Ogun", "Ondo", "Ekiti"], "Enugu": ["Enugu", "Benue", "Kogi"], "Kaduna": ["Kaduna", "FCT", "Niger", "Plateau", "Nasarawa"], "Akwa Ibom": ["Akwa Ibom", "Cross River", "Bayelsa"], "Oyo": ["Oyo", "Osun", "Kwara"], "Rivers": ["Rivers", "Bayelsa", "Delta"]}

AGENTS = [  # name, phone, state, email, login
    ("Chidi Okafor", "08031200101", "Anambra", "chidi@demo.test", True),
    ("Aisha Bello", "08031200102", "Kano", "aisha@demo.test", True),
    ("Tunde Adeyemi", "08031200103", "Lagos", "tunde@demo.test", True),
    ("Ngozi Eze", "08031200104", "Enugu", "ngozi@demo.test", False),
    ("Ibrahim Musa", "08031200105", "Kaduna", "ibrahim@demo.test", False),
    ("Blessing Udoh", "08031200106", "Akwa Ibom", "blessing@demo.test", False),
    ("Femi Ojo", "08031200107", "Oyo", "femi@demo.test", False),
    ("Grace Nwosu", "08031200108", "Rivers", "grace@demo.test", False),
]
agent_ids = {a[2]: uid() for a in AGENTS}

AFFILIATES = [  # name, phone, email, sources, slug, domains, login email, markups(jamb,waec,both), status
    ("Nanya Love Books", "08055501001", "nanya@demo.test", ["Nanyalove", "nanyastore"], "nanyastore", ["nanyalove.com.ng"], "nanya@demo.test", (2500, 3000, 5000), "active"),
    ("Winbest International", "08055501002", "winbest@demo.test", ["Winbest", "winbestbooks"], "winbestbooks", ["winbestinternational.com.ng"], "winbest@demo.test", (1500, 1500, 1500), "active"),
    ("Mommacare Store", "08055501003", "momma@demo.test", ["Mommacare", "mommacarebooks"], "mommacarebooks", ["mommacare.com.ng", "shop.mommacare.com.ng"], "momma@demo.test", (2000, 2000, 3000), "active"),
    ("Arinze Books", "08055501004", "arinze@demo.test", ["Arinze", "arinzeprep"], "arinzeprep", ["arinze.prep50.com.ng"], None, (1000, 1000, 2000), "active"),
    ("Nnacho Learning", "08055501005", "nnacho@demo.test", ["Nnacho", "nnachostore"], "nnachostore", ["nnacho.prep50.com.ng"], None, (0, 0, 0), "disabled"),
    ("Emeka Exam Hub", "08055501006", "emeka@demo.test", ["Emeka", "emekabooks"], "emekabooks", ["emekabooks.com.ng"], None, (3000, 3500, 6000), "active"),
    ("Ella Prep Corner", "08055501007", "ella@demo.test", ["Ella", "ellastore"], "ellastore", [], None, (0, 0, 0), "active"),
    ("Prep50 Book Hub", "08055501008", "hub@demo.test", ["Prep50Book", "Prep50BookList", "Prep50BookSales"], None, [], None, None, "active"),
    ("Nkemobi Resources", "08055501009", "nkemobi@demo.test", ["Nkemobi", "utme2026topcandidate"], None, [], None, None, "active"),
]
aff_ids = {a[0]: uid() for a in AFFILIATES}

# what each store prints through its theme (placeholders such as {{phone}} and {{facebook}})
PROFILES = {
    "nanyastore": {"display": "Nanya Love Books", "tagline": "Prep50 books, delivered to your door", "phone": "08055501001", "wa": "08055501011", "email": "hello@nanyalove.com.ng", "address": "14 Ogui Road, Enugu",
                   "about": "We have helped students across the South East prepare with Prep50 past questions since 2022.", "links": {"facebook": "https://facebook.com/nanyalove", "instagram": "https://instagram.com/nanyalove", "tiktok": "https://tiktok.com/@nanyalove"}},
    "winbestbooks": {"tagline": "Your JAMB and WAEC partner", "phone": "08055501002", "email": "sales@winbestinternational.com.ng", "address": "Plot 7, Zik Avenue, Awka", "links": {"facebook": "https://facebook.com/winbest", "youtube": "https://youtube.com/@winbest"}},
    "mommacarebooks": {"display": "Mommacare Books", "tagline": "Books for every child", "phone": "08055501003", "msg": "Hello Mommacare, I want to order Prep50 books.", "links": {"instagram": "https://instagram.com/mommacare", "website": "https://mommacare.com.ng"}},
    "arinzeprep": {"phone": "08055501004"},
    "emekabooks": {"display": "Emeka Exam Hub", "tagline": "Pass first time", "phone": "08055501006", "links": {"telegram": "https://t.me/emekaexamhub"}},
}

# how each store's website is doing: ok, latency, stub found, uptime (probability a check passes)
SITE_HEALTH = {
    "nanyalove.com.ng": (True, 410, True, 0.997),
    "winbestinternational.com.ng": (True, 4200, True, 0.97),
    "mommacare.com.ng": (True, 640, False, 0.995),
    "shop.mommacare.com.ng": (False, None, None, 0.62),
    "emekabooks.com.ng": (False, None, None, 0.35),
    "nnacho.prep50.com.ng": (True, 520, True, 0.99),
    # arinze.prep50.com.ng: never checked yet
}

sql = []
w = sql.append
w("BEGIN;")
w("TRUNCATE stock.entry, stock.count, stock.agent_account, affiliates.order_meta, affiliates.site_day, server.health, server.health_log, server.audit, server.session RESTART IDENTITY;")
w("DELETE FROM payments.remittance; DELETE FROM public.orders; DELETE FROM public.agents; DELETE FROM public.affiliates;")
w("DELETE FROM auth.users WHERE email LIKE '%@demo.test';")

# ── office people ───────────────────────────────────────────────────────────
for email, name, role in [("owner@demo.test", "Ada Obi", "owner"), ("manager@demo.test", "Mike Lawal", "manager"), ("dispatcher@demo.test", "Dara Ojo", "dispatcher"), ("stock@demo.test", "Sola Eze", "stock_keeper"), ("accountant@demo.test", "Amina Yusuf", "accountant"), ("viewer@demo.test", "Vera Nnamdi", "viewer")]:
    fn, ln = name.split(" ")
    legacy = "admin" if role == "owner" else "authenticated"
    w(f"WITH u AS (INSERT INTO auth.users (email, password, role, user_raw_meta_data) VALUES ({q(email)}, crypt({q(PASSWORD)}, gen_salt('bf', 10)), '{legacy}', jsonb_build_object('fname', {q(fn)}, 'lname', {q(ln)})) RETURNING id) "
      f"INSERT INTO rbac.member (user_id, role_id, assigned_by) SELECT u.id, r.id, 'demo' FROM u, rbac.role r WHERE r.name = {q(role)};")

# ── settings ────────────────────────────────────────────────────────────────
w("INSERT INTO server.setting (key, value) VALUES ('whatsapp_group_link', '\"https://chat.whatsapp.com/DeaconsDemoGroup\"'), ('api_url', '\"http://localhost:8090\"') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value;")

# ── agents ──────────────────────────────────────────────────────────────────
for name, phone, state, email, login in AGENTS:
    w(f"INSERT INTO public.agents (id, fullname, phone, email, state, created_at) VALUES ({q(agent_ids[state])}, {q(name)}, {q(phone)}, {q(email)}, {q(state)}, {q(ts(ago(120)))});")
    if login:
        w(f"INSERT INTO stock.agent_account (agent_id, email, password_hash, last_login_at) VALUES ({q(agent_ids[state])}, {q(email)}, crypt({q(PASSWORD)}, gen_salt('bf', 10)), now() - interval '{rng.randint(1, 40)} minutes');")

# ── affiliates, storefronts ─────────────────────────────────────────────────
for name, phone, email, sources, slug, domains, login, markups, status in AFFILIATES:
    aid = aff_ids[name]
    w(f"INSERT INTO public.affiliates (id, fullname, phone, email, source_list, created_at) VALUES ({q(aid)}, {q(name)}, {q(phone)}, {q(email)}, ARRAY[{','.join(q(s) for s in sources)}]::text[], {q(ts(ago(110)))});")
    if login:
        w(f"INSERT INTO affiliates.account (affiliate_id, email, full_name, password_hash, last_login_at) VALUES ({q(aid)}, {q(login)}, {q(name)}, crypt({q(PASSWORD)}, gen_salt('bf', 10)), now() - interval '{rng.randint(1, 300)} minutes');")
    if slug:
        theme = "prep50-sales" if slug in ("emekabooks", "winbestbooks") else "prep50"
        prof = PROFILES.get(slug, {})
        w(f"INSERT INTO affiliates.site (affiliate_id, slug, status, whatsapp_phone, theme_id, pixel_id, display_name, phone, whatsapp_message, email, address, tagline, about, links) VALUES ({q(aid)}, {q(slug)}, {q(status)}, {q(prof.get('wa', ''))}, (SELECT id FROM affiliates.theme WHERE key = {q(theme)}), '', {q(prof.get('display', ''))}, {q(prof.get('phone', ''))}, {q(prof.get('msg', ''))}, {q(prof.get('email', ''))}, {q(prof.get('address', ''))}, {q(prof.get('tagline', ''))}, {q(prof.get('about', ''))}, {q(json.dumps(prof.get('links', {})))}::jsonb);")
        for d in domains:
            w(f"INSERT INTO affiliates.domain (host, affiliate_id) VALUES ({q(d)}, {q(aid)});")
        for code, m in zip(["jamb", "waec", "both"], markups or (0, 0, 0)):
            if m:
                w(f"INSERT INTO affiliates.price (affiliate_id, product_id, markup) SELECT {q(aid)}, id, {m} FROM affiliates.product WHERE code = {q(code)};")

# ── ledger bookkeeping ──────────────────────────────────────────────────────
ledger = []  # (agent_state, kind, subject, qty, order_id, amount, party, note, actor, created)
hold = {s: {} for s in agent_ids}


def entry(state, kind, subject, qty, when, order_id=None, amount=None, party="", note="", actor=("office", "Dara Ojo")):
    ledger.append((state, kind, subject, qty, order_id, amount, party, note, actor, when))
    hold[state][subject] = hold[state].get(subject, 0) + qty


ALL_SUBJECTS = sorted({s for t in list(JAMB.values()) + list(WAEC.values()) for s in t})
for state in agent_ids:
    stingy = state == "Oyo"  # Femi is under-issued, so his stock shows negative
    for s in ALL_SUBJECTS:
        entry(state, "issued", s, 3 if stingy else 18, ago(88, rng.randint(0, 6)), note="Opening distribution")
    if not stingy:
        for s in ALL_SUBJECTS:
            entry(state, "issued", s, rng.choice([4, 6, 8]), ago(46, rng.randint(0, 6)), note="Top-up")

# ── orders ──────────────────────────────────────────────────────────────────
ORDERS = []  # (sql)
DELIVERED = []  # (order id, agent state, delivered at, amount, delivery pay)
SOURCES = {}  # source -> weight
for a in AFFILIATES:
    for s in a[3]:
        SOURCES[s] = {"Prep50Book": 14, "Prep50BookList": 6, "Prep50BookSales": 6, "Nanyalove": 10, "nanyastore": 22, "Winbest": 9, "winbestbooks": 14, "Mommacare": 7, "mommacarebooks": 12, "Arinze": 8, "arinzeprep": 6, "Nnacho": 5, "nnachostore": 4, "Emeka": 6, "emekabooks": 9, "Ella": 5, "ellastore": 0, "Nkemobi": 5, "utme2026topcandidate": 7}.get(s, 4)
store_slugs = {a[4]: a for a in AFFILIATES if a[4]}
order_no = {s: rng.randint(100, 900) for s in SOURCES}
store_orders = {s: 0 for s in store_slugs}
meta = []
failed_reasons = ["Customer phone was off for two days", "Wrong address given, nobody could direct me", "Customer said they had already bought elsewhere", "Customer refused to pay on delivery", "Road closed, will retry if reopened"]
agent_notes = ["Customer asked me to come after 4pm", "Left a message with the neighbour", "Will call before I arrive", None, None, None]

for i in range(170):
    source = rng.choices(list(SOURCES), list(SOURCES.values()))[0]
    if SOURCES[source] == 0:
        continue
    age_days = int(rng.triangular(0, 90, 6))
    created = ago(age_days, rng.randint(0, 23), rng.randint(0, 59))
    exam, item, subjects = bundle()
    agent_state = rng.choice(list(agent_ids))
    state = rng.choice(STATES_BY_AGENT[agent_state])
    base = PRICE[exam]
    amount = base
    if source in store_slugs:
        mk = store_slugs[source][7]
        amount = base + (mk[["jamb", "waec", "both"].index(exam)] if mk else 0)
    order_no[source] += rng.randint(1, 4)
    oid = uid()
    number = str(order_no[source])
    if source in store_slugs:
        number = f"AF{created.strftime('%y%m')}-{''.join(rng.choice('ABCDEFGHJKLMNPQRSTUVWXYZ23456789') for _ in range(4))}"
        store_orders[source] += 1
    name = f"{rng.choice(FIRST)} {rng.choice(LAST)}"
    phone = "0" + rng.choice(["803", "805", "806", "810", "813", "816", "703", "706", "808", "909"]) + "".join(str(rng.randint(0, 9)) for _ in range(7))
    address = f"{rng.randint(1, 80)} {rng.choice(STREETS)}, {state}"
    email = f"{name.split()[0].lower()}{rng.randint(1, 99)}@mail.test" if rng.random() < 0.5 else ""
    books = {s: 1 for s in subjects}
    office = round(base * 0.1)

    # where is it in its life?
    r = rng.random()
    if age_days > 14:
        status = "delivered" if r < 0.74 else "failed" if r < 0.86 else "pending" if r < 0.94 else "archived"
    elif age_days > 3:
        status = "delivered" if r < 0.38 else "pending" if r < 0.68 else "confirmed" if r < 0.84 else "new"
    else:
        status = "new" if r < 0.4 else "confirmed" if r < 0.65 else "pending"
    confirmed = assigned = delivered = archived = None
    agent = None
    delivery_status = "pending"
    cost = None
    failed_reason = None
    if status in ("confirmed", "pending", "delivered", "failed", "archived"):
        confirmed = created + timedelta(hours=rng.randint(1, 20))
    if status in ("pending", "delivered", "failed"):
        agent = agent_ids[agent_state]
        assigned = confirmed + timedelta(hours=rng.randint(1, 30))
    if status == "delivered":
        delivery_status = "delivered"
        delivered = min(NOW - timedelta(hours=2), assigned + timedelta(days=rng.randint(1, 4), hours=rng.randint(0, 8)))
        cost = rng.choice([1500, 1800, 2000, 2500, 3000, 3500])
    if status == "failed":
        delivery_status = "failed"
        failed_reason = rng.choice(failed_reasons)
    if status == "archived":
        archived = confirmed + timedelta(days=1)
    note = rng.choice(agent_notes) if agent else None
    cols = "_id, agent_id, id, source, email, fullname, phone, item, order_amount, address, state, delivery_status, delivery_cost, office_charge, books, assigned_on, confirmed_on, delivered_on, created_at, archived_on, failed_reason, agent_note"
    vals = [q(oid), q(agent), q(number), q(source), q(email), q(name), q(phone), q(item), amount, q(address), q(state), q(delivery_status), cost if cost is not None else "NULL", office,
            q(json.dumps(books)) + "::json", q(ts(assigned)) if assigned else "NULL", q(ts(confirmed)) if confirmed else "NULL", q(ts(delivered)) if delivered else "NULL", q(ts(created)), q(ts(archived)) if archived else "NULL", q(failed_reason), q(note)]
    ORDERS.append(f"INSERT INTO public.orders ({cols}) VALUES ({', '.join(str(v) for v in vals)});")
    if source in store_slugs:
        mk = amount - base
        meta.append(f"INSERT INTO affiliates.order_meta (order_id, product_id, base_price, markup, source_host) SELECT {q(oid)}, id, {base}, {mk}, {q((store_slugs[source][5] or [''])[0])} FROM affiliates.product WHERE code = {q(exam)};")
    if status == "delivered":
        DELIVERED.append((oid, agent_state, delivered, amount, cost))
        for s in subjects:
            entry(agent_state, "delivered", s, -1, delivered, order_id=oid, actor=("agent", next(a[0] for a in AGENTS if a[2] == agent_state)))
w("\n".join(ORDERS))
w("\n".join(meta))

# ── money turned in: orders delivered more than ten days ago were paid for, a week at a time per agent ───
# (some online, some recorded by the office, the oldest marked paid when the feature started); the recent ones are still owed.
by_week = {}
for oid, st, when, amount, cost in DELIVERED:
    if when < NOW - timedelta(days=10):
        by_week.setdefault((st, when.isocalendar()[:2]), []).append((oid, when, amount, cost))
for (st, week), items in sorted(by_week.items()):
    rid = uid()
    last = max(i[1] for i in items)
    paid_at = last + timedelta(days=1, hours=rng.randint(1, 8))
    oldest = last < NOW - timedelta(days=55)
    method = "backfill" if oldest else ("manual" if rng.random() < 0.3 else "paystack")
    nets = [max(a - max(c or 0, 0), 0) for _, _, a, c in items]
    agent_name = next(a[0] for a in AGENTS if a[2] == st)
    email = next((a[3] for a in AGENTS if a[2] == st), "") or ""
    w(f"INSERT INTO payments.remittance (id, reference, agent_id, method, status, amount, order_count, email, channel, fee, gateway_response, note, actor_kind, actor_id, actor_name, created_at, paid_at) VALUES ({q(rid)}, {q('DEMO-' + rid[:10])}, {q(agent_ids[st])}, {q(method)}, 'success', {sum(nets)}, {len(items)}, {q(email)}, "
      f"{q('card') if method == 'paystack' else 'NULL'}, {sum(nets) * 2 if method == 'paystack' else 'NULL'}, {q('Successful') if method == 'paystack' else 'NULL'}, {q('Marked paid from the command line' if method == 'backfill' else ('Cash handed over at the office' if method == 'manual' else ''))}, "
      f"{q('agent' if method == 'paystack' else 'office')}, {q(agent_name.lower().replace(' ', '-') if method == 'paystack' else 'dara-ojo')}, {q(agent_name if method == 'paystack' else 'Dara Ojo')}, {q(ts(paid_at))}, {q(ts(paid_at))});")
    for (oid, when, amount, cost), net in zip(items, nets):
        w(f"INSERT INTO payments.remittance_order (remittance_id, order_id, order_amount, delivery_cost, amount) VALUES ({q(rid)}, {q(oid)}, {amount}, {max(cost or 0, 0)}, {net});")
    ids = ", ".join(q(i[0]) for i in items)
    w(f"UPDATE public.orders SET payment_status = 'paid', payment_id = {q(rid)}, paid_on = {'delivered_on' if method == 'backfill' else q(ts(paid_at))} WHERE _id IN ({ids});")

# ── direct sales, a return, stock checks ────────────────────────────────────
for state, party, subs, amount in [("Anambra", "Onitsha bookshop", ["English UTME", "Mathematics UTME"], 6000), ("Lagos", "Surulere school", ["English SSCE", "Mathematics SSCE", "Physics SSCE"], 9500), ("Kano", "Sabon Gari reseller", ["English UTME"], 3000), ("Enugu", "St Mary's School", ["Biology SSCE", "Chemistry SSCE"], 5200)]:
    for k, s in enumerate(subs):
        entry(state, "direct_sale", s, -rng.randint(2, 4), ago(rng.randint(5, 30)), amount=amount if k == 0 else None, party=party, actor=("agent", next(a[0] for a in AGENTS if a[2] == state)))
entry("Kaduna", "returned", "Agriculture", -5, ago(20), note="Returned unsold to the office")

counts = []
def count(state, mods, status, when, note="", review=None, accept=False):
    exp = {k: v for k, v in hold[state].items() if v}
    got = dict(exp)
    for s, d in mods.items():
        got[s] = max(0, got.get(s, 0) + d)
    var = {s: got.get(s, 0) - exp.get(s, 0) for s in set(got) | set(exp) if got.get(s, 0) != exp.get(s, 0)}
    counts.append((state, got, exp, var, note, status, when, review))
    if accept:
        for s, d in var.items():
            entry(state, "adjustment", s, d, when + timedelta(hours=3), note="Stocktake accepted as counted", actor=("office", "Ada Obi"))

count("Anambra", {"English UTME": -2, "Physics UTME": 1}, "open", ago(1, 3), note="Two English books left with a customer who hasn't paid yet")
count("Kano", {"Mathematics UTME": -3}, "accepted", ago(9), note="Three damaged in the rain", review=("Ada Obi", "Accepted: damaged books written off"), accept=True)
count("Lagos", {}, "accepted", ago(6), note="")
count("Enugu", {"Biology SSCE": 4}, "dismissed", ago(14), note="Found four extra", review=("Mike Lawal", "Recount showed the agent misread a box label"))

for (state, kind, subject, qty, order_id, amount, party, note, actor, when) in ledger:
    w(f"INSERT INTO stock.entry (agent_id, kind, subject, qty, order_id, amount, party, note, actor_kind, actor_id, actor_name, created_at) VALUES ({q(agent_ids[state])}, {q(kind)}, {q(subject)}, {qty}, {q(order_id)}, {amount if amount else 'NULL'}, {q(party)}, {q(note)}, {q(actor[0])}, {q(actor[1].lower().replace(' ', '-'))}, {q(actor[1])}, {q(ts(when))}::timestamp - interval '1 hour');")
for (state, got, exp, var, note, status, when, review) in counts:
    w(f"INSERT INTO stock.count (agent_id, counted, expected, variance, note, status, actor_name, created_at, reviewed_by, reviewed_at, review_note) VALUES ({q(agent_ids[state])}, {q(json.dumps(got))}, {q(json.dumps(exp))}, {q(json.dumps(var))}, {q(note)}, {q(status)}, {q(next(a[0] for a in AGENTS if a[2] == state))}, {q(ts(when))}, "
      f"{q(review[0]) if review else ('NULL' if status == 'open' else q('system'))}, {('now()' if status != 'open' else 'NULL')}, {q(review[1]) if review else 'NULL'});")
w("UPDATE public.agents a SET books = coalesce((SELECT json_object_agg(subject, total) FROM (SELECT subject, sum(qty) AS total FROM stock.entry WHERE agent_id = a.id AND voided_at IS NULL GROUP BY subject HAVING sum(qty) <> 0) s), '{}'::json);")

# ── page loads, website checks ──────────────────────────────────────────────
for slug, a in store_slugs.items():
    if a[8] == "disabled" and False:
        continue
    base_views = {"nanyastore": 38, "winbestbooks": 26, "mommacarebooks": 18, "arinzeprep": 12, "nnachostore": 6, "emekabooks": 9, "ellastore": 3}[slug]
    for d in range(60):
        day = (NOW - timedelta(days=d)).date()
        weekend = 0.7 if day.weekday() >= 5 else 1.0
        growth = 1.0 + (60 - d) / 120
        v = int(max(0, rng.gauss(base_views, base_views * 0.3)) * weekend * growth)
        if a[8] == "disabled" and d < 20:
            v = 0
        if v:
            w(f"INSERT INTO affiliates.site_day (affiliate_id, day, views) VALUES ({q(aff_ids[a[0]])}, {q(day)}, {v});")
for slug, a in store_slugs.items():
    for host in a[5]:
        if host not in SITE_HEALTH:
            continue
        ok, lat, embed, up = SITE_HEALTH[host]
        target = f"https://{host}"
        streak = 0 if ok else rng.randint(3, 40)
        err = "" if ok else "couldn't connect (is the site up, and is its certificate valid?)"
        w(f"INSERT INTO server.health (target, kind, affiliate_id, ok, http_status, latency_ms, embed_found, error, fail_streak, checked_at) VALUES ({q(target)}, 'domain', {q(aff_ids[a[0]])}, {str(ok).lower()}, {200 if ok else 'NULL'}, {lat if lat else 'NULL'}, {q(str(embed).lower()) if embed is not None else 'NULL'}::boolean, {q(err)}, {streak}, now() - interval '{rng.randint(1, 12)} minutes');")
        for k in range(150):
            good = rng.random() < up
            w(f"INSERT INTO server.health_log (target, kind, at, ok, http_status, latency_ms) VALUES ({q(target)}, 'domain', now() - interval '{k * 4 + rng.randint(0, 3)} hours', {str(good).lower()}, {200 if good else 'NULL'}, {int((lat or 800) * rng.uniform(0.6, 1.5)) if good else 'NULL'});")
# the older order sources' websites
for sid, (lat, up) in {1: (380, .999), 2: (420, .998), 3: (450, .997), 4: (900, .99), 5: (0, .55), 6: (610, .995), 7: (700, .993), 8: (560, .996), 9: (480, .997), 10: (1300, .98), 11: (410, .999), 12: (2900, .96)}.items():
    ok = lat > 0
    w(f"INSERT INTO server.health (target, kind, source_id, ok, http_status, latency_ms, error, fail_streak, checked_at) SELECT site_url, 'source', id, {str(ok).lower()}, {200 if ok else 502}, {lat if ok else 'NULL'}, {q('' if ok else 'answered 502')}, {0 if ok else 14}, now() - interval '{rng.randint(1, 9)} minutes' FROM server.order_source WHERE id = {sid} AND site_url <> '' ON CONFLICT (kind, target) DO UPDATE SET ok = EXCLUDED.ok, http_status = EXCLUDED.http_status, latency_ms = EXCLUDED.latency_ms, error = EXCLUDED.error, fail_streak = EXCLUDED.fail_streak, source_id = EXCLUDED.source_id, kind = 'source', checked_at = EXCLUDED.checked_at;")
    w(f"INSERT INTO server.health_log (target, kind, at, ok, http_status, latency_ms) SELECT site_url, 'source', now() - (g * interval '4 hours'), (random() < {up}), 200, {lat or 800} FROM server.order_source, generate_series(0, 149) g WHERE id = {sid} AND site_url <> '';")
w("UPDATE server.order_source SET active = false, replaced_by = 'nnachostore', retired_at = now() WHERE name = 'Nnacho';")
w("UPDATE server.order_source SET last_pulled_at = now() - interval '3 minutes', last_error = '', last_count = (random() * 4)::int; UPDATE server.order_source SET last_error = 'the site answered 502' WHERE id = 5;")

# ── activity log ────────────────────────────────────────────────────────────
people = [("office", "Ada Obi"), ("office", "Mike Lawal"), ("office", "Dara Ojo"), ("office", "Sola Eze"), ("agent", "Chidi Okafor"), ("agent", "Aisha Bello"), ("affiliate", "Nanya Love Books"), ("affiliate", "Winbest International")]
acts = {"office": [("confirm_order", "order"), ("assign_order", "order"), ("stock_entry", "agent"), ("review_count", "agent"), ("update_agent", "agent"), ("publish_storefront", "storefront"), ("export", "export"), ("set_markups", "storefront")],
        "agent": [("deliver_order", "order"), ("stock_count", "agent"), ("direct_sale", "agent"), ("fail_order", "order")],
        "affiliate": [("set_my_markups", "storefront"), ("update_my_storefront", "storefront"), ("export", "export")]}
for k in range(40):
    kind, name = rng.choice(people)
    action, entity = rng.choice(acts[kind])
    w(f"INSERT INTO server.audit (at, actor_kind, actor_id, actor_name, action, entity, entity_id, detail) VALUES (now() - interval '{rng.randint(1, 9000)} minutes', {q(kind)}, {q(name.lower().replace(' ', '-'))}, {q(name)}, {q(action)}, {q(entity)}, {q(uid())}, '{{}}');")
w("COMMIT;")

script = "\n".join(sql)
proc = subprocess.run(["docker", "exec", "-i", CONTAINER, "psql", "-U", "postgres", "-d", DB, "-v", "ON_ERROR_STOP=1", "-q"], input=script, text=True, capture_output=True)
if proc.returncode != 0:
    print(proc.stderr[-2000:])
    sys.exit(1)
print(f"Seeded: {len(AGENTS)} agents, {len(AFFILIATES)} affiliates, {len(store_slugs)} stores, {len(ORDERS)} orders, {len(ledger)} ledger lines.")

# Publish the stores through the running server, if it is up (the pages and the 'changes waiting' flags then look real).
try:
    def call(path, body=None, token=None):
        r = urllib.request.Request(API + path, method="POST", data=json.dumps(body or {}).encode(), headers={"content-type": "application/json", **({"authorization": "Bearer " + token} if token else {})})
        return json.loads(urllib.request.urlopen(r, timeout=30).read())
    token = call("/auth/login", {"email": "owner@demo.test", "password": PASSWORD})["data"]["tokens"]["access"]
    print("Published stores:", call("/api/storefront/publish", {}, token)["data"]["changed"])
except Exception as e:  # noqa: BLE001
    print("(Stores not published:", str(e)[:80] + ") Start the server and press “Publish all” on Storefronts.")
print("Sign in with any demo account; the password is", PASSWORD)
