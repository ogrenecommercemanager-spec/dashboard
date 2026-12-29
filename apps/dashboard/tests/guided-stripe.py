#!/usr/bin/env python3
"""Loopback launch drill only. No Stripe client or network."""
from pathlib import Path
import json
import sys

state = Path(sys.argv[2])
args = sys.argv[5:]
if args[:2] == ['accounts', 'create']:
    account = 'acct_' + args[-1].removeprefix('oem-sandbox-').replace('-', '')
    state.write_text(account)
elif args[:2] == ['account_links', 'create']:
    account = json.loads(args[-1])['account']
    retry = state.with_suffix('.retry')
    if not retry.exists():
        retry.touch()
        sys.exit(1)
    print(json.dumps(dict(account=account, object='v2.core.account_link',
                          livemode=False, url='https://connect.stripe.com/local-fixture')))
    sys.exit()
elif args[:2] == ['accounts', 'retrieve']:
    account = args[2]
else:
    sys.exit(1)
status = 'restricted' if state.with_suffix('.hold').exists() else 'active'
caps = dict(card_payments=dict(status=status), stripe_balance=dict(payouts=dict(status=status)))
print(json.dumps(dict(id=account, object='v2.core.account', livemode=False, closed=False,
                      configuration=dict(merchant=dict(capabilities=caps)))))
