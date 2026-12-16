"""Local-only diagnostics. No HTTP listener, database access or merchant credentials."""
import json
import os
from collections import deque
from pathlib import Path
import re
import socket
import tempfile
import time

HERE = Path(__file__).resolve().parent
LIMIT, TTL = 2000, 86_400_000
BUDGET, POOL = 250_000, 100_000
PARTS = {"identity", "external", "pool", "transaction", "handler", "policy"}
ROUTES = set(json.loads((HERE.parents[1] / "packages/contracts/openapi.json").read_text())["paths"])
ROUTES.update(("/healthz", "/readyz", "unmatched", "/v1/dev/seed-business", "/v1/dev/businesses/{id}"))
NUMBERS = {"at", "status", "us", "busy", "capacity", "dropped"}
REFS = {"tenant", "actor", "target", "retry", "delegator"}


def valid(e):
    if not isinstance(e, dict):
        return False
    business, name = e.get("business_id"), e.get("business_name")
    if business is not None and (not e.get("tenant") or not re.fullmatch(
            r"[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}", business)):
        return False
    if name is not None and (not business or not isinstance(name, str) or not 1 <= len(name) <= 100
                             or any(ord(c) < 32 for c in name)):
        return False
    if set(e) - {"business_id", "business_name"} != NUMBERS | REFS | {
            "id", "method", "route", "release", "environment", "role", "action", "outcome", "stage", "code", "parts"}:
        return False
    if not isinstance(e["parts"], dict) or set(e["parts"]) != PARTS:
        return False
    if not all(type(v) is int and 0 <= v < 2**53 for v in [*(e[k] for k in NUMBERS), *e["parts"].values()]):
        return False
    return (e["environment"] == "local" and e["route"] in ROUTES
            and e["method"] in ("GET", "POST", "DELETE", "PATCH", "PUT", "HEAD", "OPTIONS", "OTHER")
            and e["stage"] in PARTS | {"complete", "input", "routing", "database", "audit", "resource"}
            and e["outcome"] in ("fault", "denied", "limited", "rejected", "ok")
            and e["role"] in (None, "owner", "admin", "employee", "agent")
            and re.fullmatch(r"[0-9a-f-]{36}", e["id"])
            and re.fullmatch(r"[A-Za-z0-9._-]{1,48}", e["release"])
            and re.fullmatch(r"[A-Z_0-9]{1,64}", e["code"])
            and (e["action"] is None or re.fullmatch(r"[a-z.]{1,64}", e["action"]))
            and all(e[k] is None or re.fullmatch("[0-9a-f]{16}", e[k]) for k in REFS))


class Monitor:
    def __init__(self):
        self.events = deque(maxlen=LIMIT)
        self.alerts = deque(maxlen=100)
        self.states = {}
        self.invalid = 0
        self.drops = 0

    def ingest(self, data, now):
        try:
            e = json.loads(data)
            if not valid(e) or not now - TTL < e["at"] <= now + 5000:
                raise ValueError
        except (ValueError, TypeError, RecursionError):
            self.invalid += 1
            return
        self.events.append(e)
        self.drops = max(self.drops, e["dropped"])
        for name, bad, threshold in [
            ("Server errors", e["status"] >= 500, 2),
            ("Slow requests", e["us"] >= BUDGET, 3),
            ("Pool pressure", e["parts"]["pool"] >= POOL, 3),
        ]:
            key = (e["release"], e["method"], e["route"], name)
            if key not in self.states and len(self.states) >= 512:
                del self.states[next(iter(self.states))]
            state = self.states.setdefault(key, dict(hits=deque(maxlen=threshold), good=0, active=None))
            state["last"] = now
            hits = state["hits"]
            if bad:
                state["good"] = 0
                hits.append(now)
                if state["active"]:
                    state["active"]["count"] += 1
                elif len(hits) == threshold and now - hits[0] <= 60_000:
                    incident = dict(kind=name, release=e["release"], method=e["method"], route=e["route"],
                                    start=hits[0], opened=now, id=e["id"], count=len(hits), recovered=None)
                    self.alerts.append(incident)
                    state["active"] = incident
            elif state["active"] and 200 <= e["status"] < 300:
                state["good"] += 1
                if state["good"] == 3:
                    state["active"]["recovered"] = now
                    state["active"] = None
                    hits.clear()
            elif state["active"]:
                state["good"] = 0

    def snapshot(self, now):
        cutoff = now - TTL
        while self.events and self.events[0]["at"] <= cutoff:
            self.events.popleft()
        while self.alerts and self.alerts[0]["opened"] <= cutoff:
            self.alerts.popleft()
        self.states = {k: v for k, v in self.states.items() if v["last"] > cutoff}
        return dict(events=[e for e in self.events if e["at"] > cutoff], alerts=list(self.alerts),
                    updated=now, dropped=self.drops, invalid=self.invalid, limit=LIMIT,
                    budget=BUDGET, pool=POOL)


def publish(root, snapshot):
    # Atomic replacement keeps an interrupted write out of the viewer.
    tmp = root / "snapshot.tmp"
    tmp.write_text("window.receive(" + json.dumps(snapshot, separators=(",", ":")) + ");")
    tmp.replace(root / "snapshot.js")


def clock():
    return time.time_ns() // 1_000_000


def main():
    os.umask(0o077)
    root = Path(tempfile.mkdtemp(prefix="oem-ops-", dir="/private/tmp"))
    serve(root, Monitor())


def serve(root, monitor):
    with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sock:
        sock.bind(str(root / "events.sock"))
        sock.settimeout(.5)
        (root / "index.html").write_bytes((HERE / "index.html").read_bytes())
        publish(root, monitor.snapshot(clock()))
        print(root, flush=True)
        last = time.monotonic()
        dirty = False
        while True:
            try:
                monitor.ingest(sock.recv(4096), clock())
                dirty = True
            except socket.timeout:
                pass
            elapsed = time.monotonic() - last
            if elapsed >= (1 if dirty else 15):
                try:
                    publish(root, monitor.snapshot(clock()))
                except OSError:
                    monitor.invalid += 1
                last, dirty = time.monotonic(), False


if __name__ == "__main__":
    main()
