"""Snapshot of viber.db, key selection and export into a plain SQLite file via native/viber_see."""
import json
import os
import shutil
import sqlite3
import subprocess
import tempfile
import time

from viberdb import keys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.join(os.environ.get('XDG_CACHE_HOME', os.path.expanduser('~/.cache')), 'viberdb')


class DecryptError(Exception):
    pass


def helper(viber_dir, rebuild=False):
    """Path of the viber_see binary; built from native/ on first use or when the source changes."""
    src = os.path.join(ROOT, 'native', 'viber_see.cpp')
    tag = viber_dir.strip('/').replace('/', '_') or 'root'
    exe = os.path.join(CACHE, 'bin', tag, 'viber_see')
    if rebuild or not os.path.exists(exe) or os.path.getmtime(exe) < os.path.getmtime(src):
        r = subprocess.run([os.path.join(ROOT, 'native', 'build.sh'), viber_dir, exe],
                           capture_output=True, text=True)
        if r.returncode != 0:
            raise DecryptError('cannot build the native helper:\n' + (r.stderr or r.stdout).strip())
    return exe


def run_helper(exe, viber_dir, args, hexkey):
    env = dict(os.environ, VIBER_HEXKEY=hexkey, QT_PLUGIN_PATH=os.path.join(viber_dir, 'plugins'),
               QT_QPA_PLATFORM='offscreen')
    return subprocess.run([exe] + args, capture_output=True, text=True, env=env)


def snapshot(db_path, dest_dir):
    """Copy viber.db with its -wal/-shm: the live database of a running Viber is never opened."""
    for suffix in ('', '-wal', '-shm'):
        p = db_path + suffix
        if os.path.exists(p):
            shutil.copy2(p, os.path.join(dest_dir, 'viber.db' + suffix))
    return os.path.join(dest_dir, 'viber.db')


def source_state(db_path):
    st = {}
    for suffix in ('', '-wal'):
        p = db_path + suffix
        if os.path.exists(p):
            s = os.stat(p)
            st[suffix or 'db'] = [s.st_size, int(s.st_mtime)]
    return st


def find_key(exe, viber_dir, snap, profile, account, explicit=None):
    users = [profile.owner(), os.environ.get('USER', '')]
    tried = []
    for scheme, k in keys.candidates(profile.machine_id(), account['timestamp'], users, explicit):
        r = run_helper(exe, viber_dir, ['check', snap], k)
        if r.returncode == 0:
            return scheme, k
        tried.append(scheme)
    hint = ''
    if profile.is_copy() is False and not profile._machine_id and profile.path != os.path.expanduser('~/.ViberPC'):
        hint = ('\nFor a profile copied from another machine put that machine\'s /etc/machine-id into '
                f'{profile.path}/machine-id or pass --machine-id.')
    raise DecryptError(f'no key opened {account["db"]} (tried: {", ".join(tried) or "nothing"}){hint}')


def decrypt(profile, account, out=None, viber_dir='/opt/viber', explicit_key=None, refresh=False):
    """Plain copy of the account database. Without `out` a per-account cache is used and refreshed
    only when viber.db or its WAL changed. Returns (path, info dict)."""
    os.makedirs(CACHE, mode=0o700, exist_ok=True)
    state = source_state(account['db'])
    if out is None:
        out = os.path.join(CACHE, f'{account["id"]}.db')
        meta_path = out + '.json'
        if not refresh and os.path.exists(out) and os.path.exists(meta_path):
            meta = json.load(open(meta_path))
            if meta.get('source') == account['db'] and meta.get('state') == state:
                meta['cached'] = True
                return out, meta
    else:
        meta_path = None
    exe = helper(viber_dir)
    with tempfile.TemporaryDirectory(prefix='viberdb-') as tmp:
        snap = snapshot(account['db'], tmp)
        scheme, k = find_key(exe, viber_dir, snap, profile, account, explicit_key)
        part = out + '.part'
        if os.path.exists(part):
            os.unlink(part)
        r = run_helper(exe, viber_dir, ['export', snap, part], k)
        if r.returncode != 0:
            raise DecryptError('export failed: ' + (r.stderr or r.stdout).strip())
    con = sqlite3.connect(part)
    for sql in ('create index if not exists vdb_events_chat on Events(ChatID, TimeStamp)',
                'create index if not exists vdb_events_id on Events(EventID)',
                'create index if not exists vdb_messages_id on Messages(EventID)'):
        try:
            con.execute(sql)
        except sqlite3.Error:
            pass
    con.commit()
    con.close()
    os.chmod(part, 0o600)
    os.replace(part, out)
    meta = {'source': account['db'], 'account': account['id'], 'state': state, 'key_scheme': scheme,
            'created': time.strftime('%Y-%m-%d %H:%M:%S'), 'cached': False}
    if meta_path:
        with open(meta_path, 'w') as f:
            json.dump(meta, f)
        os.chmod(meta_path, 0o600)
    return out, meta
