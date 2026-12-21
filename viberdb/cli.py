"""viberdb command line. Run `viberdb --help` or `viberdb <command> --help`."""
import argparse
import csv
import json
import os
import shutil
import sqlite3
import sys

from viberdb import __version__
from viberdb.data import Attachments, Data, parse_time
from viberdb.decrypt import CACHE, DecryptError, decrypt, helper
from viberdb.fetch import INSTALLED, default_viber_dir, downloaded_version, get_viber, has_driver
from viberdb.profile import Profile, ProfileError


class Out:
    """Writes rows as text, tsv or json lines."""

    def __init__(self, fmt):
        self.fmt = fmt
        self.tsv = csv.writer(sys.stdout, delimiter='\t', lineterminator='\n') if fmt == 'tsv' else None
        self.header = False

    def row(self, d, text):
        if self.fmt == 'json':
            print(json.dumps(d, ensure_ascii=False))
        elif self.fmt == 'tsv':
            if not self.header:
                self.tsv.writerow(d.keys())
                self.header = True
            self.tsv.writerow(['' if v is None else str(v).replace('\n', ' / ') for v in d.values()])
        else:
            print(text)


def open_data(a):
    """(Data, profile, account, plain path, meta) for the global options."""
    if a.plain:
        return Data(a.plain), None, None, a.plain, {'source': a.plain, 'cached': True}
    prof = Profile(a.profile, a.machine_id, a.user, a.downloads)
    acc = prof.account(a.account)
    path, meta = decrypt(prof, acc, viber_dir=viber_dir(a), explicit_key=a.key, refresh=a.refresh)
    return Data(path, acc['id']), prof, acc, path, meta


def viber_dir(a):
    """--viber-dir / VIBER_DIR, else installed Viber, else the one from `viberdb get-viber`."""
    d = a.viber_dir or default_viber_dir()
    if not has_driver(d):
        hint = ('install Viber Desktop or run `viberdb get-viber`' if d == INSTALLED and not a.viber_dir
                else 'it is not a Viber installation')
        raise DecryptError(f'no Viber SQLite driver in {d}: {hint}')
    return d


def time_args(a):
    return (parse_time(a.since) if getattr(a, 'since', None) else None,
            parse_time(a.until) if getattr(a, 'until', None) else None)


def fmt_message(m, with_chat, path=None):
    head = f"{m['time']} " + (f"[{m['chat']}] " if with_chat else '') + f"{m['sender']}"
    body = m['text']
    if m['type'] not in ('text',):
        label = m['type'] + (f": {m['file_name']}" if m['file_name'] else '')
        body = f'[{label}] {body}'.rstrip()
    if path:
        body += f'  <{path}>'
    if m['reply_text']:
        body = f'(reply to: {m["reply_text"][:60]}) {body}'
    return f'{head}: ' + body.replace('\n', '\n    ')


# --- commands -----------------------------------------------------------------------------
def cmd_info(a):
    info = {}
    if a.plain:
        info['plain'] = os.path.abspath(a.plain)
    else:
        prof = Profile(a.profile, a.machine_id, a.user, a.downloads)
        vdir = a.viber_dir or default_viber_dir()
        info.update({'profile': prof.path, 'copy': prof.is_copy(), 'owner': prof.owner(),
                     'machine_id_source': 'given' if a.machine_id else ('profile/machine-id' if prof.is_copy()
                                                                        else '/etc/machine-id'),
                     'downloads': prof.downloads_dirs(), 'viber_dir': vdir, 'viber_found': has_driver(vdir),
                     'viber_downloaded': downloaded_version(vdir),
                     'accounts': prof.accounts()})
    try:
        data, _, acc, path, meta = open_data(a)
        c = data.con
        if acc:
            info['account'] = acc['id']
        info.update({'decrypted': path, 'key_scheme': meta.get('key_scheme'),
                     'cached': meta.get('cached'),
                     'events': c.execute('select count(*) from Events').fetchone()[0],
                     'chats': c.execute('select count(*) from ChatInfo').fetchone()[0],
                     'contacts': c.execute('select count(*) from Contact').fetchone()[0],
                     'last_event': c.execute("select datetime(max(TimeStamp)/1000,'unixepoch','localtime') from Events").fetchone()[0]})
    except (DecryptError, ProfileError, sqlite3.Error) as e:
        info['error'] = str(e)
    if a.format == 'text':
        for k, v in info.items():
            if k == 'accounts':
                for acc in v:
                    print(f"account     : {acc['id']} {acc['nick']} default={acc['default']} viber.db={acc['has_db']}")
            else:
                print(f'{k:12}: {v}')
    else:
        print(json.dumps(info, ensure_ascii=False, indent=2 if a.format == 'json' else None))
    return 1 if 'error' in info else 0


