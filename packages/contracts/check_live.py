"""Validate the local fixture API after browser tests. Writes only to a disposable stack."""
import argparse
import json
from http.client import HTTPConnection
from pathlib import Path
from uuid import UUID, uuid4

from jsonschema import Draft4Validator, FormatChecker
from openapi_spec_validator import validate

SPEC = json.loads(Path(__file__).with_name("openapi.json").read_text())
A = "10000000-0000-4000-8000-000000000001"
B = "10000000-0000-4000-8000-000000000002"
PRODUCTS = "/v1/products"
ORDERS = "/v1/orders"
seen = set()
covered = set()


def schema_check(value, schema):
    # The generated subset uses draft-4-compatible schemas with local references.
    root = {"components": SPEC["components"], "allOf": [schema]}
    Draft4Validator(root, format_checker=FormatChecker()).validate(value)


def check(port, method, path, expected, data=None, *, business=A, token="a", key=None):
    headers = {"Content-Type": "application/json", "X-Request-Id": "untrusted"}
    if token:
        headers["Authorization"] = "Bearer fixture-" + token
    if business:
        headers["X-Business-Id"] = business
    if key:
        headers["Idempotency-Key"] = key
    conn = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        conn.request(method, path, json.dumps(data) if data is not None else None, headers)
        res = conn.getresponse()
        assert res.status == expected, (method, path, expected, res.status)
        assert res.headers.get_content_type() == "application/json"
        body = json.loads(res.read())
        rid = res.headers["X-Request-Id"]
        assert UUID(rid).version == 4 and rid not in seen
        seen.add(rid)
        template = PRODUCTS + "/{id}" if method == "PATCH" else path.split("?")[0]
        op = SPEC["paths"].get(template, {}).get(method.lower())
        if op:
            response = op["responses"][str(expected)]
            covered.add((template, method.lower(), str(expected)))
            if data is not None and expected < 300:
                schema_check(data, op["requestBody"]["content"]["application/json"]["schema"])
        else:
            # Router and demo responses share the error contract.
            assert expected >= 400
            response = SPEC["components"]["responses"]["Error"]
        if "$ref" in response:
            response = SPEC["components"]["responses"][response["$ref"].split("/")[-1]]
        for name, definition in response["headers"].items():
            if definition.get("required") or name in res.headers:
                schema_check(res.headers[name], definition["schema"])
        schema_check(body, response["content"]["application/json"]["schema"])
        if expected >= 400:
            assert body["request_id"] == rid
            assert A not in str(body) and B not in str(body)
        if expected == 405:
            assert "GET" in res.headers["Allow"]
        return body, res.headers.get("X-Next-Cursor")
    finally:
        conn.close()


def run(port):
    validate(SPEC)
    for method, path in [("GET", PRODUCTS), ("POST", PRODUCTS),
                         ("PATCH", PRODUCTS + "/" + str(uuid4())), ("POST", ORDERS)]:
        check(port, method, path, 401, {}, token=None)
        check(port, method, path, 400, {}, business=None)
        payload = {"items": [{"product_id": str(uuid4()), "quantity": 1}]} if path == ORDERS else {
            "name": "Denied", "slug": "denied"}
        check(port, method, path, 403, payload, business=B, key=str(uuid4()))

    for query in ("limit=0", "limit=101", "limit=1&limit=2", "cursor=bad", "unknown=1"):
        check(port, "GET", PRODUCTS + "?" + query, 400)
    check(port, "GET", "/v1/dev/businesses/bad", 400)
    check(port, "GET", "/v1/missing", 404)
    check(port, "DELETE", PRODUCTS, 405)
    check(port, "POST", PRODUCTS, 400, {})
    check(port, "PATCH", PRODUCTS + "/bad", 400, {"name": "Test"})
    check(port, "PATCH", PRODUCTS + "/" + str(uuid4()), 404, {"name": "Test"})

    prefix = "contract-" + uuid4().hex
    created = []
    for i in range(26):
        product = {"name": "Fixture", "slug": f"{prefix}-{i}"}
        saved, _ = check(port, "POST", PRODUCTS, 201, product)
        created.append(saved["id"])
    check(port, "POST", PRODUCTS, 409, product)
    target = PRODUCTS + "/" + created[0]
    check(port, "PATCH", target, 409, {"slug": product["slug"]})
    check(port, "PATCH", target, 200, {"name": "Renamed"})
    rows, cursor = check(port, "GET", PRODUCTS, 200)
    assert len(rows) == 25 and cursor == rows[-1]["id"]
    # Changing the last returned slug cannot shift the page boundary.
    changed = rows[-1]
    check(port, "PATCH", PRODUCTS + "/" + changed["id"], 200, {"slug": prefix + "-boundary"})
    while cursor:
        page, after = check(port, "GET", PRODUCTS + "?limit=7&cursor=" + cursor, 200)
        assert 0 < len(page) <= 7 and page[0]["id"] > cursor
        if after:
            assert len(page) == 7 and page[-1]["id"] == after
        rows.extend(page)
        cursor = after
    ids = [row["id"] for row in rows]
    assert ids == sorted(set(ids)) and set(created) <= set(ids)
    check(port, "PATCH", PRODUCTS + "/" + changed["id"], 200, {"slug": changed["slug"]})
    empty, after = check(port, "GET", PRODUCTS + "?cursor=" + ids[0], 200, token="b", business=B)
    assert empty == [] and after is None

    key = str(uuid4())
    draft = {"items": [{"product_id": "40000000-0000-4000-8000-000000000001", "quantity": 1}]}
    check(port, "POST", ORDERS, 400, draft)
    check(port, "POST", ORDERS, 404, {"items": [{"product_id": created[0], "quantity": 1}]}, key=key)
    check(port, "POST", ORDERS, 201, draft, key=key)
    draft["items"][0]["quantity"] = 2
    check(port, "POST", ORDERS, 409, draft, key=key)
    expected = {(path, method, status) for path, ops in SPEC["paths"].items()
                for method, op in ops.items() for status in op["responses"] if status != "500"}
    assert expected <= covered, expected - covered
    print(f"Verified {len(seen)} responses and {len(covered)} documented operation/status pairs")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without Python optimization")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--disposable-port", required=True, type=int)
    run(parser.parse_args().disposable_port)
