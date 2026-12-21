"""Viber libraries without an installed Viber: the .deb from the Viber CDN, only the files viberdb needs.

Layout: <cache>/viber/<version>/{viber.deb, lib/, plugins/sqldrivers/} and <cache>/viber/current -> <version>,
the same lib/ and plugins/ layout as /opt/viber, so it works as --viber-dir.
"""
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request

from viberdb.decrypt import CACHE, DecryptError

URL = 'https://download.cdn.viber.com/cdn/desktop/Linux/viber.deb'
VIBER_CACHE = os.path.join(CACHE, 'viber')
CURRENT = os.path.join(VIBER_CACHE, 'current')
INSTALLED = '/opt/viber'
DRIVER = os.path.join('plugins', 'sqldrivers', 'libqsqlite.so')
# Qt and the SEE SQLite driver are required; the other libraries Qt needs differ between builds
# (27.3: ICU 60, double-conversion, b2; 29.7: ICU 78 only), ldd checks the result.
REQUIRED = ('libQt6Core.so', 'libQt6Sql.so')
LIBS = REQUIRED + ('libicui18n.so', 'libicuuc.so', 'libicudata.so', 'libdouble-conversion.so', 'libb2.so')
PREFIX = 'opt/viber/'


def has_driver(viber_dir):
    return os.path.isfile(os.path.join(viber_dir, DRIVER))


def default_viber_dir():
    """Installed Viber, else the downloaded one; the real path, so the helper is rebuilt per version."""
    if has_driver(INSTALLED) or not has_driver(CURRENT):
        return INSTALLED
    return os.path.realpath(CURRENT)


def downloaded_version(viber_dir):
    meta = os.path.join(viber_dir, 'viber.json')
    if os.path.isfile(meta):
        with open(meta) as f:
            return json.load(f).get('version')
    return None


def _ar_members(f):
    """(name, offset, size) of the members of a .deb (ar archive)."""
    if f.read(8) != b'!<arch>\n':
        raise DecryptError('not a .deb (ar) file')
    pos = 8
    while True:
        head = f.read(60)
        if len(head) < 60:
            return
        name = head[:16].decode().strip().rstrip('/')
        size = int(head[48:58].decode().strip())
        yield name, pos + 60, size
        pos += 60 + size + (size & 1)
        f.seek(pos)


def _member(f, prefix):
    for name, offset, size in list(_ar_members(f)):
        if name.startswith(prefix):
            f.seek(offset)
            return name, f.read(size)
    raise DecryptError(f'no {prefix}* in the .deb')


def _version(deb):
    with open(deb, 'rb') as f:
        _, data = _member(f, 'control.tar')
    with tarfile.open(fileobj=io.BytesIO(data)) as t:
        for m in t:
            if os.path.basename(m.name) == 'control':
                text = t.extractfile(m).read().decode()
                v = re.search(r'^Version:\s*(\S+)', text, re.M)
                if v:
                    return v.group(1)
    raise DecryptError('no Version in the .deb control file')


def _wanted(rel):
    if rel == DRIVER:
        return True
    return rel.startswith('lib/') and '/' not in rel[4:] and any(rel[4:].startswith(n) for n in LIBS)


def _extract(deb, dest):
    """Copy the wanted files and their symlinks out of data.tar.*; nothing else is written."""
    with open(deb, 'rb') as f:
        _, data = _member(f, 'data.tar')
    found = set()
    with tarfile.open(fileobj=io.BytesIO(data), mode='r|*') as t:  # one pass over the xz stream
        for m in t:
            name = m.name[2:] if m.name.startswith('./') else m.name
            if not name.startswith(PREFIX):
                continue
            rel = name[len(PREFIX):]
            if not _wanted(rel):
                continue
            out = os.path.join(dest, rel)
            os.makedirs(os.path.dirname(out), exist_ok=True)
            if m.issym():
                os.symlink(os.path.basename(m.linkname), out)
            elif m.isfile():
                with t.extractfile(m) as src, open(out, 'wb') as dst:
                    shutil.copyfileobj(src, dst)
                os.chmod(out, 0o755)
            else:
                continue
            found.add(rel)
    missing = [n for n in REQUIRED if not any(r.startswith('lib/' + n) for r in found)]
    if DRIVER not in found:
        missing.append(DRIVER)
    if missing:
        raise DecryptError('the .deb has no ' + ', '.join(missing))
    _check_deps(dest)


def _check_deps(dest):
    """Every library of the driver is found in dest/lib or in the system."""
    env = dict(os.environ, LD_LIBRARY_PATH=os.path.join(dest, 'lib'))
    r = subprocess.run(['ldd', os.path.join(dest, DRIVER)], capture_output=True, text=True, env=env)
    absent = sorted({l.split()[0] for l in r.stdout.splitlines() if 'not found' in l})
    if absent:
        raise DecryptError('libraries not found for the Viber driver: ' + ', '.join(absent))


def _download(path):
    req = urllib.request.Request(URL, headers={'User-Agent': 'viberdb'})
    with urllib.request.urlopen(req, timeout=60) as r, open(path, 'wb') as out:
        total = int(r.headers.get('Content-Length') or 0)
        done, shown = 0, 0
        while True:
            chunk = r.read(1 << 20)
            if not chunk:
                break
            out.write(chunk)
            done += len(chunk)
            if sys.stderr.isatty() and total and done - shown >= 8 << 20:
                shown = done
                print(f'\r{done >> 20} / {total >> 20} MB', end='', file=sys.stderr)
        if sys.stderr.isatty() and total:
            print(file=sys.stderr)
        return {'url': URL, 'last_modified': r.headers.get('Last-Modified'), 'size': done}


def _remote_state():
    req = urllib.request.Request(URL, method='HEAD', headers={'User-Agent': 'viberdb'})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.headers.get('Last-Modified'), int(r.headers.get('Content-Length') or 0)


def get_viber(force=False):
    """Download the latest Viber .deb unless it is already here; returns (dir, version, downloaded)."""
    if not force and has_driver(CURRENT):
        current = os.path.realpath(CURRENT)
        with open(os.path.join(current, 'viber.json')) as f:
            meta = json.load(f)
        if (meta.get('last_modified'), meta.get('size')) == _remote_state():
            return current, meta['version'], False
    os.makedirs(VIBER_CACHE, exist_ok=True)
    part = os.path.join(VIBER_CACHE, 'viber.deb.part')
    print(f'downloading {URL}', file=sys.stderr)
    meta = _download(part)
    version = _version(part)
    dest = os.path.join(VIBER_CACHE, version)
    work = dest + '.part'
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    _extract(part, work)
    os.replace(part, os.path.join(work, 'viber.deb'))
    meta.update(version=version, downloaded=time.strftime('%Y-%m-%d %H:%M:%S'))
    with open(os.path.join(work, 'viber.json'), 'w') as f:
        json.dump(meta, f, indent=2)
    shutil.rmtree(dest, ignore_errors=True)
    os.replace(work, dest)
    tmp_link = CURRENT + '.part'
    if os.path.lexists(tmp_link):
        os.unlink(tmp_link)
    os.symlink(version, tmp_link)
    os.replace(tmp_link, CURRENT)
    return dest, version, True
