"""Queries over a decrypted (plain) copy of viber.db."""
import base64
import binascii
import datetime
import glob
import hashlib
import json
import os
import sqlite3

from viberdb.profile import clean, connect_ro

# Messages.Type in Viber 27.x (Events.Type = 0), Events.MessageType in Viber 29.x; see docs/schema.md.
MESSAGE_TYPES = {
    1: 'text', 2: 'photo', 3: 'video', 4: 'sticker', 5: 'location', 6: 'voice', 7: 'voice', 8: 'formatted',
    9: 'link', 10: 'contact', 11: 'file', 15: 'pin', 66: 'deleted', 72: 'service', 77: 'service', 80: 'call',
}
EVENT_MESSAGE, EVENT_REACTION = 0, 3


def ts_local(ms):
    return datetime.datetime.fromtimestamp(ms / 1000).strftime('%Y-%m-%d %H:%M:%S')


def parse_time(s):
    """'2026-11-01' or '2026-11-01 12:30' (local time) -> epoch ms."""
    for fmt in ('%Y-%m-%d %H:%M:%S', '%Y-%m-%d %H:%M', '%Y-%m-%d'):
        try:
            return int(datetime.datetime.strptime(s, fmt).timestamp() * 1000)
        except ValueError:
            pass
    raise ValueError(f'bad time {s!r}, use YYYY-MM-DD[ HH:MM[:SS]]')


def contains(haystack, needle):
    """Case-insensitive substring test for any script; SQLite LIKE folds ASCII only."""
    return haystack is not None and needle in str(haystack).casefold()


def md5_hex(file_hash):
    """fileInfo.FileHash (base64 of md5) as hex; '' when it is absent or malformed."""
    if not isinstance(file_hash, str) or not file_hash:
        return ''
    try:
        return base64.b64decode(file_hash, validate=True).hex()
    except (binascii.Error, ValueError):
        return ''


