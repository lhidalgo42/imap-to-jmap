"""Only against a disposable Mailflare and SMTP sink on localhost."""
from email import policy
from email.message import EmailMessage
from email.parser import BytesParser
import imaplib
import json
from pathlib import Path
import smtplib
import ssl
import sys
from uuid import uuid4

fixture = Path(sys.argv[1])
context = ssl.create_default_context(cafile=str(fixture / 'cert.pem'))
user = 'pilot@example.test'
password = (fixture / 'password').read_text().strip()

def mime(to='to@example.test', cc=None, sender=user):
    msg = EmailMessage()
    msg['From'] = sender
    msg['To'] = to
    if cc:
        msg['Cc'] = cc
    msg['Subject'] = f'Fixture {uuid4().hex}'
    msg['Message-ID'] = f'<{uuid4().hex}@example.test>'
    msg.set_content('fixture message')
    msg.add_attachment(b'\x00\xffabc', maintype='application', subtype='octet-stream', filename='fixture.bin')
    return msg

def smtp():
    return smtplib.SMTP_SSL('localhost', 1465, context=context, timeout=40)

def deliver(client, msg, recipients):
    assert client.sendmail(user, recipients, msg.as_bytes(policy=policy.SMTP)) == {}

with smtp() as c:
    c.ehlo()
    assert c.mail(user)[0] == 530
    c.login(user, password)
    assert c.mail('other@example.test')[0] == 553
    msg = mime(sender='other@example.test')
    try:
        deliver(c, msg, ['to@example.test'])
    except smtplib.SMTPDataError as e:
        assert e.smtp_code == 553, e
    else:
        raise AssertionError('spoofed From accepted')
    single = mime()
    deliver(c, single, ['to@example.test'])
    message = mime(cc='cc@example.test')
    recipients = ['to@example.test', 'cc@example.test', 'hidden@example.test']
    deliver(c, message, recipients)

with smtp() as c:
    c.login(user, password)
    deliver(c, message, recipients)
    rejected = mime(to='reject@example.test')
    for detail in (b'did not confirm', b'Previous delivery outcome unknown'):
        try:
            deliver(c, rejected, ['reject@example.test'])
        except smtplib.SMTPDataError as e:
            assert e.smtp_code == 451 and detail in e.smtp_error, e
        else:
            raise AssertionError('provider failure acknowledged')

records = [json.loads(line) for line in (fixture / 'deliveries').read_text().splitlines()]
assert len(records) == 2, records
assert set(records[1]['recipients']) == set(recipients)
parsed = BytesParser(policy=policy.default).parsebytes(records[1]['mime'].encode('latin1'))
assert parsed['Bcc'] is None
assert 'hidden@example.test' not in str(parsed['To']) + str(parsed['Cc'])
assert next(parsed.iter_attachments()).get_payload(decode=True) == b'\x00\xffabc'
print('PASS SMTP auth, sender, one/multiple recipients, Bcc, attachment, retry and rejection')

with imaplib.IMAP4_SSL('localhost', 1993, ssl_context=context, timeout=15) as c:
    assert c.login(user, password)[0] == 'OK'
    assert c.select('Sent', readonly=True)[0] == 'OK'
    _, before = c.search(None, 'ALL')
    assert len(before[0].split()) >= 2
    assert c.append('Sent', r'(\Seen)', None, message.as_bytes(policy=policy.SMTP))[0] == 'OK'
    assert c.select('Sent', readonly=True)[0] == 'OK'
    _, after = c.search(None, 'ALL')
    assert before == after, (before, after)
print('PASS IMAP Sent deduplication')
