"""One trusted local scope per service instance and state file. No merchant-facing listener."""
from datetime import datetime
import secrets
import sys
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time


def notify(message):
    url=os.environ.get('OEM_SLACK_WEBHOOK','')
    if not url:
        print(message,flush=True)
        return
    post(url, message)


def post(url, message):
    if not re.fullmatch(r'https://hooks\.slack\.com/services/[A-Za-z0-9_-]+/[A-Za-z0-9_-]+/[A-Za-z0-9_-]+',url):
        raise ValueError('Invalid Slack endpoint')
    connection=http.client.HTTPSConnection('hooks.slack.com',timeout=8)
    try:
        connection.request('POST',url.removeprefix('https://hooks.slack.com'),
                           json.dumps({'text':message}),{'Content-Type':'application/json'})
        if connection.getresponse().status!=200:
            raise RuntimeError('Slack delivery failed')
    finally:
        connection.close()


def scan(full,expiry_only=False):
    env={k:v for k,v in os.environ.items() if k!='OEM_SLACK_WEBHOOK'}
    if expiry_only:
        env['OEM_EXPIRY_ONLY']='1'
    result=subprocess.run([env['OEM_API_BINARY'],'reconcile'],env=dict(env,OEM_FULL=str(int(full))),
                          capture_output=True,text=True,timeout=840,check=True)
    return json.loads(result.stdout.splitlines()[-1])


CATEGORIES = {'unbound', 'unverified', 'unconfirmed', 'invoice-scope',
              'invoice', 'paid-suspended', 'scan-failed'}


def read_sandbox_keychain(channel="sandbox"):
    import ctypes as c
    security = c.CDLL('/System/Library/Frameworks/Security.framework/Security')
    service, account = b'OEM_SLACK_WEBHOOK', ('OEM-' + channel).encode()
    size, data = c.c_uint32(), c.c_void_p()
    status = security.SecKeychainFindGenericPassword(
        None, len(service), service, len(account), account,
        c.byref(size), c.byref(data), None)
    if status:
        raise RuntimeError(f'Keychain read failed ({status})')
    try:
        return c.string_at(data, size.value).decode()
    finally:
        security.SecKeychainItemFreeContent(None, data)


def load_sandbox_hook():
    if os.environ.get('OEM_SLACK_KEYCHAIN') != '1':
        return
    if os.environ.get('APP_ENV') != 'local' or os.environ.get('OEM_SLACK_WEBHOOK'):
        raise ValueError('Keychain mode requires local environment and no webhook override')
    secret = read_sandbox_keychain()
    if not re.fullmatch(r'https://hooks\.slack\.com/services/T0CVASHK7C2/[A-Za-z0-9_-]+/[A-Za-z0-9_-]+', secret):
        raise ValueError('Invalid OEM sandbox webhook')
    os.environ['OEM_SLACK_WEBHOOK'] = secret


def save(path, state):
    with tempfile.NamedTemporaryFile('w', dir=path.parent, delete=False) as f:
        tmp = Path(f.name)
        try:
            json.dump(state, f)
            f.flush()
            os.fsync(f.fileno())
            tmp.replace(path)
        finally:
            tmp.unlink(missing_ok=True)


def routed_sender():
    if (os.environ.get('APP_ENV') != 'local' or os.environ.get('OEM_SLACK_WEBHOOK')
            or os.environ.get('OEM_SLACK_KEYCHAIN') == '1'):
        raise ValueError('Use routed mode alone in the local sandbox')
    hooks = {key: read_sandbox_keychain(key) for key in ('alerts', 'daily-briefing')}
    if len(set(hooks.values())) != 2 or not all(
            re.fullmatch(r'https://hooks\.slack\.com/services/T0CVASHK7C2/[A-Za-z0-9_-]+/[A-Za-z0-9_-]+', url)
            for url in hooks.values()):
        raise ValueError('Expected two distinct OEM hooks')
    return lambda channel, message: post(hooks[channel], message)


def acknowledge(path, token):
    if not re.fullmatch('[a-f0-9]{16}', token):
        raise ValueError('Invalid incident ID')
    active = json.loads(path.read_text()).get('incidents', {})
    if not any(x['id'] == token and 'sent' in x for x in active.values()):
        raise ValueError('No matching delivered incident')
    path.with_name(path.name + '.ack-' + token).touch(mode=0o600)


