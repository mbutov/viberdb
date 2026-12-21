import os
import tempfile
import unittest

from tests.fixtures import make_db
from viberdb.data import Data, md5_hex


class SearchTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.db = make_db(os.path.join(self.tmp.name, 'plain.db'), [
            ('Привет, как дела?', None, None),
            ('ПРИВЕТ', None, None),
            ('hello', None, None),
            ('a_b', None, None),
            ('axb', None, None),
            ('100%', None, None),
            ('1000', None, None),
        ])
        self.data = Data(self.db)

    def tearDown(self):
        self.data.con.close()
        self.tmp.cleanup()

    def found(self, text):
        return sorted(m['text'] for m in self.data.messages(text=text))

    def test_case_insensitive_beyond_ascii(self):
        self.assertEqual(self.found('привет'), ['ПРИВЕТ', 'Привет, как дела?'])
        self.assertEqual(self.found('HELLO'), ['hello'])

    def test_like_wildcards_are_literal(self):
        self.assertEqual(self.found('a_b'), ['a_b'])
        self.assertEqual(self.found('100%'), ['100%'])


class DecodingTest(unittest.TestCase):
    def test_md5_hex(self):
        self.assertEqual(md5_hex('AAECAwQFBgcICQoLDA0ODw=='), '000102030405060708090a0b0c0d0e0f')
        for bad in ('not base64!', 'AAE', None, '', 5):
            self.assertEqual(md5_hex(bad), '')

    def test_malformed_file_hash_does_not_break_messages(self):
        with tempfile.TemporaryDirectory() as d:
            db = make_db(os.path.join(d, 'plain.db'), [
                ('', {'fileInfo': {'FileName': 'a.jpg', 'FileHash': '%%%'}}, '/x/a.jpg')])
            data = Data(db)
            [m] = data.messages()
            data.con.close()
            self.assertEqual((m['file_name'], m['file_md5']), ('a.jpg', ''))

    def test_path_with_uri_characters(self):
        with tempfile.TemporaryDirectory() as d:
            db = make_db(os.path.join(d, 'my #1? 100%.db'), [('hi', None, None)])
            data = Data(db)
            self.assertEqual([m['text'] for m in data.messages()], ['hi'])
            data.con.close()


if __name__ == '__main__':
    unittest.main()
