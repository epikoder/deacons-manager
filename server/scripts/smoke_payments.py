"""Turning in money, end to end: an agent pays for several delivered orders at once (through a stand-in for
Paystack), the office records and corrects payments by hand, and the money figures follow.

Needs a running server whose database has had `deacons-server migrate` run and has an owner, started with
PAYSTACK_SECRET_KEY / PAYSTACK_PUBLIC_KEY / PAYSTACK_BASE_URL pointing at server/scripts/mock_paystack.py.

    SMOKE_BASE=http://127.0.0.1:8091 SMOKE_OWNER=owner@demo.test SMOKE_PASSWORD='Demo1234!' python3 server/scripts/smoke_payments.py
"""
import hashlib, hmac, json, os, sys, time, urllib.request, urllib.error
N = str(int(time.time()))[-7:]
B = os.environ.get("SMOKE_BASE", "http://127.0.0.1:8090")
MOCK = os.environ.get("MOCK_BASE", "http://127.0.0.1:8099")
SECRET = os.environ.get("MOCK_SECRET", "sk_test_mockmockmockmock")
OWNER = os.environ.get("SMOKE_OWNER", "owner@local.test")
PASSWORD = os.environ.get("SMOKE_PASSWORD", "localtest123")


def call(method, path, body=None, token=None, raw=False, base=None, headers=None):
    data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
    req = urllib.request.Request((base or B) + path, method=method, data=data, headers={"content-type": "application/json", **({"authorization": "Bearer " + token} if token else {}), **(headers or {})})
    try:
        r = urllib.request.urlopen(req); out = r.read(); code = r.status
    except urllib.error.HTTPError as e:
        out = e.read(); code = e.code
    if raw: return code, out.decode()
    try: j = json.loads(out)
    except Exception: j = {"raw": out.decode()[:300]}
    return code, j


fails = 0
def check(name, cond, info=""):
    global fails
    print(("PASS " if cond else "FAIL ") + name, "" if cond else info)
    if not cond: fails += 1


def login(portal, email, pw):
    c, j = call("POST", "/auth/login", {"portal": portal, "email": email, "password": pw}); assert c == 200, (c, j)
    return j["data"]["tokens"]["access"]


T = login("office", OWNER, PASSWORD)
def get(p, t=None): return call("GET", p, token=t or T)
def post(p, b=None, t=None): return call("POST", p, b if b is not None else {}, t or T)
def patch(p, b, t=None): return call("PATCH", p, b, t or T)
def mock(path): return call("POST", path, {}, base=MOCK)[1]

# ── set up: an agent with stock, a storefront, and delivered orders worth different amounts ──────────────
roles = {r["name"]: r["id"] for r in get("/api/team/roles")[1]["data"]}
c, j = post("/api/agents", {"fullname": "Pay Agent One", "phone": f"0803{N}", "email": f"pa1{N}@local.test", "state": "Lagos State"}); AG = j["data"]["id"]
c, j = post("/api/agents", {"fullname": "Pay Agent Two", "phone": f"0802{N}", "email": f"pa2{N}@local.test", "state": "Oyo State"}); AG2 = j["data"]["id"]
post(f"/api/agents/{AG}/login", {"email": f"payagent{N}@local.test", "password": "agentpass1"})
post(f"/api/agents/{AG2}/login", {"email": f"payagent2{N}@local.test", "password": "agentpass1"})
A = login("agent", f"payagent{N}@local.test", "agentpass1")
A2 = login("agent", f"payagent2{N}@local.test", "agentpass1")
for ag in (AG, AG2):
    post("/api/stock/entries", {"agent_id": ag, "kind": "issued", "subject": "English SSCE", "qty": 100})
c, j = post("/api/affiliates", {"fullname": "Pay Shop", "phone": "08055557777", "email": f"payshop{N}@local.test", "source_list": ["Prep50Book"]}); AF = j["data"]["id"]
post("/api/storefront/sites", {"affiliate_id": AF, "slug": f"payshop{N}"})
jamb = [p for p in get("/api/storefront/products")[1]["data"] if p["code"] == "jamb"][0]


