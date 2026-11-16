"""End-to-end check of a running server against a database where `deacons-server migrate` has run
and an owner exists (owner@local.test / localtest123). Run: python3 server/scripts/smoke.py"""
import json, os, sys, time, urllib.request, urllib.error
N=str(int(time.time()))[-7:]  # each run makes its own people, so it can be repeated
B=os.environ.get("SMOKE_BASE", "http://127.0.0.1:8090")
def call(method, path, body=None, token=None, raw=False):
    req=urllib.request.Request(B+path, method=method, data=json.dumps(body).encode() if body is not None else None, headers={"content-type":"application/json", **({"authorization":"Bearer "+token} if token else {})})
    try:
        r=urllib.request.urlopen(req); data=r.read(); code=r.status
    except urllib.error.HTTPError as e:
        data=e.read(); code=e.code
    if raw: return code, data.decode()
    try: j=json.loads(data)
    except Exception: j={"raw":data.decode()[:300]}
    return code, j
fails=0
def check(name, cond, info=""):
    global fails
    print(("PASS " if cond else "FAIL ")+name, "" if cond else info)
    if not cond: fails+=1
c,j=call("POST","/auth/login",{"email":"owner@local.test","password":"localtest123"}); T=j["data"]["tokens"]["access"]
def get(p,t=None): return call("GET",p,token=t or T)
def post(p,b=None,t=None): return call("POST",p,b if b is not None else {},t or T)
def put(p,b,t=None): return call("PUT",p,b,t or T)

