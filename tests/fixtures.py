"""A small plain database in the Viber 29.x layout (message fields in Events) for unit tests."""
import json
import sqlite3

SCHEMA = '''
create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
create table ChatRelation(ChatID INT, ContactID INT);
create table ChatInfo(ChatID INT, Name TEXT);
create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                    MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
'''
T0 = 1765000000000  # epoch ms


def make_db(path, messages=()):
    """Contacts 1 (owner) and 2 (Alice), direct chat 10 between them; messages are
    (body, info dict or None, payload path) tuples, one minute apart, all incoming."""
    con = sqlite3.connect(path)
    con.executescript(SCHEMA)
    con.executemany('insert into Contact values (?, ?, ?, ?)',
                    [(1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002')])
    con.executemany('insert into ChatRelation values (?, ?)', [(10, 1), (10, 2)])
    con.execute("insert into ChatInfo values (10, '')")
    for i, (body, info, payload) in enumerate(messages):
        con.execute('insert into Events values (?, ?, 0, 10, 2, ?, ?, ?, ?, ?, ?)',
                    (i + 1, T0 + i * 60000, 1000 + i, 11 if payload else 1, body,
                     json.dumps(info) if info is not None else None, payload or '', ''))
    con.commit()
    con.close()
    return path