def delivered_order(agent, agent_token, markup, delivery_cost, n_phone):
    post_markup = call("PUT", f"/api/storefront/sites/{AF}/prices", {"markups": {str(jamb["id"]): markup}}, T)
    c, j = call("POST", "/public/orders", {"site": f"payshop{N}", "product": "jamb", "full_name": f"Cust {n_phone}", "phone": f"0803{n_phone:07d}", "state": "lagos", "address": "1 Road, Ikeja"}, headers={"x-forwarded-for": f"10.{int(N) % 250}.{n_phone}.1"})  # public orders are limited per connection
    assert c == 200, (c, j)
    c, j = get("/api/orders?q=" + j["data"]["ref"]); o = j["data"]["rows"][0]
    assert post(f"/api/orders/{o['id']}/assign", {"agent_id": agent})[0] == 200
    assert patch(f"/api/orders/{o['id']}", {"books": {"English SSCE": 1}, **({} if delivery_cost is None else {"delivery_cost": delivery_cost})})[0] == 200
    c, j = post(f"/agent/orders/{o['id']}/deliver", None, agent_token); assert c == 200, (c, j)
    return o["id"]

# amounts: 15000 + markup; due = amount - delivery pay
O1 = delivered_order(AG, A, 0, 2000, 1)      # 15000 - 2000 = 13000
O2 = delivered_order(AG, A, 2500, 2000, 2)   # 17500 - 2000 = 15500
O3 = delivered_order(AG, A, 0, 3000, 3)      # 12000
O4 = delivered_order(AG, A, 0, 2000, 4)      # 13000
O5 = delivered_order(AG, A, 0, 2000, 5)      # 13000
O6 = delivered_order(AG, A, 0, 2000, 6)      # 13000
OB = delivered_order(AG2, A2, 0, 2000, 7)    # the other agent's: 13000
OL = delivered_order(AG, A, 0, 2000, 8)      # for the late payment
c, j = call("PUT", f"/api/storefront/sites/{AF}/prices", {"markups": {str(jamb["id"]): 0}}, T)

# ── the agent sees what to turn in ───────────────────────────────────────────────────────────────────────
c, j = get("/agent/payments/due", A); d = j["data"]
check("agent lists delivered orders to turn in", c == 200 and len(d["orders"]) == 7 and d["money"]["owed"] == 13000 + 15500 + 12000 + 13000 * 4 and d["online"] is True, d["money"])
check("each order shows amount less delivery pay", {o["id"]: o["amount"] for o in d["orders"]}[O2] == 15500 and {o["id"]: o["amount"] for o in d["orders"]}[O3] == 12000, d["orders"][:2])
c, j = get("/agent/summary", A); check("agent summary carries money", c == 200 and j["data"]["money"]["owed_orders"] == 7, j["data"].get("money"))
c, j = get("/agent/orders?status=delivered", A); r = {o["id"]: o for o in j["data"]["rows"]}
check("agent order rows say to turn in and payment status", r[O1]["amount_due"] == 13000 and r[O1]["payment_status"] == "unpaid", r[O1])

# ── starting a payment ───────────────────────────────────────────────────────────────────────────────────
c, j = post("/agent/payments", {"order_ids": []}, A); check("nothing chosen is refused", c == 400, (c, j))
c, j = post("/agent/payments", {"order_ids": [OB]}, A); check("another agent's order refused", c == 404, (c, j))
c, j = post("/agent/payments", {"order_ids": [O1, O2]}, A)
check("several orders in one payment", c == 200 and j["data"]["amount"] == 28500 and j["data"]["order_count"] == 2 and j["data"]["access_code"] and j["data"]["public_key"].startswith("pk_"), (c, j))
P1 = j["data"]; REF1 = P1["reference"]
c, j = get("/agent/payments/due", A); st = {o["id"]: o["payment_status"] for o in j["data"]["orders"]}
check("its orders are processing, the rest unpaid", st[O1] == st[O2] == "processing" and st[O3] == "unpaid" and j["data"]["open"]["id"] == P1["id"], st)
c, j = post("/agent/payments", {"order_ids": [O2, O3]}, A); check("an order in an open payment can't be in another", c == 409, (c, j))
c, j = post(f"/agent/payments/{P1['id']}/verify", None, A); check("checking before paying leaves it open", c == 200 and j["data"]["payment"]["status"] == "pending", (c, j))
c, j = post(f"/agent/payments/{P1['id']}/resume", None, A); check("an open payment can be resumed", c == 200 and j["data"]["access_code"] == P1["access_code"] and j["data"]["amount"] == 28500, (c, j))
c, j = post(f"/agent/payments/{P1['id']}/resume", None, A2); check("another agent can't resume it", c == 404, (c, j))
c, j = patch(f"/api/orders/{O1}", {"delivery_cost": 500}); check("delivery pay can't change while it is being paid", c == 409, (c, j))
c, j = post(f"/api/orders/{O1}/reopen"); check("an order being paid can't be reopened", c == 409, (c, j))

