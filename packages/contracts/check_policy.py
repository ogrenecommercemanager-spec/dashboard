"""Review gate for the local Axum router, OpenAPI and versioned role fixture."""
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]

# Alternatives describe different request shapes, never a fallback permission.
# Identity operations act on the authenticated subject, irrespective of store.
ROUTES = {
    "POST /v1/onboarding/launch": "ownership.manage",
    "GET /v1/onboarding/catalog-drafts": "ownership.manage",
    "POST /v1/onboarding/catalog-drafts": "ownership.manage",
    "POST /v1/onboarding/challenge": "identity",
    "POST /v1/onboarding/start": "identity",
    "GET /v1/onboarding/state": "ownership.manage",
    "POST /v1/onboarding/steps/{step}/complete": "ownership.manage",
    "GET /v1/storefronts/recovery": "storefront.restore",
    "POST /v1/storefronts/recovery": "storefront.restore",
    "POST /v1/domains": "domains.manage",
    "POST /v1/storefronts": "storefront.provision",
    "POST /v1/notifications/ios": "orders.fulfill",
    "GET /v1/orders/{id}/fulfillment": "orders.fulfill",
    "POST /v1/orders/{id}/fulfillment": "orders.fulfill",
    "GET /v1/products/{id}/inventory": "inventory.adjust",
    "PATCH /v1/products/{id}/inventory": "inventory.adjust",
    "POST /v1/trial/extensions": "pricing.operator",
    "GET /v1/billing/monthly": "payments.settings",
    "POST /v1/billing/monthly": "payments.settings",
    "GET /v1/billing/setup": "payments.settings",
    "POST /v1/billing/setup": "payments.settings",
    "POST /v1/refunds": "payments.settings",
    "POST /v1/statements": "payments.settings pricing.operator",
    "POST /v1/merchant-transfers": "pricing.operator",
    "POST /v1/checkout": "payments.settings",
    "POST /v1/billing/webhooks": "stripe.signature",
    "POST /v1/checkout/webhooks": "stripe.signature",
    "GET /v1/pricing": "payments.settings pricing.operator",
    "POST /v1/pricing": "payments.settings pricing.operator",
    "GET /v1/stripe/status": "payments.settings",
    "POST /v1/stripe/onboarding-link": "payments.settings",
    "POST /v1/payments/webhooks": "stripe.signature",
    "GET /v1/me": "identity",
    "DELETE /v1/me": "identity",
    "GET /v1/businesses": "identity",
    "POST /v1/businesses": "identity",
    "POST /v1/invitations/accept": "verified-recipient",
    "GET /v1/products": "catalog.edit",
    "POST /v1/products": "catalog.edit catalog.price",
    "PATCH /v1/products/{id}": "catalog.edit catalog.price",
    "POST /v1/orders": "orders.draft",
    "GET /v1/invitations": "staff.invite.employee",
    "POST /v1/invitations": "staff.invite.employee staff.invite.admin staff.invite.catalog_only",
    "GET /v1/memberships": "staff.list",
    "PATCH /v1/memberships/{id}": "staff.change",
    "DELETE /v1/memberships/{id}": "staff.remove.employee staff.remove.admin staff.remove.catalog_only",
    "GET /v1/agent-reviews": "agents.manage",
    "POST /v1/agent-reviews": "agents.manage",
    "GET /v1/agent-grants": "agents.manage",
    "POST /v1/agent-grants": "agents.manage",
    "DELETE /v1/agent-grants/{id}": "agents.manage",
    "POST /v1/agent-mode": "agents.manage",
    "POST /v1/agent/description-drafts": "description.draft",
    "GET /v1/ownership": "ownership.manage",
    "POST /v1/ownership": "ownership.manage",
}
EXCEPTIONS = {"GET /healthz", "GET /readyz", "POST /v1/dev/seed-business",
              "GET /v1/dev/businesses/{id}"}
