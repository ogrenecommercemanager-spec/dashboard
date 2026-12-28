"""Interactive loopback-only lab. Started by check_connect.py --lab."""
from collections import deque
from html import escape
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs
from uuid import uuid4

from check_live import check, staff_account

ORIGIN = "http://127.0.0.1:15143"
ACTIONS = {
    "setup": "Start or resume setup",
    "active": "Activate both",
    "card": "Block cards",
    "payout": "Block payouts",
    "outage": "Simulate outage",
    "replay": "Replay last delivery",
}
STATES = {
    "active": ("active", "active"),
    "card": ("restricted", "active"),
    "payout": ("active", "restricted"),
    "outage": ("unknown", "unknown"),
}


def serve(store, deliver, port):
    token = staff_account()[2]
    stores = []
    history = deque(maxlen=8)
    for name in ("Maple Studio", "Cedar Goods"):
        created, _ = check(port, "POST", "/v1/businesses", 201, {"name": name},
                           firebase=token, business=None, key=str(uuid4()))
        stores.append({"name": name, "scope": dict(firebase=token, business=created["id"]),
                       "account": "acct_oemsandbox" + created["id"].replace("-", ""),
                       "cards": "—", "payouts": "—", "last": None})

    def status(shop):
        return check(port, "GET", "/v1/stripe/status", 200, **shop["scope"])[0]

    def action(index, command):
        shop = stores[index]
        before = status(shop)
        if command == "setup":
            # Discard the mock link. It must never be opened outside the test harness.
            check(port, "POST", "/v1/stripe/onboarding-link", 200, **shop["scope"])
        else:
            if before["status"] == "disconnected":
                raise ValueError("Start setup first")
            if command == "replay":
                if not shop["last"]:
                    raise ValueError("No event to replay")
            else:
                cards, payouts = STATES[command]
                shop["cards"], shop["payouts"] = cards, payouts
                store.with_name(shop["account"]).write_text(command)
                shop["last"] = "evt_" + uuid4().hex
            expected = 503 if shop["cards"] == "unknown" else 200
            deliver(shop["account"], shop["last"], expected)
        after = status(shop)
        history.appendleft(f'{shop["name"]} · {ACTIONS[command]} · {before["status"]} → {after["status"]}')

    def page():
        panels = []
        for index, shop in enumerate(stores):
            result = status(shop)
            controls = []
            for key, label in ACTIONS.items():
                disabled = ((key != "setup" and result["status"] == "disconnected")
                            or (key == "replay" and not shop["last"]))
                controls.append(f'<button name="action" value="{key}" {"disabled" if disabled else ""}>{label}</button>')
            gate = "Ready" if result["payment_ready"] else "Blocked"
            panels.append(f"""
            <section><h2>{shop["name"]}</h2>
            <p class="{gate}">{gate} · {escape(result['status'])}</p>
            <p>Cards <b>{shop['cards']}</b> · Payouts <b>{shop['payouts']}</b></p>
            <form method="post"><input type="hidden" name="shop" value="{index}">
            {''.join(controls)}</form></section>""")
        rows = ''.join(f'<li>{escape(item)}</li>' for item in history)
        return f"""<!doctype html><html lang="en"><meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <title>OEM · Payment readiness lab</title>
        <style>
        body{{background:#f1f6f3;color:#18372e;font:16px/1.5 system-ui;margin:5vh auto;width:min(92%,920px)}}
        main{{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,330px),1fr));gap:18px}}
        section{{background:white;border:1px solid #cedfd7;border-radius:16px;padding:24px}}
        h1,h2{{margin:0;letter-spacing:-.035em}}small{{letter-spacing:.12em;font-weight:700}}
        button{{font:inherit;padding:10px;border:0;border-radius:8px;background:#e2efe9;color:#144734;cursor:pointer}}
        button:disabled{{opacity:.45;cursor:default}}button[value=active]{{background:#135943;color:white}}
        form{{display:grid;grid-template-columns:1fr 1fr;gap:8px}}
        .Ready,.Blocked{{font-weight:650;padding:10px;border-radius:8px}}
        .Ready{{color:#14573c;background:#dcf6e9}}.Blocked{{color:#764614;background:#fff0d9}}
        li{{padding:6px 0}}article{{margin-top:28px}}
        </style><small>OEM / LOCAL SIMULATION</small><h1>Payment readiness</h1>
        <p>Start setup, activate both capabilities, then block one. Activate both again to recover.
        The status comes from the local OEM API. No connection to Stripe or real money.</p>
        <main>{''.join(panels)}</main><article><h2>Recent actions</h2>
        <ol>{rows}</ol></article></html>"""

    class Handler(BaseHTTPRequestHandler):
        def reply(self, code, body=""):
            data = body.encode()
            self.send_response(code)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Security-Policy",
                             "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'")
            if code == 303:
                self.send_header("Location", "/")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            if self.path != "/" or self.headers.get("Host") != ORIGIN[7:]:
                return self.reply(404)
            self.reply(200, page())

        def do_POST(self):
            if (self.path != "/" or self.headers.get("Host") != ORIGIN[7:]
                    or self.headers.get("Origin") != ORIGIN):
                return self.reply(403)
            try:
                size = int(self.headers.get("Content-Length", 0))
                if not 0 < size <= 128:
                    raise ValueError()
                fields = parse_qs(self.rfile.read(size).decode())
                index, = fields["shop"]
                command, = fields["action"]
                if index not in ("0", "1") or command not in ACTIONS:
                    raise ValueError()
                action(int(index), command)
            except (KeyError, ValueError):
                return self.reply(400, "Invalid action. Return to the lab and refresh.")
            self.reply(303)

    with HTTPServer(("127.0.0.1", 15143), Handler) as server:
        print("Local simulation:", ORIGIN, flush=True)
        server.serve_forever()