# ── the money arrives ────────────────────────────────────────────────────────────────────────────────────
mock(f"/_pay/{REF1}?status=success")
c, j = post(f"/agent/payments/{P1['id']}/verify", None, A)
check("verified: payment succeeded, both orders paid", c == 200 and j["data"]["payment"]["status"] == "success" and len(j["data"]["orders"]) == 2 and all(o["payment_status"] == "paid" for o in j["data"]["orders"]), (c, j))
c, j = post(f"/agent/payments/{P1['id']}/verify", None, A); check("verifying again changes nothing", c == 200 and j["data"]["payment"]["status"] == "success", (c, j))
c, j = get(f"/api/orders/{O1}"); o = j["data"]["order"]
check("the office sees the order paid, how and how much", o["payment_status"] == "paid" and o["paid_amount"] == 13000 and o["payment_method"] == "paystack" and o["payment_reference"] == REF1 and o["paid_on"], o)
c, j = get("/agent/payments/due", A); check("paid orders leave the to-turn-in list", len(j["data"]["orders"]) == 5 and j["data"]["money"]["paid"] == 28500 and j["data"]["open"] is None, j["data"]["money"])
c, j = post(f"/api/orders/{O1}/reopen"); check("a paid order can't be reopened", c == 409, (c, j))
c, j = post("/agent/payments", {"order_ids": [O1]}, A); check("a paid order can't be paid again", c == 409, (c, j))
c, j = post("/api/payments/mark", {"order_ids": [O1], "status": "unpaid"}); check("online money can't be marked unpaid here", c == 200 and j["data"]["marked"] == 0 and "online" in j["data"]["skipped"][0]["reason"], (c, j))

# ── the webhook ──────────────────────────────────────────────────────────────────────────────────────────
c, j = post("/agent/payments", {"order_ids": [O3, O4]}, A); P2 = j["data"]
mock(f"/_pay/{P2['reference']}?status=success")
body = json.dumps({"event": "charge.success", "data": {"reference": P2["reference"]}}).encode()
c, j = call("POST", "/public/paystack/webhook", body, headers={"x-paystack-signature": "00" * 64}); check("webhook with a bad signature refused", c == 401, (c, j))
c, j = call("POST", "/public/paystack/webhook", body); check("webhook without a signature refused", c == 401, (c, j))
c, j = get(f"/agent/payments/{P2['id']}", A); check("still open after a refused webhook", j["data"]["payment"]["status"] == "pending", j)
sig = hmac.new(SECRET.encode(), body, hashlib.sha512).hexdigest()
c, j = call("POST", "/public/paystack/webhook", body, headers={"x-paystack-signature": sig}); check("webhook with a good signature accepted", c == 200, (c, j))
c, j = get(f"/agent/payments/{P2['id']}", A); check("the webhook settled the payment and its orders", j["data"]["payment"]["status"] == "success" and all(x["payment_status"] == "paid" for x in j["data"]["orders"]), j)
c, j = call("POST", "/public/paystack/webhook", body, headers={"x-paystack-signature": sig}); check("the same webhook twice changes nothing", c == 200, (c, j))
other = json.dumps({"event": "charge.success", "data": {"reference": "never-heard-of-it"}}).encode()
c, j = call("POST", "/public/paystack/webhook", other, headers={"x-paystack-signature": hmac.new(SECRET.encode(), other, hashlib.sha512).hexdigest()}); check("a webhook for an unknown payment is acknowledged", c == 200, (c, j))
c, j = call("GET", f"/agent/payments/{P2['id']}", None, A2); check("another agent can't read my payment", c == 404, (c, j))

