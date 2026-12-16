import json
import unittest
from uuid import uuid4
from collect import LIMIT, PARTS, TTL, Monitor


class CollectorTest(unittest.TestCase):
    def setUp(self):
        self.m = Monitor()
        self.now = 2 * TTL

    def record(self, **updates):
        event = dict(id=str(uuid4()), at=self.now, release="test", environment="local",
                     method="POST", route="/v1/products", status=201, code="OK",
                     role="owner", action="catalog.edit", outcome="ok", stage="complete",
                     us=50, busy=0, capacity=5, dropped=0, actor=None, tenant=None,
                     retry=None, target=None, delegator=None, parts=dict.fromkeys(PARTS, 0))
        event.update(updates)
        self.m.ingest(json.dumps(event), self.now)
        self.now += 1

    def test_no_arbitrary_payloads(self):
        for update in (dict(body="private"), dict(route="/v1/products?private"),
                       dict(actor="private@example.invalid"), dict(code="<script>"),
                       dict(method="unexpected"), dict(parts={"sql": 20})):
            self.record(**update)
        self.m.ingest(b"{", self.now)
        self.assertEqual(self.m.invalid, 7)
        self.assertFalse(self.m.events)

    def test_business_requires_verified_scope(self):
        business_id = str(uuid4())
        self.record(business_id=business_id, business_name="Outside")
        self.record(business_name="No ID")
        self.record(tenant="a"*16, business_id="bad", business_name="Invalid")
        self.record(tenant="a"*16, business_id=business_id, business_name="Cedar & Co.")
        self.assertEqual(self.m.invalid, 3)
        self.assertEqual(self.m.events[0]["business_name"], "Cedar & Co.")

    def test_bounds_and_expiry(self):
        for _ in range(LIMIT + 5):
            self.record(status=500, outcome="fault")
        self.assertEqual(len(self.m.events), LIMIT)
        self.assertEqual(len(self.m.alerts), 1)
        snap = self.m.snapshot(self.now + TTL)
        self.assertFalse(snap["events"] or snap["alerts"] or self.m.states)

    def test_deduplication_and_recovery(self):
        for _ in range(5):
            self.record(status=403, outcome="denied")
        self.assertFalse(self.m.alerts)
        self.record(status=500, outcome="fault")
        self.now += 61000
        self.record(status=500, outcome="fault")
        self.record(status=500, outcome="fault", release="another")
        self.assertFalse(self.m.alerts)
        for _ in range(4):
            self.record(status=500, outcome="fault")
        self.assertEqual(len(self.m.alerts), 1)
        self.assertEqual(self.m.alerts[0]["count"], 5)
        self.record()
        self.record(status=403, outcome="denied")
        self.record()
        self.record()
        self.assertIsNone(self.m.alerts[0]["recovered"])
        self.record()
        self.assertIsNotNone(self.m.alerts[0]["recovered"])


if __name__ == "__main__":
    unittest.main()