def cmd_decrypt(a):
    prof = Profile(a.profile, a.machine_id, a.user, a.downloads)
    acc = prof.account(a.account)
    out = os.path.abspath(a.output) if a.output else None
    path, meta = decrypt(prof, acc, out=out, viber_dir=viber_dir(a), explicit_key=a.key, refresh=True)
    print(path)
    print(f"key scheme: {meta['key_scheme']}", file=sys.stderr)
    return 0


def cmd_chats(a):
    data = open_data(a)[0]
    out = Out(a.format)
    n = 0
    for c in data.chats():
        if a.grep and a.grep.lower() not in c['name'].lower() and not any(a.grep in p for p in c['phones']):
            continue
        if a.kind and c['kind'] != a.kind:
            continue
        if not a.all and not c['messages']:
            continue
        d = {k: c[k] for k in ('id', 'kind', 'name', 'members', 'messages', 'first', 'last')}
        d['phones'] = ' '.join(c['phones']) if c['kind'] == 'direct' else ''
        out.row(d, f"{c['id']:>6}  {c['kind']:6}  {c['messages']:>6}  {c['last'][:16]:16}  {c['name']}"
                   + (f"  {d['phones']}" if d['phones'] else ''))
        n += 1
        if a.limit and n >= a.limit:
            break
    return 0


def cmd_contacts(a):
    data = open_data(a)[0]
    out = Out(a.format)
    for c in sorted(data.contacts.values(), key=lambda c: c['name'].lower()):
        if a.grep and a.grep.lower() not in c['name'].lower() and a.grep not in c['phone']:
            continue
        if not c['name'] and not c['phone']:
            continue
        out.row(c, f"{c['id']:>6}  {c['phone']:16}  {c['name']}")
    return 0


def cmd_messages(a):
    data, prof, acc = open_data(a)[:3]
    chat = data.resolve_chat(a.chat)
    since, until = time_args(a)
    att = Attachments(prof, acc) if a.files and prof else None
    rows = list(data.messages([chat['id']], since, until, limit=a.last, reactions=a.reactions,
                              newest_first=bool(a.last)))
    if a.last:
        rows.reverse()
    out = Out(a.format)
    if a.format == 'text':
        print(f"# {chat['name']} (chat {chat['id']}, {chat['kind']})", file=sys.stderr)
    for m in rows:
        path = att.resolve(m)[0] if att and (m['payload_path'] or m['file_name'] or m['thumbnail_path']) else None
        if path is not None:
            m['local_path'] = path
        out.row(m, fmt_message(m, False, path))
    return 0


def cmd_search(a):
    data = open_data(a)[0]
    ids = [data.resolve_chat(a.chat)['id']] if a.chat else None
    since, until = time_args(a)
    out = Out(a.format)
    for m in data.messages(ids, since, until, text=a.text, limit=a.limit, newest_first=True):
        out.row(m, fmt_message(m, ids is None))
    return 0