# ── giving up, failing, and a wrong amount ───────────────────────────────────────────────────────────────
c, j = post("/agent/payments", {"order_ids": [O5]}, A); P3 = j["data"]
c, j = post(f"/agent/payments/{P3['id']}/cancel", None, A)
check("cancelling frees the orders", c == 200 and j["data"]["payment"]["status"] == "abandoned", (c, j))
c, j = get("/agent/payments/due", A); check("the order can be chosen again", {o["id"]: o["payment_status"] for o in j["data"]["orders"]}[O5] == "unpaid", j["data"]["orders"])
c, j = post("/agent/payments", {"order_ids": [O5]}, A); P4 = j["data"]
mock(f"/_pay/{P4['reference']}?status=success"); c, j = post(f"/agent/payments/{P4['id']}/cancel", None, A)
check("cancelling a payment that was in fact paid settles it instead", c == 200 and j["data"]["payment"]["status"] == "success", (c, j))
c, j = post("/agent/payments", {"order_ids": [O6]}, A); P5 = j["data"]
mock(f"/_pay/{P5['reference']}?status=failed"); c, j = post(f"/agent/payments/{P5['id']}/verify", None, A)
check("a declined payment lets its order go", c == 200 and j["data"]["payment"]["status"] == "failed" and j["data"]["orders"][0]["payment_status"] == "unpaid", (c, j))
c, j = post("/agent/payments", {"order_ids": [O6]}, A); P6 = j["data"]
mock(f"/_pay/{P6['reference']}?status=success&amount=100"); c, j = post(f"/agent/payments/{P6['id']}/verify", None, A)
check("a payment for the wrong amount is not applied", c == 200 and j["data"]["payment"]["status"] == "failed" and j["data"]["orders"][0]["payment_status"] == "unpaid", (c, j))
c, j = get("/api/audit?per_page=20"); check("the mismatch is on the activity log", any(r["action"] == "payment_amount_mismatch" for r in j["data"]["rows"]), [r["action"] for r in j["data"]["rows"]])
# the money arrives after the payment was given up on: it is applied, not lost
c, j = post("/agent/payments", {"order_ids": [OL]}, A); PL = j["data"]
c, j = post(f"/agent/payments/{PL['id']}/cancel", None, A); check("a late payment: cancelled first", c == 200 and j["data"]["payment"]["status"] == "abandoned", (c, j))
mock(f"/_pay/{PL['reference']}?status=success")
c, j = post(f"/api/payments/{PL['id']}/verify"); check("…then the money arrives: the office's check applies it", c == 200 and j["data"]["payment"]["status"] == "success" and j["data"]["orders"][0]["payment_status"] == "paid", (c, j))
c, j = post(f"/agent/payments/{P1['id']}/cancel", None, A); check("a finished payment can't be cancelled", c == 200 and j["data"]["payment"]["status"] == "success", (c, j))
c, j = get("/agent/payments", A); check("the agent's payment history lists real payments, not failed attempts", c == 200 and j["data"]["total"] >= 3 and all(p["status"] != "failed" for p in j["data"]["rows"]), j)

