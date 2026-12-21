"""Snapshot of viber.db, key selection and export into a plain SQLite file via native/viber_see."""
import hashlib
import json
import os
import platform
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request

from viberdb import keys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CACHE = os.path.join(os.environ.get('XDG_CACHE_HOME', os.path.expanduser('~/.cache')), 'viberdb')


class DecryptError(Exception):
    pass


SRC = os.path.join(ROOT, 'native', 'viber_see.cpp')
# the viber_see built by .github/workflows/helper.yml from this very source and published as a release asset
PREBUILT = os.path.join(ROOT, 'native', 'prebuilt.json')


def _sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def prebuilt():
    """The released viber_see, downloaded once and checked by sha256; None when it does not fit or fails."""
    if platform.machine() != 'x86_64' or not os.path.isfile(PREBUILT):
        return None
    with open(PREBUILT) as f:
        p = json.load(f)
    if p['source_sha256'] != _sha256(SRC):
        return None  # the source was changed after the release: build it here
    exe = os.path.join(CACHE, 'bin', 'prebuilt', p['sha256'][:16], 'viber_see')
    if os.path.isfile(exe):
        return exe
    os.makedirs(os.path.dirname(exe), exist_ok=True)
    part = exe + '.part'
    try:
        req = urllib.request.Request(p['url'], headers={'User-Agent': 'viberdb'})
        with urllib.request.urlopen(req, timeout=60) as r, open(part, 'wb') as out:
            shutil.copyfileobj(r, out)
    except OSError as e:
        print(f'viberdb: cannot download the prebuilt helper ({e}), building it here', file=sys.stderr)
        return None
    if _sha256(part) != p['sha256']:
        os.unlink(part)
        print('viberdb: the prebuilt helper has a wrong sha256, building it here', file=sys.stderr)
        return None
    os.chmod(part, 0o755)
    os.replace(part, exe)
    return exe


def build(viber_dir):
    """viber_see built here from native/ (needs g++ and Qt 6 headers)."""
    tag = viber_dir.strip('/').replace('/', '_') or 'root'
    exe = os.path.join(CACHE, 'bin', tag, 'viber_see')
    r = subprocess.run([os.path.join(ROOT, 'native', 'build.sh'), viber_dir, exe], capture_output=True, text=True)
    if r.returncode != 0:
        raise DecryptError('cannot build the native helper:\n' + (r.stderr or r.stdout).strip())
    return exe


def helper(viber_dir, rebuild=False):
    """Path of viber_see: one built here by build-helper, else the released one, else build it now."""
    tag = viber_dir.strip('/').replace('/', '_') or 'root'
    local = os.path.join(CACHE, 'bin', tag, 'viber_see')
    if rebuild:
        return build(viber_dir)
    if os.path.exists(local) and os.path.getmtime(local) >= os.path.getmtime(SRC):
        return local
    return prebuilt() or build(viber_dir)


def run_helper(exe, viber_dir, args, hexkey):
    lib = os.path.join(viber_dir, 'lib')  # the released helper has no rpath
    env = dict(os.environ, VIBER_HEXKEY=hexkey, QT_PLUGIN_PATH=os.path.join(viber_dir, 'plugins'),
               QT_QPA_PLATFORM='offscreen',
               LD_LIBRARY_PATH=lib + (':' + os.environ['LD_LIBRARY_PATH'] if os.environ.get('LD_LIBRARY_PATH') else ''))
    # umask: the plain copy the helper writes is readable by the owner only from its first byte
    return subprocess.run([exe] + args, capture_output=True, text=True, env=env, umask=0o077)


SNAPSHOT_TRIES = 5


def _copy_db_files(db_path, dest_dir):
    """True when viber.db and its -wal/-shm were copied; False when a -wal/-shm vanished meanwhile."""
    for suffix in ('', '-wal', '-shm'):
        p, target = db_path + suffix, os.path.join(dest_dir, 'viber.db' + suffix)
        if os.path.lexists(target):
            os.unlink(target)  # left by an earlier attempt
        if suffix and not os.path.exists(p):
            continue
        try:
            shutil.copy2(p, target)
        except FileNotFoundError:
            if not suffix:
                raise
            return False
    return True


