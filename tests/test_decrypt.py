import os
import sqlite3
import stat
import subprocess
import tempfile
import unittest
from unittest import mock

from viberdb import decrypt


def mode(path):
    return stat.S_IMODE(os.stat(path).st_mode)


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.src = os.path.join(self.tmp.name, 'viber.db')
        self.dest = os.path.join(self.tmp.name, 'snap')
        os.mkdir(self.dest)
        with open(self.src, 'w') as f:
            f.write('db')

    def tearDown(self):
        self.tmp.cleanup()

    def test_state_sees_changes_within_a_second(self):
        os.utime(self.src, ns=(0, 1_000_000_000))
        before = decrypt.source_state(self.src)
        os.utime(self.src, ns=(0, 1_000_000_500))
        self.assertNotEqual(decrypt.source_state(self.src), before)

    def test_copy_is_repeated_while_the_source_changes(self):
        states = iter([{'db': [1, 1]}, {'db': [1, 2]}, {'db': [1, 2]}, {'db': [1, 2]}])
        with mock.patch.object(decrypt, 'source_state', side_effect=lambda p: next(states)), \
                mock.patch.object(decrypt.time, 'sleep'):
            snap, state = decrypt.snapshot(self.src, self.dest)
        self.assertEqual((snap, state), (os.path.join(self.dest, 'viber.db'), {'db': [1, 2]}))

    def test_gives_up_when_the_source_keeps_changing(self):
        counter = iter(range(100))
        with mock.patch.object(decrypt, 'source_state', side_effect=lambda p: {'db': [1, next(counter)]}), \
                mock.patch.object(decrypt.time, 'sleep'):
            with self.assertRaises(decrypt.DecryptError):
                decrypt.snapshot(self.src, self.dest)

    def test_wal_of_an_earlier_attempt_is_not_kept(self):
        with open(os.path.join(self.dest, 'viber.db-wal'), 'w') as f:
            f.write('stale')
        decrypt.snapshot(self.src, self.dest)
        self.assertEqual(sorted(os.listdir(self.dest)), ['viber.db'])


class RunHelperTest(unittest.TestCase):
    def test_files_of_the_helper_are_private(self):
        with tempfile.TemporaryDirectory() as d:
            out = os.path.join(d, 'plain.db')
            r = decrypt.run_helper('/bin/sh', d, ['-c', 'echo "$VIBER_HEXKEY" > "$0"', out], 'ff')
            self.assertEqual(r.returncode, 0, r.stderr)
            with open(out) as f:
                self.assertEqual(f.read(), 'ff\n')
            self.assertEqual(mode(out), 0o600)


class DecryptTest(unittest.TestCase):
    """decrypt() with the native helper replaced by a fake that writes (or half-writes) the plain copy."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.cache = os.path.join(self.tmp.name, 'cache', 'viberdb')
        acc_dir = os.path.join(self.tmp.name, 'profile', '375000000001')
        os.makedirs(acc_dir)
        self.account = {'id': '375000000001', 'db': os.path.join(acc_dir, 'viber.db'), 'timestamp': 1}
        with open(self.account['db'], 'w') as f:
            f.write('encrypted')
        self.calls = []
        patches = [mock.patch.object(decrypt, 'CACHE', self.cache),
                   mock.patch.object(decrypt, 'helper', return_value='viber_see'),
                   mock.patch.object(decrypt, 'find_key', return_value=('explicit', 'ff')),
                   mock.patch.object(decrypt, 'run_helper', side_effect=self.fake_helper)]
        for p in patches:
            p.start()
            self.addCleanup(p.stop)
        self.export_rc = 0

    def tearDown(self):
        self.tmp.cleanup()

    def fake_helper(self, exe, viber_dir, args, hexkey):
        self.calls.append(args[0])
        con = sqlite3.connect(args[2])
        con.execute('create table Events(EventID INT, ChatID INT, TimeStamp INT)')
        con.commit()
        con.close()
        return subprocess.CompletedProcess(args, self.export_rc, '', 'viber_see: commit: disk full')

    def run_decrypt(self, **kw):
        return decrypt.decrypt(mock.Mock(), self.account, viber_dir='/opt/viber', **kw)

    def test_failed_export_leaves_no_plain_data(self):
        self.export_rc = 4
        out = os.path.join(self.tmp.name, 'out', 'plain.db')
        os.makedirs(os.path.dirname(out))
        with self.assertRaises(decrypt.DecryptError):
            self.run_decrypt(out=out)
        self.assertEqual(os.listdir(os.path.dirname(out)), [])

    def test_cache_is_private_even_if_created_by_another_command(self):
        os.makedirs(self.cache, mode=0o755)
        os.chmod(self.cache, 0o755)
        path, meta = self.run_decrypt()
        self.assertEqual((mode(self.cache), mode(path), meta['cached']), (0o700, 0o600, False))

    def test_cache_is_reused_and_a_damaged_meta_is_redone(self):
        self.run_decrypt()
        self.assertTrue(self.run_decrypt()[1]['cached'])
        with open(os.path.join(self.cache, '375000000001.db.json'), 'w') as f:
            f.write('{broken')
        self.assertFalse(self.run_decrypt()[1]['cached'])
        self.assertEqual(self.calls, ['export', 'export'])


if __name__ == '__main__':
    unittest.main()