# ── the office: the figures, the list, the detail ────────────────────────────────────────────────────────
c, j = get("/api/payments/summary"); s = j["data"]
mine = [a for a in s["agents"] if a["id"] == AG]
check("summary: what is owed, what came in", c == 200 and s["owed"]["owed"] > 0 and s["paid"]["paid"] >= 28500 + 25000 + 13000 and len(s["months"]) == 12 and len(s["daily"]) == 30 and mine, s["owed"])
check("summary: per agent owed and paid add up", mine and mine[0]["paid"] == 13000 + 15500 + 12000 + 13000 + 13000 + 13000 and mine[0]["owed"] == 13000, mine)
check("summary: months and days carry paid money", sum(m["paid"] for m in s["months"]) == s["paid"]["paid"] and sum(d["paid"] for d in s["daily"]) <= s["paid"]["paid"], (s["paid"], s["months"]))
check("summary: methods split", any(m["method"] == "paystack" for m in s["methods"]), s["methods"])
c, j = get(f"/api/payments?agent_id={AG}"); check("payments list filtered by agent", c == 200 and j["data"]["total"] >= 3 and all(p["agent_id"] == AG for p in j["data"]["rows"]), j)
c, j = get("/api/payments?status=success&method=paystack&q=" + REF1); check("payments list finds a reference", c == 200 and j["data"]["total"] == 1, j)
c, j = get(f"/api/payments/{P1['id']}"); check("payment detail lists its orders", c == 200 and len(j["data"]["orders"]) == 2 and j["data"]["payment"]["amount"] == 28500 and j["data"]["payment"]["fee"] == 15000, j)
c, j = get(f"/api/agents/{AG}"); check("agent profile carries money and payments", c == 200 and j["data"]["money"]["paid"] > 0 and len(j["data"]["payments"]) >= 3, j["data"].get("money"))
c, j = get("/api/agents"); check("agent list shows what each owes", c == 200 and [a for a in j["data"] if a["id"] == AG][0]["owed"] == 13000, [a for a in j["data"] if a["id"] == AG])
c, j = get("/api/overview"); check("overview carries money", c == 200 and j["data"]["money"]["owed"] > 0 and j["data"]["money"]["paid_year"] > 0, j["data"].get("money"))
c, j = get("/api/orders?status=delivered&payment=paid&agent_id=" + AG); check("orders filter by payment status", c == 200 and j["data"]["total"] == 6, j["data"]["total"])
c, j = get("/api/orders?payment=unpaid&agent_id=" + AG); check("orders filter: unpaid", c == 200 and j["data"]["total"] == 1 and j["data"]["rows"][0]["id"] == O6, j["data"]["total"])

# ── the office records payments by hand, and corrects them ───────────────────────────────────────────────
c, j = post("/api/payments/mark", {"order_ids": [O6, OB], "status": "paid", "paid_on": "2026-11-10", "note": "Cash at the office"})
check("mark orders paid by hand: one payment per agent", c == 200 and j["data"]["marked"] == 2 and j["data"]["agents"] == 2 and j["data"]["amount"] == 26000, (c, j))
c, j = get(f"/api/orders/{O6}"); o = j["data"]["order"]
check("a hand-recorded order is paid with the chosen date", o["payment_status"] == "paid" and o["payment_method"] == "manual" and o["paid_on"].startswith("2026-11-10T11:00"), o)
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "paid"}); check("marking an already paid order is skipped, not failed", c == 200 and j["data"]["marked"] == 0 and j["data"]["skipped"][0]["reason"] == "it is already paid", (c, j))
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "paid", "paid_on": "2999-01-01"}); check("a future payment date is refused", c == 400, (c, j))
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "owing"}); check("an unknown status is refused", c == 400, (c, j))
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "unpaid"}); check("a hand-recorded payment can be undone", c == 200 and j["data"]["marked"] == 1, (c, j))
c, j = get(f"/api/orders/{O6}"); check("…and the order is unpaid again, with no payment", j["data"]["order"]["payment_status"] == "unpaid" and j["data"]["order"]["payment_method"] is None and j["data"]["order"]["paid_on"] is None, j["data"]["order"])
c, j = get(f"/api/payments?agent_id={AG2}&method=manual"); check("undoing the only order removed an empty payment, the other agent's stayed", j["data"]["total"] == 1 and j["data"]["rows"][0]["amount"] == 13000, j["data"])

# a payment in progress is not for the office to override
c, j = post("/agent/payments", {"order_ids": [O6]}, A); P7 = j["data"]
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "paid"}); check("an order being paid online is skipped when marking", c == 200 and j["data"]["marked"] == 0 and "in progress" in j["data"]["skipped"][0]["reason"], (c, j))
c, j = post(f"/api/payments/{P7['id']}/verify"); check("the office can check an online payment", c == 200 and j["data"]["payment"]["status"] == "pending", (c, j))
c, j = post(f"/api/payments/{P7['id']}/cancel"); check("the office can cancel an open one", c == 200 and j["data"]["payment"]["status"] == "abandoned", (c, j))

