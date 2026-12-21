"""Locating a Viber Desktop profile (~/.ViberPC or a copy of it) and its accounts."""
import os
import pathlib
import pwd
import re
import sqlite3

BIDI = re.compile('[⁦-⁩‎‏]')


def clean(s):
    return BIDI.sub('', s or '').strip()


def connect_ro(path):
    """Read-only connection; the path goes into a file: URI, so ?, # and % in it are escaped."""
    return sqlite3.connect(pathlib.Path(os.path.abspath(path)).as_uri() + '?mode=ro', uri=True)


class ProfileError(Exception):
    pass


class Profile:
    """A .ViberPC directory: config.db and one subdirectory per account (phone number)."""

    def __init__(self, path=None, machine_id=None, user=None, downloads=None):
        self.path = os.path.abspath(os.path.expanduser(path or '~/.ViberPC'))
        if not os.path.isfile(os.path.join(self.path, 'config.db')):
            raise ProfileError(f'no config.db in {self.path} - not a Viber profile directory '
                               '(use --profile DIR)')
        self.config_db = os.path.join(self.path, 'config.db')
        self._machine_id = machine_id
        self._user = user
        self._downloads = downloads

    # --- accounts ---------------------------------------------------------------------
    def accounts(self):
        con = connect_ro(self.config_db)
        try:
            rows = con.execute('select ID, NickName, TimeStamp, IsDefault from Accounts').fetchall()
        finally:
            con.close()
        out = []
        for acc_id, nick, ts, default in rows:
            d = os.path.join(self.path, acc_id)
            out.append({'id': acc_id, 'nick': clean(nick), 'timestamp': ts, 'default': bool(default),
                        'dir': d, 'db': os.path.join(d, 'viber.db'),
                        'has_db': os.path.isfile(os.path.join(d, 'viber.db'))})
        return out

    def account(self, wanted=None):
        accs = [a for a in self.accounts() if a['has_db']]
        if not accs:
            raise ProfileError(f'no account with viber.db in {self.path}')
        if wanted:
            w = wanted.lstrip('+')
            for a in accs:
                if a['id'] == w:
                    return a
            raise ProfileError(f'account {wanted} not found; known: {", ".join(a["id"] for a in accs)}')
        defaults = [a for a in accs if a['default']]
        return (defaults or accs)[0]

    # --- inputs of the key --------------------------------------------------------------
    def owner(self):
        """Login name of the profile owner: --user, the owner of the directory, $USER."""
        if self._user:
            return self._user
        try:
            return pwd.getpwuid(os.stat(self.path).st_uid).pw_name
        except KeyError:
            return os.environ.get('USER', '')

    def machine_id(self):
        """--machine-id (value or file), <profile>/machine-id of a copied profile, /etc/machine-id."""
        v = self._machine_id
        if v:
            if os.path.isfile(v):
                return open(v).read().strip()
            return v.strip()
        for p in (os.path.join(self.path, 'machine-id'), '/etc/machine-id'):
            if os.path.isfile(p):
                return open(p).read().strip()
        return ''

    def is_copy(self):
        return os.path.isfile(os.path.join(self.path, 'machine-id'))

    # --- attachments --------------------------------------------------------------------
    def downloads_dirs(self):
        """Where Viber saved received files: --downloads, a ViberDownloads dir of a copy, ~/Documents/ViberDownloads."""
        out = []
        if self._downloads:
            out.append(os.path.abspath(os.path.expanduser(self._downloads)))
        for p in (os.path.join(self.path, 'ViberDownloads'),
                  os.path.join(os.path.dirname(self.path), 'Documents', 'ViberDownloads')):
            if os.path.isdir(p):
                out.append(p)
        return out
