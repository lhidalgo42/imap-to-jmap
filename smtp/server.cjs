const { SMTPServer } = require('smtp-server');
const { readFileSync } = require('node:fs');
const { MAX_SIZE, address, fail, login, receipts, submit } = require('./submission.cjs');

process.umask(0o077);
const origin = new URL(process.env.JMAP_URL);
if (origin.origin !== process.env.JMAP_URL || (origin.protocol !== 'https:' &&
    !(process.env.SMTP_LOCAL_FIXTURE === '1' && origin.hostname === '127.0.0.1' && origin.protocol === 'http:'))) {
  throw new Error('JMAP_URL must be an HTTPS origin');
}
const store = receipts(process.env.SMTP_RECEIPTS ?? '/data/submission');
const sessions = new WeakMap();
const attempts = new Map();
const server = new SMTPServer({
  secure: true,
  minVersion: 'TLSv1.2', // Gmail and Apple Mail on phones negotiate TLS 1.2.
  key: readFileSync(process.env.SMTP_KEY ?? '/data/tls/imap.key'),
  cert: readFileSync(process.env.SMTP_CERT ?? '/data/tls/imap.crt'),
  name: 'mail submission',
  authMethods: ['PLAIN', 'LOGIN'],
  authOptional: false,
  disabledCommands: ['STARTTLS'],
  hideSMTPUTF8: true,
  hideDSN: true,
  disableReverseLookup: true,
  maxClients: 32,
  size: MAX_SIZE,
  socketTimeout: 60_000,
  onAuth(auth, session, callback) {
    try {
      address(auth.username);
      if (!/^[a-zA-Z0-9_~-]{12,256}$/.test(auth.password)) throw fail(535, 'Use a Mailflare app password');
      const now = Date.now();
      for (const [ip, bucket] of attempts) if (bucket.until <= now) attempts.delete(ip);
      const key = session.remoteAddress;
      const bucket = attempts.get(key) ?? { count: 0, until: now + 60_000 };
      if (bucket.count >= 10 || (!attempts.has(key) && attempts.size >= 1024)) throw fail(454, 'Too many authentication attempts');
      bucket.count++;
      attempts.set(key, bucket);
    } catch (error) { return callback(error); }
    login(origin.origin, auth.username, auth.password).then(
      (client) => { sessions.set(session, client); callback(null, { user: auth.username }); },
      (error) => callback(fail(error.responseCode === 535 ? 535 : 454, 'Mailflare authentication failed')),
    );
  },
  onMailFrom(mailFrom, session, callback) {
    try {
      const sender = address(mailFrom.address);
      if (!sessions.get(session)?.identities.some((identity) => identity.email === sender)) throw fail(553, 'Unauthorized sender');
      callback();
    } catch (error) { callback(error); }
  },
  onRcptTo(recipient, session, callback) {
    try {
      address(recipient.address);
      if (session.envelope.rcptTo.length >= 50) throw fail(452, 'Too many recipients');
      callback();
    } catch (error) { callback(error); }
  },
  onData(stream, session, callback) {
    const chunks = [];
    let size = 0;
    stream.on('data', (chunk) => {
      size += chunk.length;
      if (size <= MAX_SIZE) chunks.push(chunk);
    });
    stream.once('error', () => callback(fail(451, 'Message stream failed')));
    stream.once('end', () => {
      if (size > MAX_SIZE || stream.sizeExceeded) return callback(fail(552, 'Message too large'));
      const client = sessions.get(session);
      if (!client) return callback(fail(530, 'Authentication required'));
      submit(client, store, session.envelope, Buffer.concat(chunks)).then(
        () => callback(null, 'Accepted by Mailflare'),
        (error) => callback(error.responseCode >= 450 && error.responseCode <= 554 && error.responseCode !== 535
          ? error : fail(451, 'Mailflare submission unavailable')),
      );
    });
  },
});
server.on('error', (error) => { console.error('SMTP server error:', error.code ?? 'unknown'); });
server.listen(Number(process.env.SMTP_PORT ?? 1465), process.env.SMTP_BIND ?? '0.0.0.0', () => console.log('SMTP TLS listener ready'));
for (const signal of ['SIGTERM', 'SIGINT']) process.on(signal, () => server.close(() => process.exit(0)));
