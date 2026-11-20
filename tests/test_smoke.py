"""End-to-end check on the local Viber profile; skipped where there is none."""
import json
import os
import subprocess
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CLI = os.path.join(ROOT, 'bin', 'viberdb')
HAVE = os.path.isfile(os.path.expanduser('~/.ViberPC/config.db')) and os.path.isdir('/opt/viber/plugins')


@unittest.skipUnless(HAVE, 'no local Viber profile')
class SmokeTest(unittest.TestCase):
    def run_cli(self, *args):
        r = subprocess.run([CLI, '--format', 'json'] + list(args), capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    def test_info_and_chats(self):
        info = json.loads(self.run_cli('info'))
        self.assertIn(info['key_scheme'], ('machine-id', 'username', 'explicit'))
        chats = [json.loads(l) for l in self.run_cli('chats', '--limit', '3').splitlines()]
        self.assertTrue(chats)
        msgs = [json.loads(l) for l in self.run_cli('messages', str(chats[0]['id']), '--last', '2').splitlines()]
        self.assertTrue(all('sender' in m for m in msgs))


if __name__ == '__main__':
    unittest.main()
