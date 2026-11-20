import unittest

from viberdb import keys


class KeysTest(unittest.TestCase):
    def test_username_key(self):
        self.assertEqual(keys.username_key('alice'), '6165733132383a6563696c61')

    def test_machine_id_key_is_stable(self):
        # regression vector; the formula matches the original research script
        self.assertEqual(keys.machine_id_key('0123456789abcdef0123456789abcdef', 1700000000),
                         VECTOR)

    def test_candidates_order(self):
        c = keys.candidates('0123456789abcdef0123456789abcdef', 1, ['u', 'u'], explicit='ff')
        self.assertEqual([s for s, _ in c], ['explicit', 'machine-id', 'username'])


VECTOR = 'a8ada8e3c093e42ce6bae39a2bb9ec25ee3a6a1e9f8062971c377be147d84624'

if __name__ == '__main__':
    unittest.main()