def cmd_attachments(a):
    data, prof, acc = open_data(a)[:3]
    if not prof:
        print('attachments need a profile (not --plain)', file=sys.stderr)
        return 2
    chat = data.resolve_chat(a.chat)
    since, until = time_args(a)
    att = Attachments(prof, acc)
    out = Out(a.format)
    if a.copy_to:
        os.makedirs(a.copy_to, exist_ok=True)
    counts = {'file': 0, 'thumbnail': 0, 'missing': 0}
    for m in data.messages([chat['id']], since, until):
        if not (m['payload_path'] or m['file_name'] or m['thumbnail_path']):
            continue
        path, kind = att.resolve(m)
        counts[kind] += 1
        if a.missing and kind != 'missing':
            continue
        copied = ''
        if a.copy_to and path:
            ext = os.path.splitext(path)[1] or os.path.splitext(m['file_name'])[1]
            sender = ''.join(ch if ch.isalnum() else '_' for ch in m['sender'])[:30]
            base = os.path.join(a.copy_to, m['time'][:7], m['time'].replace(':', '').replace(' ', '_') + f'_{sender}'
                                + ('_thumb' if kind == 'thumbnail' else ''))
            copied, n = base + ext, 1
            while os.path.exists(copied):
                n += 1
                copied = f'{base}_{n}{ext}'
            os.makedirs(os.path.dirname(copied), exist_ok=True)
            shutil.copy2(path, copied)
        d = {'time': m['time'], 'sender': m['sender'], 'type': m['type'], 'file_name': m['file_name'],
             'status': kind, 'path': path, 'copied_to': copied, 'token': m['token']}
        out.row(d, f"{m['time']}  {kind:9}  {m['sender'][:20]:20}  {m['file_name'] or m['type']}  {copied or path}")
    print(f"files {counts['file']}, thumbnails only {counts['thumbnail']}, missing {counts['missing']}",
          file=sys.stderr)
    return 0


def cmd_sql(a):
    data = open_data(a)[0]
    cur = data.con.execute(a.query)
    cols = [d[0] for d in cur.description or []]
    out = Out(a.format)
    if a.format == 'text':
        print('|'.join(cols))
    for r in cur:
        d = dict(zip(cols, r))
        out.row(d, '|'.join('' if v is None else str(v) for v in r))
    return 0


def cmd_build_helper(a):
    print(helper(viber_dir(a), rebuild=True))
    return 0


def cmd_get_viber(a):
    d, version, downloaded = get_viber(force=a.force)
    print(f"{d}\t{version}\t{'downloaded' if downloaded else 'up to date'}")
    if has_driver(INSTALLED):
        print(f'note: {INSTALLED} is installed and is used by default; pass --viber-dir {d} to use this one',
              file=sys.stderr)
    return 0


