"""Run against a disposable Mailflare instance and the TLS bridge on localhost."""
import imaplib
import ssl
import sys
from email.message import EmailMessage
from pathlib import Path
from uuid import uuid4

cert, password_file = sys.argv[1:]
password = Path(password_file).read_text().strip()
context = ssl.create_default_context(cafile=cert)


def connect():
    c = imaplib.IMAP4_SSL('127.0.0.1', 1993, ssl_context=context, timeout=15)
    ok(c.login('pilot@example.test', password))
    return c


def ok(result):
    assert result[0] == 'OK', result
    return result[1]


def append(c, folder):
    subject = uuid4().hex
    msg = EmailMessage()
    msg['From'] = 'pilot@example.test'
    msg['To'] = 'pilot@example.test'
    msg['Subject'] = subject
    msg['Message-ID'] = f'<{subject}@example.test>'
    msg.set_content('Synthetic IMAP fixture')
    ok(c.append(folder, r'(\Seen)', None, msg.as_bytes()))
    return subject


def find(c, folder, subject):
    ok(c.select(folder))
    return ok(c.uid('search', None, 'SUBJECT', subject))[0].split()


def sent():
    with connect() as c:
        subject = append(c, 'Sent')
        assert len(find(c, 'Sent', subject)) == 1
        assert not find(c, 'Drafts', subject)


def move_not_copy():
    with connect() as c:
        assert b'MOVE' in ok(c.capability())[0].split()
        subject = append(c, 'Drafts')
        uid, = find(c, 'Drafts', subject)
        status, data = c.uid('copy', uid, 'Archive')
        assert status == 'NO' and b'Use MOVE' in data[0], (status, data)
        assert not find(c, 'Archive', subject)
        assert find(c, 'Drafts', subject) == [uid]
        ok(c.uid('move', uid, 'Archive'))
        assert not find(c, 'Drafts', subject)
        assert len(find(c, 'Archive', subject)) == 1


def delete_only_marked():
    with connect() as c:
        delete, keep = (append(c, 'Drafts') for _ in range(2))
        uid, = find(c, 'Drafts', delete)
        kept, = find(c, 'Drafts', keep)
        ok(c.uid('store', uid, '+FLAGS.SILENT', r'(\Deleted)'))
    with connect() as c:
        assert find(c, 'Drafts', delete) == [uid]
        assert b'\\Deleted' in ok(c.uid('fetch', uid, '(FLAGS)'))[0]
        ok(c.uid('expunge', kept))
        assert find(c, 'Drafts', delete) == [uid]
        ok(c.uid('expunge', uid))
        assert not find(c, 'Drafts', delete)
        assert find(c, 'Drafts', keep) == [kept]
        ok(c.uid('move', kept, 'Trash'))
        trash, = find(c, 'Trash', keep)
        ok(c.uid('store', trash, '+FLAGS.SILENT', r'(\Deleted)'))
        ok(c.close())
        assert not find(c, 'Trash', keep)


failed = False
for test in (sent, move_not_copy, delete_only_marked):
    try:
        test()
    except (AssertionError, imaplib.IMAP4.error) as error:
        print(f'FAIL {test.__name__}: {error}')
        failed = True
    else:
        print(f'PASS {test.__name__}')
sys.exit(failed)