c,j=get("/api/overview"); check("overview", c==200 and "totals" in j["data"], j)
c,j=get("/api/team/users"); check("users", c==200, j)
c,j=get("/api/team/roles"); check("roles", c==200 and len(j["data"])>=6, j)
c,j=get("/api/team/permissions"); check("permissions", c==200, j)
# a viewer user is limited
roles={r["name"]:r["id"] for r in get("/api/team/roles")[1]["data"]}
c,j=post("/api/team/users",{"email":f"viewer{N}@local.test","fname":"Vi","lname":"Ewer","role_id":roles["viewer"],"password":"viewerpass1"}); check("create viewer", c==200, j)
c,j=call("POST","/auth/login",{"email":f"viewer{N}@local.test","password":"viewerpass1"}); V=j["data"]["tokens"]["access"]
c,j=get("/api/orders",V); check("viewer reads orders", c==200, j)
c,j=post("/api/stock/entries",{"agent_id":"00000000-0000-0000-0000-000000000000","kind":"issued","subject":"Physics SSCE","qty":1},V); check("viewer can't write stock", c==403, (c,j))
c,j=get("/api/team/users",V); check("viewer can't see team", c==403, (c,j))
c,j=get("/api/agents"); check("agents list", c==200, j)
# agent
c,j=post("/api/agents",{"fullname":"Test Agent One","phone":f"0803{N}","email":f"a1{N}@local.test","state":"Lagos State"}); check("create agent", c==200, j); AG=j["data"]["id"]
c,j=post(f"/api/agents/{AG}/login",{"email":f"agent{N}@local.test","password":"agentpass1"}); check("agent login create", c==200, j)
c,j=post("/api/stock/entries",{"agent_id":AG,"kind":"issued","subject":"English SSCE","qty":10}); check("issue english", c==200, j)
c,j=post("/api/stock/entries",{"agent_id":AG,"kind":"issued","subject":"Mathematics SSCE","qty":10}); check("issue maths", c==200)
c,j=get(f"/api/agents/{AG}"); check("agent holdings", j["data"]["holdings"]=={"English SSCE":10,"Mathematics SSCE":10}, j["data"]["holdings"])
# order via public storefront
c,j=post("/api/affiliates",{"fullname":"Shop Owner","phone":"08055556666","email":f"shop{N}@local.test","source_list":["Prep50Book"]}); check("create affiliate", c==200, j); AF=j["data"]["id"]
c,j=post("/api/storefront/sites",{"affiliate_id":AF,"slug":f"shop{N}"}); check("create site", c==200, j)
c,j=post(f"/api/storefront/sites/{AF}/domains",{"host":f"https://www.Shop{N}.com.ng/x"}); check("add domain", c==200 and j["data"]["host"]==f"shop{N}.com.ng", j)
c,j=get("/api/storefront/products"); P=j["data"]; check("products", len(P)>=3, j)
jamb=[p for p in P if p["code"]=="jamb"][0]
c,j=put(f"/api/storefront/sites/{AF}/prices",{"markups":{str(jamb["id"]):2500}}); check("markup", c==200, j)
c,j=call("POST","/public/orders",{"site":f"shop{N}","product":"jamb","full_name":"Ada Customer","phone":"0803 999 8888","email":"","state":"lagos","address":"12 Some Road, Ikeja"}); check("public order", c==200 and j["data"]["amount"]==17500, j); REF=j["data"]["ref"]
c,j=call("POST","/public/orders",{"site":f"shop{N}","product":"jamb","full_name":"Bot","phone":"0803 999 8888","state":"lagos","address":"12 Some Road","website":"spam"}); check("honeypot ok", c==200 and j["data"]["ref"]=="AF-OK", j)
c,j=get("/api/orders?q="+REF); check("order listed", c==200 and j["data"]["total"]==1, j); O=j["data"]["rows"][0]
check("office charge on default only", O["office_charge"]==1500, O)
c,j=post(f"/api/orders/{O['id']}/deliver",{}); check("deliver w/o agent refused", c==400, (c,j))
c,j=post(f"/api/orders/{O['id']}/assign",{"agent_id":AG}); check("assign", c==200, j)
c,j=post(f"/api/orders/{O['id']}/deliver",{}); check("deliver w/o books refused", c==400, (c,j))
c,j=call("PATCH",f"/api/orders/{O['id']}",{"books":{"English SSCE":2,"Mathematics SSCE":2}},T); check("set books", c==200, j)
# agent portal
c,j=call("POST","/auth/login",{"portal":"agent","email":f"agent{N}@local.test","password":"agentpass1"}); check("agent sign in", c==200, j); A=j["data"]["tokens"]["access"]
c,j=get("/agent/summary",A); check("agent summary", c==200 and j["data"]["orders"]["pending"]==1, j)
c,j=get("/api/orders",A); check("agent blocked from office api", c==403, (c,j))
c,j=get("/agent/orders",A); check("agent orders", c==200 and j["data"]["total"]==1, j)
check("agent can't see office charge", "office_charge" not in j["data"]["rows"][0] and "earning" not in j["data"]["rows"][0], j["data"]["rows"][0].keys())
c,j=post(f"/agent/orders/{O['id']}/deliver",None,A); check("agent delivers", c==200 and j["data"]["delivery_status"]=="delivered", j)
c,j=post(f"/agent/orders/{O['id']}/deliver",None,A); check("deliver twice refused", c==409, (c,j))
c,j=get(f"/api/agents/{AG}"); check("stock reduced", j["data"]["holdings"]=={"English SSCE":8,"Mathematics SSCE":8}, j["data"]["holdings"])
c,j=post("/agent/sales",{"items":{"English SSCE":1},"amount":4000,"party":"Walk-in"},A); check("direct sale", c==200 and j["data"]["holdings"]["English SSCE"]==7, j)
c,j=post("/agent/counts",{"counted":{"English SSCE":6,"Mathematics SSCE":8}},A); check("count variance", c==200 and j["data"]["variance"]=={"English SSCE":-1}, j)
cid=j["data"]["id"]
c,j=get("/api/stock/counts?status=open"); check("open count visible", c==200 and any(x["id"]==cid for x in j["data"]["rows"]), j)
c,j=post(f"/api/stock/counts/{cid}/review",{"action":"accept","note":"recounted"}); check("accept count", c==200, j)
c,j=get(f"/api/agents/{AG}"); check("ledger corrected", j["data"]["holdings"]["English SSCE"]==6, j["data"]["holdings"])
c,j=get(f"/api/orders/{O['id']}"); check("earning computed", c==200 and j["data"]["order"]["earning"]==17500-2*1200*2-1500-0, j["data"]["order"])
c,j=post(f"/api/orders/{O['id']}/reopen"); check("reopen", c==200 and j["data"]["delivery_status"]=="pending", j)
c,j=get(f"/api/agents/{AG}"); check("stock restored on reopen", j["data"]["holdings"]["English SSCE"]==8, j["data"]["holdings"])
c,j=get("/api/overview"); check("overview totals", c==200 and j["data"]["totals"]["orders"]>=1, j)
for p in ["orders.csv","agents.csv","stock-ledger.csv","variances.csv","affiliates.csv","earnings.csv"]:
    c,t=call("GET","/api/exports/"+p,token=T,raw=True); check("export "+p, c==200 and len(t)>20, (c,t[:100]))