def build_parser():
    p = argparse.ArgumentParser(prog='viberdb', description='Read-only access to the Viber Desktop (Linux) database.')
    p.add_argument('--version', action='version', version=__version__)
    g = p.add_argument_group('where the data is')
    g.add_argument('--profile', metavar='DIR', help='Viber profile directory or its copy (default ~/.ViberPC)')
    g.add_argument('--account', metavar='PHONE', help='account (phone number directory) if the profile has several')
    g.add_argument('--machine-id', metavar='ID|FILE', help='machine-id of the machine the profile comes from '
                   '(default: <profile>/machine-id, then /etc/machine-id)')
    g.add_argument('--user', metavar='NAME', help='OS user of the profile owner (older key scheme)')
    g.add_argument('--key', metavar='HEX', help='raw hexkey, skips the key search')
    g.add_argument('--downloads', metavar='DIR', help='folder with files received in Viber '
                   '(default: <profile>/ViberDownloads, ~/Documents/ViberDownloads)')
    g.add_argument('--viber-dir', metavar='DIR', default=os.environ.get('VIBER_DIR'),
                   help='Viber installation with Qt and the SEE SQLite driver (default /opt/viber, '
                   'else the one from get-viber)')
    g.add_argument('--plain', metavar='FILE', help='use an already decrypted copy, no profile needed')
    g.add_argument('--refresh', action='store_true', help='decrypt again even if the cache is current')
    p.add_argument('--format', choices=('text', 'tsv', 'json'), default='text', help='output format (json = JSON Lines)')
    sub = p.add_subparsers(dest='cmd', required=True)

    s = sub.add_parser('info', help='profile, accounts, key scheme, counts')
    s.set_defaults(fn=cmd_info)
    s = sub.add_parser('decrypt', help='write a plain SQLite copy of viber.db')
    s.add_argument('-o', '--output', metavar='FILE', help=f'output file (default: cache in {CACHE})')
    s.set_defaults(fn=cmd_decrypt)
    s = sub.add_parser('chats', help='list chats, newest first')
    s.add_argument('--grep', metavar='TEXT', help='name or phone contains TEXT')
    s.add_argument('--kind', choices=('group', 'direct'))
    s.add_argument('--all', action='store_true', help='also chats without messages')
    s.add_argument('--limit', type=int)
    s.set_defaults(fn=cmd_chats)
    s = sub.add_parser('contacts', help='list contacts')
    s.add_argument('--grep', metavar='TEXT')
    s.set_defaults(fn=cmd_contacts)
    for name, fn, hlp in (('messages', cmd_messages, 'messages of one chat'),):
        s = sub.add_parser(name, help=hlp)
        s.add_argument('chat', help='chat id, name, part of the name or phone of a direct chat')
        s.add_argument('--since', metavar='TIME', help='YYYY-MM-DD[ HH:MM], local time')
        s.add_argument('--until', metavar='TIME')
        s.add_argument('--last', type=int, metavar='N', help='only the last N messages')
        s.add_argument('--reactions', action='store_true', help='include reactions (likes)')
        s.add_argument('--files', action='store_true', help='resolve local paths of attachments')
        s.set_defaults(fn=fn)
    s = sub.add_parser('search', help='find messages containing TEXT, newest first')
    s.add_argument('text')
    s.add_argument('--chat')
    s.add_argument('--since', metavar='TIME')
    s.add_argument('--until', metavar='TIME')
    s.add_argument('--limit', type=int, default=200)
    s.set_defaults(fn=cmd_search)
    s = sub.add_parser('attachments', help='files of a chat: where they are, copy them out')
    s.add_argument('chat')
    s.add_argument('--since', metavar='TIME')
    s.add_argument('--until', metavar='TIME')
    s.add_argument('--copy-to', metavar='DIR', help='copy found files as DIR/YYYY-MM/<time>_<sender>.<ext>')
    s.add_argument('--missing', action='store_true', help='list only attachments not found on disk')
    s.set_defaults(fn=cmd_attachments)
    s = sub.add_parser('sql', help='run SQL on the decrypted copy (read-only)')
    s.add_argument('query')
    s.set_defaults(fn=cmd_sql)
    s = sub.add_parser('build-helper', help='(re)build the native helper for --viber-dir')
    s.set_defaults(fn=cmd_build_helper)
    s = sub.add_parser('get-viber', help='download the latest Viber .deb and unpack the libraries viberdb needs '
                       f'into {os.path.join(CACHE, "viber")} (when Viber is not installed)')
    s.add_argument('--force', action='store_true', help='download again even if the latest one is here')
    s.set_defaults(fn=cmd_get_viber)
    return p


def main(argv=None):
    a = build_parser().parse_args(argv)
    try:
        rc = a.fn(a)
        sys.stdout.flush()  # a closed pipe shows up here for short outputs
        return rc
    except BrokenPipeError:
        # the reader (head, less) has gone: stop quietly, also at the final flush of the interpreter
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
        return 0
    except (ProfileError, DecryptError, LookupError, ValueError, sqlite3.Error, OSError) as e:
        print(f'viberdb: {e}', file=sys.stderr)
        return 1