def snapshot(db_path, dest_dir):
    """Copy viber.db with its -wal/-shm: the live database of a running Viber is never opened.
    The files are copied one by one, so the copy is repeated when Viber changed them meanwhile
    (a checkpoint between the copies would lose data). Returns (copy, source_state of what was copied)."""
    for attempt in range(SNAPSHOT_TRIES):
        before = source_state(db_path)
        if _copy_db_files(db_path, dest_dir) and source_state(db_path) == before:
            return os.path.join(dest_dir, 'viber.db'), before
        time.sleep(0.2 * (attempt + 1))
    raise DecryptError(f'{db_path} kept changing while it was copied; try again')


def source_state(db_path):
    st = {}
    for suffix in ('', '-wal'):
        p = db_path + suffix
        if os.path.exists(p):
            s = os.stat(p)
            # nanoseconds: the WAL is reused after a checkpoint and often keeps its size
            st[suffix or 'db'] = [s.st_size, s.st_mtime_ns]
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


def private_cache():
    """The cache holds decrypted histories: owner only, whichever command created it first."""
    os.makedirs(CACHE, mode=0o700, exist_ok=True)
    os.chmod(CACHE, 0o700)


def _load_meta(path):
    """Metadata of a cached copy; None when it is absent or damaged (then the copy is made again)."""
    try:
        with open(path) as f:
            meta = json.load(f)
    except (OSError, ValueError):
        return None
    return meta if isinstance(meta, dict) else None


def _remove_db(path):
    for p in (path, path + '-journal'):
        if os.path.lexists(p):
            os.unlink(p)


def _add_indexes(path):
    con = sqlite3.connect(path)
    try:
        for sql in ('create index if not exists vdb_events_chat on Events(ChatID, TimeStamp)',
                    'create index if not exists vdb_events_id on Events(EventID)',
                    'create index if not exists vdb_messages_id on Messages(EventID)'):
            try:
                con.execute(sql)
            except sqlite3.Error:
                pass  # Messages exists in Viber 27.x only
        con.commit()
    finally:
        con.close()


def decrypt(profile, account, out=None, viber_dir='/opt/viber', explicit_key=None, refresh=False):
    """Plain copy of the account database. Without `out` a per-account cache is used and refreshed
    only when viber.db or its WAL changed. Returns (path, info dict)."""
    private_cache()
    if out is None:
        out = os.path.join(CACHE, f'{account["id"]}.db')
        meta_path = out + '.json'
        if not refresh and os.path.exists(out):
            meta = _load_meta(meta_path)
            if meta and meta.get('source') == account['db'] and meta.get('state') == source_state(account['db']):
                meta['cached'] = True
                return out, meta
    else:
        meta_path = None
    exe = helper(viber_dir)
    part = out + '.part'
    _remove_db(part)
    try:
        with tempfile.TemporaryDirectory(prefix='viberdb-') as tmp:
            snap, state = snapshot(account['db'], tmp)
            scheme, k = find_key(exe, viber_dir, snap, profile, account, explicit_key)
            r = run_helper(exe, viber_dir, ['export', snap, part], k)
            if r.returncode != 0:
                raise DecryptError('export failed: ' + (r.stderr or r.stdout).strip())
        _add_indexes(part)
        os.chmod(part, 0o600)
        os.replace(part, out)
    except BaseException:
        _remove_db(part)  # a partial plain copy of the history must not stay on disk
        raise
    meta = {'source': account['db'], 'account': account['id'], 'state': state, 'key_scheme': scheme,
            'created': time.strftime('%Y-%m-%d %H:%M:%S'), 'cached': False}
    if meta_path:
        with open(meta_path, 'w') as f:
            json.dump(meta, f)
        os.chmod(meta_path, 0o600)
    return out, meta