ACCOUNT = {"identity", "verified-recipient"}
AGENT = "description.draft"
COMMON = {"catalog.edit", "orders.fulfill"}
MANAGERS = COMMON | {"orders.draft", "staff.invite.employee", "staff.list", "staff.remove.employee"}
ROLES = {
    "catalog_only": {"catalog.edit"},
    "employee": COMMON,
    "admin": MANAGERS,
    "owner": MANAGERS | {"inventory.adjust", "catalog.price", "staff.invite.admin", "staff.change",
                         "staff.remove.admin", "staff.invite.catalog_only", "staff.remove.catalog_only", "agents.manage", "ownership.manage", "storefront.provision", "storefront.restore", "domains.manage", "payments.settings"},
}


def same(label, actual, expected):
    if actual != expected:
        raise ValueError(f"{label} needs review: extra={actual - expected}, missing={expected - actual}")


def inventory(source):
    # Accept only the reviewed literal .route(path, method(handler).method(...))
    # form. Stop on unfamiliar composition rather than silently skipping it.
    if re.search(r'\.(?:nest|nest_service|merge|route_service|fallback|fallback_service)\s*\(', source):
        raise ValueError("Review router composition before extending the inventory")
    result = set()
    for part in re.split(r'\.route\s*\(', source)[1:]:
        path = re.match(r'\s*"([^"]+)"\s*,\s*', part)
        if not path:
            raise ValueError("Expected a literal route")
        rest = part[path.end():]
        while True:
            method = re.match(r'(?:axum::routing::)?(get|post|patch|delete|put|options|head)\([^()]+\)', rest)
            if not method:
                raise ValueError("Review handler registration for " + path[1])
            key = method[1].upper() + " " + path[1]
            if key in result:
                raise ValueError("Duplicate registration " + key)
            result.add(key)
            rest = rest[method.end():].lstrip()
            if re.match(r',?\s*\)', rest):
                break
            if not rest.startswith("."):
                raise ValueError("Unsupported routing syntax for " + key)
            rest = rest[1:]
    return result


PUBLIC_OPERATIONS = {"GET /v1/storefront/product": "getPublicProduct",
                     "POST /v1/cart": "reviewCart", "POST /v1/cart/drafts": "confirmCart"}
PUBLIC = set(PUBLIC_OPERATIONS)


def validate_policy():
    source = "\n".join(file.read_text() for file in sorted((ROOT / "api/src").rglob("*.rs")))
    same("Axum", inventory(source), set(ROUTES) | PUBLIC | EXCEPTIONS)
    paths = json.loads((ROOT / "packages/contracts/openapi.json").read_text())["paths"]
    ops = {method.upper()+" "+path: op for path, methods in paths.items() for method, op in methods.items()}
    same("OpenAPI", set(ops), set(ROUTES) | PUBLIC)
    fixture = json.loads((ROOT / "api/src/team/policy-v1.json").read_text())
    same("Roles", set(fixture), set(ROLES))
    for role, actions in ROLES.items():
        same(role, set(fixture[role]), actions)
    actions = {action for rule in ROUTES.values() for action in rule.split()}
    same("Capabilities", actions - ACCOUNT - {AGENT, "stripe.signature", "pricing.operator"}, ROLES["owner"])
    for route, op in ops.items():
        scope = [p for p in op["parameters"] if p["name"].lower() == "x-business-id"]
        if route in PUBLIC:
            if scope or op.get("security") != [] or op["operationId"] != PUBLIC_OPERATIONS[route]:
                raise ValueError("Unexpected public listing contract")
            continue
        if ROUTES[route] == "stripe.signature":
            if scope or op.get("security") != [{"stripeSignature": []}] or "401" not in op["responses"]:
                raise ValueError("Missing signed provider boundary")
            continue
        if ROUTES[route] in ACCOUNT:
            if scope:
                raise ValueError("Unexpected business scope on " + route)
        elif len(scope) != 1 or scope[0]["in"] != "header" or not scope[0].get("required"):
            raise ValueError("Missing mandatory business header on " + route)
        scheme = "agentBearer" if ROUTES[route] == AGENT else "bearer"
        if op.get("security") != [{scheme: []}] or "401" not in op["responses"]:
            raise ValueError("Missing authentication contract on " + route)


if __name__ == "__main__":
    validate_policy()
    print(f"Reviewed {len(ROUTES) + len(PUBLIC)} API operations and {len(EXCEPTIONS)} infrastructure/demo operations")