class Data:
    def __init__(self, path, account_id=None):
        self.con = connect_ro(path)
        self.con.row_factory = sqlite3.Row
        self.con.create_function('vdb_contains', 2, contains, deterministic=True)
        self.contacts = {}
        for r in self.con.execute('select ContactID, Name, ClientName, Number from Contact'):
            self.contacts[r['ContactID']] = {'id': r['ContactID'], 'name': clean(r['Name']) or clean(r['ClientName']),
                                             'phone': r['Number'] or ''}
        self.self_id = 1
        if account_id:
            for c in self.contacts.values():
                if c['phone'].lstrip('+') == account_id:
                    self.self_id = c['id']
        self._chats = None
        # Viber 29.x keeps message fields in Events and reactions in their own table,
        # Viber 27.x has Events (Type 0 message, 3 reaction) joined with Messages.
        self.merged = 'MessageType' in {r[1] for r in self.con.execute('pragma table_info(Events)')}

    def contact_name(self, cid):
        c = self.contacts.get(cid)
        return (c['name'] or c['phone']) if c else ''

    # --- chats --------------------------------------------------------------------------
    def chats(self):
        if self._chats is not None:
            return self._chats
        members = {}
        for r in self.con.execute('select ChatID, ContactID from ChatRelation'):
            members.setdefault(r['ChatID'], []).append(r['ContactID'])
        stats = {r['ChatID']: r for r in self.con.execute(
            'select ChatID, count(*) n, min(TimeStamp) first, max(TimeStamp) last from Events '
            + ('' if self.merged else 'where Type=0 ') + 'group by ChatID')}
        out = []
        for r in self.con.execute('select ChatID, Name from ChatInfo'):
            others = [c for c in members.get(r['ChatID'], []) if c != self.self_id]
            name = clean(r['Name'])
            kind = 'group' if name or len(others) > 1 else 'direct'
            if not name:
                name = ', '.join(self.contact_name(c) for c in others) or f'chat {r["ChatID"]}'
            s = stats.get(r['ChatID'])
            out.append({'id': r['ChatID'], 'name': name, 'kind': kind, 'members': len(others) + 1,
                        'phones': [self.contacts[c]['phone'] for c in others if c in self.contacts],
                        'messages': s['n'] if s else 0,
                        'first': ts_local(s['first']) if s else '', 'last': ts_local(s['last']) if s else ''})
        out.sort(key=lambda c: c['last'], reverse=True)
        self._chats = out
        return out

    def resolve_chat(self, spec):
        """Chat by id, exact name, phone number of a direct chat, or a unique name substring."""
        chats = self.chats()
        if spec.isdigit() and len(spec) < 9:
            for c in chats:
                if c['id'] == int(spec):
                    return c
        low = spec.lower()
        exact = [c for c in chats if c['name'].lower() == low]
        if len(exact) == 1:
            return exact[0]
        digits = ''.join(ch for ch in spec if ch.isdigit())
        if len(digits) >= 7:
            byphone = [c for c in chats if c['kind'] == 'direct' and any(p.endswith(digits[-9:]) for p in c['phones'])]
            if len(byphone) == 1:
                return byphone[0]
        part = [c for c in chats if low in c['name'].lower()]
        if len(part) == 1:
            return part[0]
        if not part and not exact:
            raise LookupError(f'no chat matches {spec!r}; see `viberdb chats`')
        many = exact or part
        listing = '\n'.join(f'  {c["id"]}\t{c["name"]}\t{c["messages"]} messages' for c in many[:20])
        raise LookupError(f'{len(many)} chats match {spec!r}, use the id:\n{listing}')

    # --- messages -----------------------------------------------------------------------
    def messages(self, chat_ids=None, since=None, until=None, text=None, limit=None, reactions=False,
                 newest_first=False):
        where, args = [], []
        if chat_ids:
            where.append(f'e.ChatID in ({",".join("?" * len(chat_ids))})')
            args += list(chat_ids)
        if since:
            where.append('e.TimeStamp >= ?'); args.append(since)
        if until:
            where.append('e.TimeStamp < ?'); args.append(until)
        if text:
            where.append('(vdb_contains(e.Body, ?) or vdb_contains(e.Info, ?))'); args += [text.casefold()] * 2
        order = 'desc' if newest_first else 'asc'
        sql = (f'select * from {self._events_source(reactions)} e '
               f'where {" and ".join(where) or "1"} order by e.TimeStamp {order}')
        if limit:
            sql += f' limit {int(limit)}'
        names = {c['id']: c['name'] for c in self.chats()}
        for r in self.con.execute(sql, args):
            yield self._message(r, names)

    def _events_source(self, reactions):
        """Subquery with one row per message (and reaction) in the same columns for both schemas."""
        if not self.merged:
            return ('(select e.EventID, e.TimeStamp, e.Direction, e.Type etype, e.ChatID, e.ContactID, e.Token, '
                    'm.Type mtype, m.Body, m.Info, m.PayloadPath, m.ThumbnailPath '
                    'from Events e left join Messages m on m.EventID = e.EventID '
                    f'where e.Type in ({"0, 3" if reactions else "0"}))')
        src = (f'select EventID, TimeStamp, Direction, {EVENT_MESSAGE} etype, ChatID, ContactID, Token, '
               'MessageType mtype, Body, Info, PayloadPath, ThumbnailPath from Events')
        if reactions:
            src += (f' union all select ReactionID, TimeStamp, ContactID = {int(self.self_id)}, {EVENT_REACTION}, '
                    'ChatID, ContactID, Token, null, MessageToken, null, null, null from Reactions')
        return f'({src})'

    def _message(self, r, chat_names):
        try:
            info = json.loads(r['Info']) if r['Info'] else {}
        except ValueError:
            info = {}
        if not isinstance(info, dict):
            info = {}
        fi = info.get('fileInfo') if isinstance(info.get('fileInfo'), dict) else {}
        mtype = r['mtype']
        if r['etype'] == EVENT_REACTION:
            kind = 'reaction'
        else:
            kind = MESSAGE_TYPES.get(mtype, f'type{mtype}')
        body = r['Body'] or ''
        if kind == 'contact':
            text = f"{info.get('Name', '')} {info.get('PhoneNumber', '')}".strip()
        elif kind == 'reaction':
            text = f'reaction to message {body}'
        elif kind in ('deleted', 'service', 'voice', 'call'):
            text = ''
        elif kind == 'link':
            text = body or info.get('URL', '')
        else:
            text = body
        quote = info.get('quote') if isinstance(info.get('quote'), dict) else None
        return {
            'time': ts_local(r['TimeStamp']), 'ts': r['TimeStamp'], 'chat_id': r['ChatID'],
            'chat': chat_names.get(r['ChatID'], ''), 'outgoing': r['Direction'] == 1,
            'sender': 'me' if r['Direction'] == 1 else self.contact_name(r['ContactID']),
            'sender_phone': '' if r['Direction'] == 1 else self.contacts.get(r['ContactID'], {}).get('phone', ''),
            'type': kind, 'text': text, 'token': r['Token'],
            'reply_to': (quote or {}).get('token'), 'reply_text': (quote or {}).get('text'),
            'file_name': fi.get('FileName', ''), 'file_size': fi.get('FileSize'),
            'file_md5': md5_hex(fi.get('FileHash')),
            'payload_path': r['PayloadPath'] or '', 'thumbnail_path': r['ThumbnailPath'] or '',
        }


class Attachments:
    """Finds files of messages: the stored path, the same name in the downloads folders, the md5 of
    fileInfo.FileHash among the downloads, the thumbnail (also inside a copied profile)."""

    def __init__(self, profile, account):
        self.dirs = profile.downloads_dirs()
        self.thumb_dir = os.path.join(account['dir'], 'Thumbnails')
        self._md5 = None

    def _md5_index(self):
        if self._md5 is None:
            self._md5 = {}
            for d in self.dirs:
                for p in glob.glob(os.path.join(d, '**', '*'), recursive=True):
                    if os.path.isfile(p):
                        with open(p, 'rb') as f:
                            self._md5[hashlib.md5(f.read()).hexdigest()] = p
        return self._md5

    def resolve(self, m):
        """(path, kind) where kind is file or thumbnail; ('', 'missing') when nothing is on disk."""
        p = m['payload_path']
        if p:
            if os.path.isfile(p):
                return p, 'file'
            for d in self.dirs:
                q = os.path.join(d, os.path.basename(p))
                if os.path.isfile(q):
                    return q, 'file'
        if m['file_md5'] and m['file_md5'] in self._md5_index():
            return self._md5[m['file_md5']], 'file'
        t = m['thumbnail_path']
        if t:
            for q in (t, os.path.join(self.thumb_dir, os.path.basename(t))):
                if os.path.isfile(q):
                    return q, 'thumbnail'
        return '', 'missing'