c,t=call("GET","/agent/export/orders.csv",token=A,raw=True); check("agent export", c==200, (c,t[:100]))
c,j=get("/api/audit"); check("audit", c==200 and j["data"]["total"]>5, j)
c,j=get("/api/settings"); check("settings", c==200 and j["data"]["values"]["book_cost"]==1200, j)
c,j=get("/api/sources"); check("sources", c==200 and len(j["data"])==12, j)
c,j=get("/api/storefront/sites"); check("sites", c==200, j)
c,j=post(f"/api/storefront/sites/{AF}/publish"); check("publish works or says why not", c==200 or (c==500 and "storage" in json.dumps(j)), (c,j))
# domain-only: a domain pointed at this system is served its store page; a pasted snippet keeps working
def hostcall(method, path, host, body=None):
    r=urllib.request.Request(B+path, method=method, data=body, headers={"Host":host})
    try:
        with urllib.request.urlopen(r) as x: return x.status, x.read().decode(), x.headers.get("content-type","")
    except urllib.error.HTTPError as e: return e.code, e.read().decode(), ""
c,j=put("/api/settings",{"edge_ip":"not-an-ip"}); check("bad connection IP refused", c==400, (c,j))
c,j=put("/api/settings",{"edge_host":"stores.example.com","edge_ip":"203.0.113.10"}); check("connection address saved", c==200 and j["data"]["values"]["edge_host"]=="stores.example.com", j)
HD=f"hosted{N}.example.org"
c,j=post(f"/api/storefront/sites/{AF}/domains",{"host":HD,"mode":"hosted"}); check("hosted domain added", c==200 and j["data"]["mode"]=="hosted", (c,j))
c,j=post(f"/api/storefront/sites/{AF}/domains",{"host":f"x{N}.example.org","mode":"bogus"}); check("unknown domain mode refused", c==400, (c,j))
c,j=get(f"/api/storefront/sites/{AF}"); check("site shows each address's mode", c==200 and j["data"]["domain_modes"][HD]=="hosted" and j["data"]["domain_modes"][f"shop{N}.com.ng"]=="stub" and j["data"]["edge"]["ip"]=="203.0.113.10", j["data"].get("domain_modes"))
c,body,ct=hostcall("GET","/",HD); check("hosted domain gets its store page (or says it isn't published)", (c==200 and f'data-site="shop{N}"' in body and "text/html" in ct) or (c==503 and "published" in body), (c,body[:200]))
c,body,ct=hostcall("GET","/anything/deep",f"www.{HD}"); check("www and deep paths get the same page", c in (200,503), c)
c,body,ct=hostcall("GET","/robots.txt",HD); check("robots.txt for a hosted domain", c==200 and "User-agent" in body, (c,body))
c,body,ct=hostcall("POST","/",HD,b"{}"); check("hosted domain only answers GET", c==405, c)
c,body,ct=hostcall("GET","/health",f"shop{N}.com.ng"); check("a snippet address is not served by us", c in (200,404), c)
c,t=call("GET",f"/public/domain-check?domain={HD}",raw=True); check("proxy may get a certificate for a hosted domain", c==200, c)
c,t=call("GET",f"/public/domain-check?domain=shop{N}.com.ng",raw=True); check("no certificate for a snippet address", c==404, c)
c,t=call("GET","/public/domain-check?domain=stranger.example.net",raw=True); check("no certificate for an unknown domain", c==404, c)
c,j=get(f"/api/storefront/sites/{AF}/domains/status"); st={d["host"]:d for d in j["data"]["domains"]}
check("DNS status for hosted addresses only", c==200 and st[HD]["dns"]["state"] in ("none","elsewhere","connected") and st[f"shop{N}.com.ng"]["dns"] is None and j["data"]["edge"]["host"]=="stores.example.com", j)
c,j=call("PUT",f"/api/storefront/sites/{AF}/domains/{HD}",{"mode":"stub"},T); check("address switched to a snippet", c==200, (c,j))
c,t=call("GET",f"/public/domain-check?domain={HD}",raw=True); check("switching takes effect at once", c==404, c)
c,j=call("DELETE",f"/api/storefront/sites/{AF}/domains/{HD}",None,T); check("hosted test address removed", c==200, (c,j))
c,j=put("/api/settings",{"edge_host":"","edge_ip":""}); check("connection address cleared", c==200, j)
# website status and performance
for _ in range(5): call("POST","/public/hit",{"site":f"shop{N}"})
c,j=get("/api/storefront/performance"); check("performance", c==200 and "totals" in j["data"], j)
mine=[x for x in j["data"]["sites"] if x["slug"]==f"shop{N}"]
check("page loads are rate limited per visitor", mine and mine[0]["views"]==3, mine and mine[0]["views"])
c,j=get(f"/api/storefront/sites/{AF}/performance"); check("site performance has a daily series", c==200 and len(j["data"]["daily"])==30, j)
c,j=get("/api/overview"); check("overview counts site problems", c==200 and "site_problems" in j["data"], j)
# themes: complete designs with placeholders, checked on save
c,j=get("/api/storefront/themes"); check("themes listed", c==200 and any(t["is_default"] for t in j["data"]), j)
TH=[t for t in j["data"] if t["is_default"]][0]
body={"key":f"mine{N}","name":"Mine","tokens":TH["tokens"],"css":"","html":"<h1>{{name}}</h1>{{#if phone}}<a href=\"{{call_link}}\">{{phone}}</a>{{/if}}{{order_form}}"}
c,j=post("/api/storefront/themes",body); check("theme saved", c==200, j); MY=j["data"]["id"]
c,j=post("/api/storefront/themes",{**body,"key":f"bad{N}","html":"<script>x</script>{{order_form}}"}); check("scripts refused in a theme", c==400, (c,j))
c,j=post("/api/storefront/themes",{**body,"key":f"ty{N}","thanks_html":"<h1>Thanks {{order_first_name}}</h1><p>{{order_ref}}</p>","thanks_css":".p50 h1{color:red}"}); check("theme with a thank-you page saved", c==200 and "order_ref" in j["data"]["thanks_html"], (c,j)); TY=j["data"]["id"]
c,j=post("/api/storefront/themes",{**body,"key":f"ty2{N}","thanks_html":"<p>{{order_form}}</p>"}); check("thank-you page can't hold the order form", c==400, (c,j))
c,j=post("/api/storefront/themes",{**body,"key":f"ty3{N}","thanks_html":"<script>x</script>"}); check("scripts refused in a thank-you page", c==400, (c,j))
c,j=call("DELETE",f"/api/storefront/themes/{TY}",None,T); check("thank-you theme deleted", c==200, (c,j))
c,j=post("/api/storefront/themes",{**body,"key":f"bad2{N}","html":"{{nope}}{{order_form}}"}); check("unknown placeholder refused", c==400, (c,j))
c,j=put(f"/api/storefront/sites/{AF}",{"phone":"08031112222","whatsapp_phone":"08031113333","tagline":"Smoke tagline","links":{"facebook":"https://facebook.com/x"},"theme_id":MY}); check("store details saved", c==200, (c,j))
c,j=put(f"/api/storefront/sites/{AF}",{"links":{"facebook":"javascript:alert(1)"}}); check("bad link refused", c==400, (c,j))
c,j=get(f"/api/storefront/sites/{AF}/preview"); v=j["data"]["vars"]
check("placeholders resolve from the store's details", c==200 and v["phone"]=="08031112222" and v["whatsapp_link"].startswith("https://wa.me/2348031113333") and v["facebook"]=="https://facebook.com/x" and v["price_jamb"].startswith("₦") and j["data"]["theme"]["key"]==f"mine{N}", v)
c,j=get(f"/public/site/shop{N}"); check("public store data carries the theme and placeholders", c==200 and "html" in j["data"]["theme"] and j["data"]["vars"]["phone"]=="08031112222", j)
c,t=call("GET","/public/assets/store.js",raw=True); check("storefront script served", c==200 and "Prep50Store" in t)
# a theme's own files: stored, listed, served, refused when unsafe, removed with the theme
import urllib.request
def upload(tid,path,data,ctype="image/png"):
    r=urllib.request.Request(f"{B}/api/storefront/themes/{tid}/assets?path={path}",data=data,method="PUT",headers={"content-type":ctype,"authorization":f"Bearer {T}"})
    try:
        with urllib.request.urlopen(r) as x: return x.status, json.loads(x.read())
    except urllib.error.HTTPError as e: return e.code, json.loads(e.read() or b"{}")
