"""A stand-in for Paystack for local testing: just enough of initialize and verify, plus a test-only control
to decide what happened to a payment, and to fire the signed webhook the way Paystack would.

    MOCK_SECRET=sk_test_x MOCK_WEBHOOK=http://127.0.0.1:8090/public/paystack/webhook python3 server/scripts/mock_paystack.py
    # then run the server with PAYSTACK_SECRET_KEY=sk_test_x PAYSTACK_BASE_URL=http://127.0.0.1:8099
    # POST /_pay/<reference or access code>?status=success|failed&amount=<kobo>   decides what became of a payment
    # POST /_hook/<reference>                                      sends the signed charge.success webhook
It uses made-up keys only; it never talks to Paystack."""
import hashlib, hmac, json, os, sys, threading, time, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

SECRET = os.environ.get("MOCK_SECRET", "sk_test_mockmockmockmock")
HOOK = os.environ.get("MOCK_WEBHOOK", "http://127.0.0.1:8091/public/paystack/webhook")
TX = {}
LOCK = threading.Lock()
SEQ = [1000]

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def body(self):
        n = int(self.headers.get("content-length") or 0)
        return json.loads(self.rfile.read(n) or b"{}")
    def authed(self):
        return self.headers.get("authorization") == f"Bearer {SECRET}"
    def do_POST(self):
        p = self.path
        if p.startswith("/transaction/initialize"):
            if not self.authed(): return self.send(401, {"status": False, "message": "Invalid key"})
            b = self.body()
            with LOCK:
                if b["reference"] in TX: return self.send(400, {"status": False, "message": "Duplicate Transaction Reference"})
                SEQ[0] += 1
                TX[b["reference"]] = {"id": SEQ[0], "amount": b["amount"], "email": b["email"], "currency": b.get("currency", "NGN"), "status": "abandoned", "access_code": "ac_" + b["reference"][-8:], "channel": None, "paid_at": None, "fees": 0, "gateway_response": "The transaction was not completed"}
            return self.send(200, {"status": True, "message": "Authorization URL created", "data": {"authorization_url": "https://checkout.paystack.test/x", "access_code": TX[b["reference"]]["access_code"], "reference": b["reference"]}})
        if p.startswith("/_pay/"):   # test control: /_pay/<ref>?status=success&amount=123
            ref = p.split("/")[2].split("?")[0]
            q = dict(x.split("=") for x in (p.split("?")[1].split("&") if "?" in p else []))
            with LOCK:
                if ref not in TX:   # a browser only knows the access code
                    ref = next((r for r, v in TX.items() if v["access_code"] == ref), ref)
                t = TX[ref]; t["status"] = q.get("status", "success")
                if "amount" in q: t["amount"] = int(q["amount"])
                if t["status"] == "success":
                    t["channel"] = "card"; t["paid_at"] = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime()); t["fees"] = 15000; t["gateway_response"] = "Successful"
                elif t["status"] == "failed": t["gateway_response"] = "Declined"
            return self.send(200, {"ok": True})
        if p.startswith("/_hook/"):  # test control: fire the webhook for a payment
            ref = p.split("/")[2]
            payload = json.dumps({"event": "charge.success", "data": {"reference": ref}}).encode()
            sig = hmac.new(SECRET.encode(), payload, hashlib.sha512).hexdigest()
            r = urllib.request.Request(HOOK, data=payload, method="POST", headers={"content-type": "application/json", "x-paystack-signature": sig})
            try:
                with urllib.request.urlopen(r) as x: return self.send(200, {"hook_status": x.status})
            except urllib.error.HTTPError as e: return self.send(200, {"hook_status": e.code})
        self.send(404, {"status": False, "message": "nope"})
    def do_GET(self):
        if self.path.startswith("/transaction/verify/"):
            if not self.authed(): return self.send(401, {"status": False, "message": "Invalid key"})
            ref = self.path.split("/")[3]
            t = TX.get(ref)
            if not t: return self.send(400, {"status": False, "message": "Transaction reference not found"})
            return self.send(200, {"status": True, "message": "Verification successful", "data": {"id": t["id"], "status": t["status"], "reference": ref, "amount": t["amount"], "currency": t["currency"], "gateway_response": t["gateway_response"], "paid_at": t["paid_at"], "channel": t["channel"], "fees": t["fees"]}})
        self.send(404, {"status": False, "message": "nope"})

ThreadingHTTPServer(("127.0.0.1", int(os.environ.get("MOCK_PORT", "8099"))), H).serve_forever()