# ranges
today = time.strftime("%Y-%m-%d")
c, j = post("/api/payments/mark-range", {"from": today, "to": today, "agent_id": AG, "status": "paid", "preview": True}); pv = j["data"]
check("range preview says what would change and changes nothing", c == 200 and pv["preview"] and pv["result"]["marked"] == 1 and pv["result"]["amount"] == 13000, (c, j))
c, j = get(f"/api/orders/{O6}"); check("…nothing changed", j["data"]["order"]["payment_status"] == "unpaid", j["data"]["order"])
c, j = post("/api/payments/mark-range", {"from": today, "to": today, "agent_id": AG, "status": "paid", "paid_on": today, "note": "Caught up"}); check("range applied", c == 200 and j["data"]["result"]["marked"] == 1, (c, j))
c, j = post("/api/payments/mark-range", {"from": today, "to": "2020-01-01", "status": "paid"}); check("an upside-down range is refused", c == 400, (c, j))
c, j = post("/api/payments/mark-range", {"from": today, "to": today, "agent_id": AG, "status": "unpaid"}); check("range can take manual payments back, leaves online ones", c == 200 and j["data"]["result"]["marked"] == 1 and len(j["data"]["result"]["skipped"]) == 6, (c, j))

# an order whose delivery pay isn't set yet can't be paid for online (what the agent keeps decides what they owe)
OZ = delivered_order(AG2, A2, 0, None, 9)
c, j = get("/agent/payments/due", A2); row = [o for o in j["data"]["orders"] if o["id"] == OZ][0]
check("an order with no delivery pay is flagged to the agent", c == 200 and row["pay_set"] is False, row)
c, j = post("/agent/payments", {"order_ids": [OZ]}, A2); check("it can't be paid for online yet", c == 400 and "delivery pay" in j["error"]["message"], (c, j))
c, j = patch(f"/api/orders/{OZ}", {"delivery_cost": 2000}); check("the office sets the delivery pay", c == 200, (c, j))
c, j = post("/agent/payments", {"order_ids": [OZ]}, A2); check("…and then it can", c == 200 and j["data"]["amount"] == 13000, (c, j))
post(f"/agent/payments/{j['data']['id']}/cancel", None, A2)

# ── exports, permissions ─────────────────────────────────────────────────────────────────────────────────
for p in ["payments.csv", "payment-orders.csv", "orders.csv", "agents.csv"]:
    c, t = call("GET", "/api/exports/" + p, token=T, raw=True); check("export " + p, c == 200 and len(t) > 40, (c, t[:100]))
c, t = call("GET", "/api/exports/orders.csv?payment=paid", token=T, raw=True); check("orders export has payment columns", "Payment reference" in t and "paystack" not in t.split("\n")[0], t[:200])
c, t = call("GET", "/agent/export/orders.csv", token=A, raw=True); check("agent export has payment columns", c == 200 and "To turn in" in t.split("\n")[0], t[:200])
V = login("office", f"viewer{N}@local.test", "viewerpass1") if post("/api/team/users", {"email": f"viewer{N}@local.test", "fname": "Vi", "lname": "Ewer", "role_id": roles["viewer"], "password": "viewerpass1"})[0] == 200 else None
c, j = get("/api/payments/summary", V); check("a viewer can read payments", c == 200, (c, j))
c, j = post("/api/payments/mark", {"order_ids": [O6], "status": "paid"}, V); check("a viewer can't record payments", c == 403, (c, j))
D = login("office", f"disp{N}@local.test", "disppass123") if post("/api/team/users", {"email": f"disp{N}@local.test", "fname": "Di", "lname": "Spatch", "role_id": roles["dispatcher"], "password": "disppass123"})[0] == 200 else None
c, j = get("/api/payments/summary", D); check("a dispatcher has no payments access", c == 403, (c, j))
c, j = get("/api/payments/summary", A); check("an agent can't use the office payments api", c == 403, (c, j))
c, j = get("/agent/payments/due", T); check("the office can't use the agent payments api", c == 403, (c, j))
c, j = call("GET", "/agent/payments/due"); check("signed-out is refused", c == 401, (c, j))
acts = {r["action"] for r in get("/api/audit?per_page=100")[1]["data"]["rows"]}
check("payments are on the activity log", {"start_payment", "payment_received", "mark_orders_paid", "cancel_payment"} <= acts, acts)
print("FAILS:", fails); sys.exit(1 if fails else 0)