PNG=bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000001e221bc330000000049454e44ae426082")
c,j=upload(MY,"img/dot.png",PNG); check("theme file stored", c==200 and j["data"]["content_type"]=="image/png", (c,j))
c,j=upload(MY,"x.svg",b"<svg/>"); check("svg refused", c==400, (c,j))
c,j=upload(MY,"../x.png",PNG); check("file path escape refused", c==400, (c,j))
c,j=upload(MY,"img/big.png",b"0"*(2*1024*1024+10)); check("oversize file refused", c==400, (c,j))
c,j=get(f"/api/storefront/themes/{MY}/assets"); check("theme files listed", c==200 and [f["path"] for f in j["data"]["files"]]==["img/dot.png"] and j["data"]["base_url"].endswith(f"/{MY}/"), j)
with urllib.request.urlopen(f"{B}/public/assets/themes/{MY}/img/dot.png") as x: check("theme file served publicly", x.status==200 and x.read()==PNG and x.headers["content-type"]=="image/png")
c,j=post(f"/api/storefront/themes/{MY}/duplicate"); DUP=j["data"]["id"]
c,j=get(f"/api/storefront/themes/{DUP}/assets"); check("duplicate keeps the files", c==200 and len(j["data"]["files"])==1, j)
c,j=call("DELETE",f"/api/storefront/themes/{DUP}",None,T); check("duplicate deleted", c==200, j)
c,j=call("DELETE",f"/api/storefront/themes/{MY}/assets?path=img/dot.png",None,T); check("theme file removed", c==200, (c,j))
c,j=call("DELETE",f"/api/storefront/themes/{MY}",None,T); check("theme deleted (store falls back to default)", c==200, (c,j))
# the activity log records storefront changes, with the store's name
c,j=get("/api/audit?entity=storefront&per_page=50"); acts={r["action"] for r in j["data"]["rows"]}
check("storefront changes are logged", c==200 and {"update_storefront"} <= acts, acts)
c,j=get("/api/audit?entity=storefront&per_page=50"); row=[r for r in j["data"]["rows"] if r["action"]=="update_storefront"][0]
check("the log names the store and what changed", row["detail"].get("slug")==f"shop{N}" and "details" in row["detail"], row)
c,j=get("/api/audit?kind=storefront"); check("a storefront order is logged against the store", c==200 and any(r["action"]=="place_order" and r["actor_name"]==f"shop{N}" for r in j["data"]["rows"]), j)
c,j=get("/api/audit?kind=office"); check("the log can be filtered by who", c==200 and all(r["actor_kind"]=="office" for r in j["data"]["rows"]), j)
# order sources: the name is stamped on orders, and a source is handed over to a storefront, never lost
c,j=get("/api/sources"); src=j["data"][0]; 
c,j=put(f"/api/sources/{src['id']}",{**{k:src[k] for k in ("name","url","kind","site_url","since","active")},"name":"Renamed"}); check("renaming a source is refused", c==400, (c,j))
c,j=put(f"/api/sources/{src['id']}",{**{k:src[k] for k in ("name","url","kind","site_url","since")},"replaced_by":f"shop{N}"}); check("source handed over", c==200 and j["data"]["active"] is False and j["data"]["replaced_by"]==f"shop{N}" and j["data"]["orders"]==src["orders"], j)
c,j=put(f"/api/sources/{src['id']}",{**{k:src[k] for k in ("name","url","kind","site_url","since")},"replaced_by":"nosuchstore"}); check("handover to a missing store refused", c==400, (c,j))
c,j=put(f"/api/sources/{src['id']}",{**{k:src[k] for k in ("name","url","kind","site_url","since")},"replaced_by":"","active":src["active"]}); check("source can be restored", c==200, j)
# affiliate portal
c,j=post(f"/api/affiliates/{AF}/accounts",{"email":f"shop{N}@local.test","full_name":"Shop Owner","password":"shoppass123"}); check("affiliate account", c==200, j)
c,j=call("POST","/auth/login",{"portal":"affiliate","email":f"shop{N}@local.test","password":"shoppass123"}); check("affiliate sign in", c==200, j); S=j["data"]["tokens"]["access"]
c,j=get("/affiliate/summary",S); check("affiliate summary", c==200 and j["data"]["figures"]["totals"]["orders"]>=1, j)
c,j=get("/affiliate/site/performance",S); check("affiliate sees their site status", c==200 and "health" in j["data"]["site"], j)
c,j=get("/affiliate/orders",S); check("affiliate orders", c==200, j)
c,j=get("/affiliate/site",S); check("affiliate site", c==200 and j["data"]["prices"][0]["markup"] in (0,2500), j)
c,j=get("/api/overview",S); check("affiliate blocked from office api", c==403, (c,j))
c,j=get("/agent/summary",S); check("affiliate blocked from agent api", c==403, (c,j))
c,j=put("/affiliate/site/prices",{"markups":{str(jamb["id"]):99999999}},S); check("markup over max refused", c==400, (c,j))
# logout revokes
c,j=post("/auth/logout",None,V); check("logout", c==200, j)
c,j=get("/api/orders",V); check("revoked session rejected", c==401, (c,j))
print("FAILS:",fails); sys.exit(1 if fails else 0)
