import contextlib
import io
import json
import os
import subprocess
import tempfile
import unittest
from unittest import mock

from tests.fixtures import make_db
from viberdb import cli
from viberdb.data import Data

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CLI = os.path.join(ROOT, 'bin', 'viberdb')


def run_main(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        rc = cli.main(list(argv))
    return rc, out.getvalue(), err.getvalue()


class CliTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.db = make_db(os.path.join(self.tmp.name, 'plain.db'), [('hi', None, None)])

    def tearDown(self):
        self.tmp.cleanup()

    def test_info_with_plain_copy(self):
        rc, out, err = run_main('--plain', self.db, '--profile', os.path.join(self.tmp.name, 'none'),
                                '--format', 'json', 'info')
        self.assertEqual(rc, 0, err)
        info = json.loads(out)
        self.assertEqual((info['plain'], info['events'], info['chats']), (self.db, 1, 1))
        self.assertNotIn('error', info)

    def test_closed_pipe_is_not_an_error(self):
        many = 'with recursive n(i) as (select 1 union all select i + 1 from n limit 300000) select i from n'
        p = subprocess.Popen([CLI, '--plain', self.db, 'sql', many], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE)
        p.stdout.readline()
        p.stdout.close()  # like `| head -1`
        err = p.stderr.read()
        p.stderr.close()
        self.assertEqual((p.wait(), err), (0, b''))

    def test_attachments_missing_copies_nothing(self):
        downloads = os.path.join(self.tmp.name, 'ViberDownloads')
        os.makedirs(downloads)
        with open(os.path.join(downloads, 'a.jpg'), 'w') as f:
            f.write('jpg')
        db = make_db(os.path.join(self.tmp.name, 'files.db'), [
            ('', {'fileInfo': {'FileName': 'a.jpg'}}, '/elsewhere/a.jpg'),
            ('', {'fileInfo': {'FileName': 'b.jpg'}}, '/elsewhere/b.jpg')])
        prof = mock.Mock(downloads_dirs=lambda: [downloads])
        acc = {'id': '375000000001', 'dir': os.path.join(self.tmp.name, 'acc')}
        data = Data(db)
        copy_to = os.path.join(self.tmp.name, 'out')
        with mock.patch.object(cli, 'open_data', return_value=(data, prof, acc, db, {})):
            rc, out, err = run_main('--format', 'json', 'attachments', '10', '--missing', '--copy-to', copy_to)
        data.con.close()
        self.assertEqual(rc, 0, err)
        self.assertEqual([json.loads(l)['file_name'] for l in out.splitlines()], ['b.jpg'])
        self.assertEqual(os.listdir(copy_to), [])
        self.assertIn('files 1, thumbnails only 0, missing 1', err)


if __name__ == '__main__':
    unittest.main()