def dispatch(state, now, path, send, checkpoint):
    # Acknowledgements are local files so the operator never rewrites running state.
    active = state['incidents']
    for incident in active.values():
        token = incident['id']
        marker = path.with_name(path.name + '.ack-' + token)
        if marker.exists():
            incident['ack'] = True
            checkpoint()
            marker.unlink(missing_ok=True)
    def deliver(channel, text):
        try:
            send(channel, text)
            return True
        except (ValueError, RuntimeError, OSError, http.client.HTTPException):
            print('Pending delivery to ' + channel, flush=True)
            return False

    for issue, incident in active.items():
        if 'sent' not in incident:
            if deliver('alerts', incident['message']):
                incident['sent'] = now
                checkpoint()
        elif (not incident.get('ack') and not incident.get('reminded')
              and now >= incident['sent'] + 900):
            reminder = incident['message'].replace(' · critical · ', ' · still open · ')
            if deliver('alerts', reminder):
                incident['reminded'] = True
                checkpoint()

    local = datetime.fromtimestamp(now)
    if not 8 <= local.hour < 22:
        return
    for text in list(state['resolved']):
        if deliver('alerts', text):
            state['resolved'].remove(text)
            checkpoint()
    today = local.date().isoformat()
    if state.get('briefed') != today:
        count = state['count']
        if count and not deliver('daily-briefing',
                f'OEM sandbox · {count} repairs or fulfillment tasks · {len(active)} open issues'):
            return
        state.update(briefed=today, count=0)
        checkpoint()


def route_tick(state, now, current, previous, path, send, checkpoint):
    active = state.setdefault('incidents', {})
    resolved = state.setdefault('resolved', [])
    for issue in sorted(previous - current):
        incident = active.pop(issue, None)
        if incident:
            if 'sent' not in incident:
                resolved.append(incident['message'].replace(' · critical · ', ' · missed incident · '))
            resolved.append(incident['message'].replace(' · critical · ', ' · resolved · '))
    for issue in sorted(current - active.keys()):
        category = issue.partition(':')[0]
        if category not in CATEGORIES:
            category = 'unknown'
        token = secrets.token_hex(8)
        active[issue] = dict(id=token, message=f'OEM sandbox · critical · {category} · incident {token}')
    checkpoint()
    dispatch(state, now, path, send, checkpoint)


def tick(state,now,run=scan,send=notify,checkpoint=lambda: None, *, route_path=None):
    day=int(now//86400)
    full=state.get('day')!=day
    try:
        result = run(full)
        repairs = result['repairs']
        issues = result['critical']
        if (type(repairs) is not int or repairs < 0 or not isinstance(issues, list)
                or not all(isinstance(x, str) for x in issues)):
            raise ValueError('Invalid scan result')
        current = set(issues)
    except (OSError, subprocess.SubprocessError, ValueError, IndexError, KeyError, TypeError):
        # An unavailable provider cannot establish recovery.
        current = set(state.get('issues', [])) | {'scan-failed'}
        repairs = 0
        full = False
    previous = set(state.get('issues', []))
    if route_path is not None:
        state['issues'] = sorted(current)
        state['count'] = state.get('count', 0) + repairs
        if full:
            state['day'] = day
        route_tick(state, now, current, previous, route_path, send, checkpoint)
        return
    queue = state.setdefault('pending', [])
    for level, changed in [('critical', current - previous), ('resolved', previous - current)]:
        for issue in sorted(changed):
            ref = hashlib.sha256(issue.encode()).hexdigest()[:12]
            category = issue.partition(':')[0]
            if category not in CATEGORIES:
                category = 'unknown'
            queue.append(f"OEM sandbox · {level} · {category} · review {ref}")
    state['issues'] = sorted(current)
    state['count'] = state.get('count', 0) + repairs
    if full:
        if state['count']:
            queue.append(f"OEM sandbox · daily · {state['count']} repairs or fulfillment tasks · {len(current)} open issues")
        state.update(day=day, count=0)
    checkpoint()
    while queue:
        try:
            send(queue[0])
        except (ValueError, RuntimeError, OSError, http.client.HTTPException):
            print('Delivery failed. Pending for next interval.', flush=True)
            break
        queue.pop(0)
        checkpoint()


def main():
    path=Path(os.environ['OEM_RECONCILE_STATE'])
    state=json.loads(path.read_text()) if path.exists() else {}
    if len(sys.argv) == 3 and sys.argv[1] == '--ack':
        acknowledge(path, sys.argv[2])
        return
    if len(sys.argv) != 1:
        raise SystemExit('Expected no arguments or --ack INCIDENT_ID')
    routed = os.environ.get('OEM_SLACK_ROUTED') == '1'
    if state and ('incidents' in state) != routed:
        raise SystemExit('Use a dedicated state file for each routing mode')
    if routed:
        sender = routed_sender()
    else:
        load_sandbox_hook()
        sender = notify
    while True:
        start=time.monotonic()
        tick(state, time.time(), send=sender, checkpoint=lambda: save(path, state),
             route_path=path if routed else None)
        if os.environ.get('OEM_RECONCILE_ACCOUNT'):
            for n in range(1,15):
                remaining=60*n-(time.monotonic()-start)
                if remaining<=0:
                    continue
                time.sleep(remaining)
                try:
                    scan(False,True)
                except (OSError,subprocess.SubprocessError,ValueError,IndexError):
                    print("Expiry sweep failed. Stock stays held.",flush=True)
        time.sleep(max(0,900-(time.monotonic()-start)))


if __name__=='__main__':
    main()
