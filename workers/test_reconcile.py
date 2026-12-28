import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from workers import reconcile as worker


class Delivery(unittest.TestCase):
    def test_restart(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'worker.json'
            state = {}
            messages = []
            def checkpoint():
                worker.save(path, state)

            def partial(message):
                if messages:
                    raise OSError('offline')
                messages.append(message)

            def scan(full):
                return dict(repairs=int(full), critical=['invoice:private', 'unbound:private'])

            worker.tick(state, 0, scan, partial, checkpoint)
            state = json.loads(path.read_text())
            self.assertEqual(len(state['pending']), 2)
            worker.tick(state, 900, scan, messages.append, checkpoint)
            self.assertEqual(len(set(messages)), 3)
            self.assertEqual(len(messages), 3)
            self.assertNotIn('private', str(messages))
            self.assertIn('1 repairs', messages[-1])
            self.assertEqual(json.loads(path.read_text())['pending'], [])
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)

    def test_transitions(self):
        state, messages = {}, []
        for i, issues in enumerate([[], [], ['secret'], None, None, ['secret'], [], ['secret']]):
            worker.tick(state, 86400*i, lambda full: dict(repairs=0, critical=issues), messages.append)
        self.assertEqual([m.split(' · ')[1] for m in messages],
                         ['critical', 'critical', 'resolved', 'resolved', 'critical'])
        self.assertNotIn('secret', str(messages))
        self.assertEqual(messages[0], messages[-1])

    @patch.dict(os.environ, {'APP_ENV':'local','OEM_SLACK_KEYCHAIN':'1','OEM_API_BINARY':'demo'}, clear=True)
    def test_keychain_scope(self):
        with patch.object(worker, 'read_sandbox_keychain', return_value='invalid'):
            with self.assertRaises(ValueError):
                worker.load_sandbox_hook()
        os.environ['OEM_SLACK_WEBHOOK'] = 'hidden'
        with patch.object(worker.subprocess, 'run') as command:
            command.return_value.stdout = '{}'
            worker.scan(False)
            self.assertNotIn('OEM_SLACK_WEBHOOK', command.call_args.kwargs['env'])


class Routing(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / 'state'
        self.posts = []

    def step(self, hour, minute=0, issues=(), repairs=0, failed=None):
        state = json.loads(self.path.read_text()) if self.path.exists() else {}
        def send(channel, message):
            if channel == failed:
                raise OSError('offline')
            self.posts.append((channel, message))
        now = worker.datetime(2026, 12, 27 + hour//24, hour%24, minute).timestamp()
        worker.tick(state, now, lambda full: dict(critical=list(issues), repairs=repairs),
                    send, lambda: worker.save(self.path, state), route_path=self.path)
        return state

    def test_ack_and_reopen(self):
        issue = ['invoice:private']
        self.step(23, issues=issue, repairs=2)
        channel, message = self.posts[0]
        self.assertEqual(channel, 'alerts')
        self.assertNotIn('private', message)
        token = message.split()[-1]
        worker.acknowledge(self.path, token)
        self.step(23, 15, issue)
        self.step(23, 30)
        self.assertEqual(len(self.posts), 1)
        self.step(32)
        self.assertIn('resolved', self.posts[1][1])
        self.assertEqual(self.posts[2][0], 'daily-briefing')
        self.step(33, issues=issue)
        self.assertNotIn(token, self.posts[-1][1])
        with self.assertRaises(ValueError):
            worker.acknowledge(self.path, token)
        self.step(33, 14, issue)
        self.assertEqual(len(self.posts), 4)
        self.step(33, 15, issue)
        self.step(33, 30, issue)
        self.assertEqual(len(self.posts), 5)
        self.assertIn('still open', self.posts[-1][1])

    def test_failure_isolated(self):
        issues = ['scan-failed']
        self.step(7, repairs=2)
        self.step(8, issues=issues, failed='daily-briefing')
        self.step(8, 15, issues, failed='alerts')
        self.step(8, 30, issues)
        self.assertEqual([k for k, v in self.posts], ['alerts','daily-briefing','alerts'])
        self.assertIn('2 repairs', self.posts[1][1])
        self.step(9)
        self.step(32)
        self.assertEqual(len(self.posts), 4)

    @patch.dict(os.environ, {'APP_ENV':'local'}, clear=True)
    def test_destination(self):
        def fake(key):
            return 'https://hooks.slack.com/services/T0CVASHK7C2/' + key + '/fixture'
        with patch.object(worker, 'read_sandbox_keychain', side_effect=fake), patch.object(worker, 'post') as post:
            send = worker.routed_sender()
            for route in ('alerts','daily-briefing'):
                send(route, 'test')
                post.assert_called_with(fake(route), 'test')
