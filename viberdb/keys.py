"""Candidate keys of the SEE-encrypted viber.db.

Two schemes are known (see docs/keys.md):
* machine-id - SHA-256 over SHA-1 digests of /etc/machine-id and Accounts.TimeStamp
  from config.db; used by current Viber builds (27.x);
* username   - hex of "aes128:" + reversed OS user name; used by older builds.
"""
import hashlib

SALT = b'0987654321'


def machine_id_key(machine_id, timestamp):
    """64 hex chars: SHA-256 of hex(last 15 bytes of sha1 A + first 5 bytes of sha1 B)."""
    mid = machine_id.strip().encode()
    ts = str(timestamp).encode()

    a = bytearray(40 + len(ts))
    a[:min(30, len(mid))] = mid[:30]
    a[30:40] = SALT
    a[40:] = ts
    last15 = hashlib.sha1(bytes(a)).digest()[-15:]

    b = bytearray(10 + len(ts) + 30)
    b[:10] = SALT
    b[10:10 + len(ts)] = ts
    tail = mid[max(0, len(mid) - 30):]
    b[10 + len(ts):10 + len(ts) + len(tail)] = tail
    first5 = hashlib.sha1(bytes(b)).digest()[:5]

    return hashlib.sha256((last15 + first5).hex().encode()).hexdigest()


def username_key(user):
    return ('aes128:' + user[::-1]).encode().hex()


def candidates(machine_id, timestamp, users, explicit=None):
    """[(scheme, hexkey)] in the order to try."""
    out = []
    if explicit:
        out.append(('explicit', explicit))
    if machine_id and timestamp:
        out.append(('machine-id', machine_id_key(machine_id, timestamp)))
    for u in users:
        if u and ('username', username_key(u)) not in out:
            out.append(('username', username_key(u)))
    return out
